//! Paiements Stripe : abonnement unique Forge Pro (#892), portail client, webhook (crédits IA retirés le 25/11, #384).
//!
//! Variables d'environnement :
//! - `STRIPE_SECRET_KEY` (sk_live_… ou sk_test_…), `STRIPE_WEBHOOK_SECRET` (whsec_…)
//! - `STRIPE_PRICE_STARTER`, `STRIPE_PRICE_PRO` : identifiants des prix mensuels (price_…)
//! - `STRIPE_PRICE_STARTER_ANNUAL`, `STRIPE_PRICE_PRO_ANNUAL` : prix annuels, facultatifs (2 mois offerts, #516) ;
//!   le choix Mensuel / Annuel n'apparaît que si les deux existent
//!
//! Tant que Stripe n'est pas configuré, rien n'est bloqué (bêta).
//! Accès : un compte « manual » (créé par l'administrateur) n'est jamais bloqué ; un compte en essai l'est
//! à la fin de ses 7 jours s'il n'a pas d'abonnement actif.
use crate::{
    auth::AuthUser,
    error::{bad, ApiResult, AppError},
    AppState,
};
use axum::{body::Bytes, extract::State, http::HeaderMap, Json};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.trim().is_empty())
}
pub fn configured() -> bool {
    env("STRIPE_SECRET_KEY").is_some()
}

fn plan_of_price(price: &str) -> Option<&'static str> {
    let is = |k: &str| env(k).as_deref() == Some(price);
    if is("STRIPE_PRICE_PRO") || is("STRIPE_PRICE_PRO_ANNUAL") {
        Some("pro")
    } else if is("STRIPE_PRICE_STARTER") || is("STRIPE_PRICE_STARTER_ANNUAL") {
        Some("starter")
    } else {
        None
    }
}

/// Le choix annuel n'est proposé que si les deux prix annuels existent.
fn annual() -> bool {
    env("STRIPE_PRICE_PRO_ANNUAL").is_some()
}

async fn stripe_post(
    st: &AppState,
    path: &str,
    form: &[(String, String)],
) -> Result<Value, AppError> {
    let key =
        env("STRIPE_SECRET_KEY").ok_or_else(|| bad("Les paiements ne sont pas encore ouverts."))?;
    let base = env("POP_STRIPE_BASE").unwrap_or_else(|| "https://api.stripe.com".into());
    let r = st
        .http
        .post(format!("{base}/v1/{path}"))
        .bearer_auth(key)
        .form(form)
        .send()
        .await
        .map_err(|e| AppError::Internal(e.into()))?;
    let status = r.status();
    let v: Value = r.json().await.map_err(|e| AppError::Internal(e.into()))?;
    if !status.is_success() {
        tracing::warn!("Stripe {path} : {status} {}", v["error"]["message"]);
        return Err(bad(
            "Le paiement n’a pas pu être préparé. Réessayez dans un instant.",
        ));
    }
    Ok(v)
}

/// État de l'accès d'un compte : "ok" ou "expired" (essai fini sans abonnement actif).
pub async fn access_state(st: &AppState, uid: i64) -> Result<&'static str, AppError> {
    if !configured() {
        return Ok("ok");
    }
    let r: Option<(String, bool, Option<String>)> = sqlx::query_as(
        "SELECT plan_source, COALESCE(trial_until > datetime('now'), 0), sub_status FROM users WHERE id = ?").bind(uid).fetch_optional(&st.db).await?;
    let Some((source, trial, sub)) = r else {
        return Ok("ok");
    };
    // Décision du 30/11 (#892) : sans abonnement, le compte reste en version gratuite (une map), il n'expire jamais.
    let _ = (source, trial, sub);
    Ok("ok")
}

/// Chemins encore utilisables quand l'essai est fini (choisir un abonnement, exporter ses données, partir).
pub fn allowed_when_expired(path: &str) -> bool {
    path == "/api/me"
        || path.starts_with("/api/auth/")
        || path.starts_with("/api/billing")
        || path == "/api/me/export"
        || path == "/api/legal"
        || path == "/api/notifications"
}

pub async fn status(State(st): State<AppState>, u: AuthUser) -> ApiResult<Value> {
    let (plan, source, trial, sub, end, customer): (String, String, Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT plan, plan_source, CASE WHEN trial_until > datetime('now') THEN trial_until END, sub_status, sub_end, stripe_customer FROM users WHERE id = ?").bind(u.id).fetch_one(&st.db).await?;
    Ok(Json(json!({
        "configured": configured(), "state": access_state(&st, u.id).await?,
        "plan": plan, "source": source, "trial_until": trial, "sub_status": sub, "sub_end": end, "has_customer": customer.is_some(),
        "beta": crate::billing::user_beta(&st, u.id).await?, "limite_maps": crate::billing::limite_maps(&st, u.id).await?,
        "prices": { "pro": "24,99 €" },
        "annual": annual(), "prices_year": { "pro": "249,90 €" },
    })))
}

async fn customer(st: &AppState, u: &AuthUser) -> Result<String, AppError> {
    if let Some(c) =
        sqlx::query_scalar::<_, Option<String>>("SELECT stripe_customer FROM users WHERE id = ?")
            .bind(u.id)
            .fetch_one(&st.db)
            .await?
    {
        return Ok(c);
    }
    let v = stripe_post(
        st,
        "customers",
        &[
            ("email".into(), u.email.clone()),
            ("name".into(), u.name.clone()),
            ("metadata[user_id]".into(), u.id.to_string()),
        ],
    )
    .await?;
    let id = v["id"]
        .as_str()
        .ok_or_else(|| bad("Réponse Stripe inattendue."))?
        .to_string();
    sqlx::query("UPDATE users SET stripe_customer = ? WHERE id = ?")
        .bind(&id)
        .bind(u.id)
        .execute(&st.db)
        .await?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct CheckoutIn {
    kind: String,
    #[serde(default)]
    annuel: bool,
}

/// Page de paiement Stripe (abonnement).
pub async fn checkout(
    State(st): State<AppState>,
    u: AuthUser,
    Json(b): Json<CheckoutIn>,
) -> ApiResult<Value> {
    if !configured() {
        return Err(bad("Les paiements ne sont pas encore ouverts."));
    }
    let site = crate::mail::public_url();
    let cus = customer(&st, &u).await?;
    let mut form: Vec<(String, String)> = vec![
        ("customer".into(), cus),
        ("client_reference_id".into(), u.id.to_string()),
        ("metadata[user_id]".into(), u.id.to_string()),
        ("line_items[0][quantity]".into(), "1".into()),
        ("allow_promotion_codes".into(), "true".into()),
        ("locale".into(), "auto".into()),
    ];
    match b.kind.as_str() {
        // Un seul abonnement, Forge Pro (#892).
        "pro" => {
            // Déjà abonné : le changement de plan se fait dans le portail (prorata géré par Stripe).
            let sub: Option<String> =
                sqlx::query_scalar("SELECT sub_status FROM users WHERE id = ?")
                    .bind(u.id)
                    .fetch_one(&st.db)
                    .await?;
            if matches!(sub.as_deref(), Some("active" | "trialing" | "past_due")) {
                return portal(State(st), u).await;
            }
            let price = env(if b.annuel && annual() {
                "STRIPE_PRICE_PRO_ANNUAL"
            } else {
                "STRIPE_PRICE_PRO"
            })
            .ok_or_else(|| bad("Ce plan n’est pas encore en vente."))?;
            form.extend([
                ("mode".into(), "subscription".into()),
                ("line_items[0][price]".into(), price),
                (
                    "subscription_data[metadata][user_id]".into(),
                    u.id.to_string(),
                ),
                (
                    "success_url".into(),
                    format!("{site}/abonnement?paiement=ok"),
                ),
                (
                    "cancel_url".into(),
                    format!("{site}/abonnement?paiement=annule"),
                ),
            ]);
        }
        _ => return Err(bad("Achat inconnu.")),
    }
    let v = stripe_post(&st, "checkout/sessions", &form).await?;
    Ok(Json(json!({ "url": v["url"] })))
}

/// Portail client Stripe : changer de plan, carte bancaire, factures, résiliation.
pub async fn portal(State(st): State<AppState>, u: AuthUser) -> ApiResult<Value> {
    if !configured() {
        return Err(bad("Les paiements ne sont pas encore ouverts."));
    }
    let cus = customer(&st, &u).await?;
    let v = stripe_post(
        &st,
        "billing_portal/sessions",
        &[
            ("customer".into(), cus),
            (
                "return_url".into(),
                format!("{}/abonnement", crate::mail::public_url()),
            ),
        ],
    )
    .await?;
    Ok(Json(json!({ "url": v["url"] })))
}

/// Vérifie la signature Stripe (en-tête Stripe-Signature : t=…,v1=…), à 5 minutes près.
fn verify(payload: &[u8], header: &str, secret: &str) -> bool {
    let mut t = None;
    let mut sigs = vec![];
    for part in header.split(',') {
        if let Some(v) = part.strip_prefix("t=") {
            t = Some(v.to_string())
        }
        if let Some(v) = part.strip_prefix("v1=") {
            sigs.push(v.to_string())
        }
    }
    let Some(t) = t else { return false };
    let Ok(ts) = t.parse::<i64>() else {
        return false;
    };
    if (chrono::Utc::now().timestamp() - ts).abs() > 300 {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(t.as_bytes());
    mac.update(b".");
    mac.update(payload);
    let expected = hex::encode(mac.finalize().into_bytes());
    sigs.iter().any(|s| {
        s.len() == expected.len()
            && s.bytes()
                .zip(expected.bytes())
                .fold(0u8, |a, (x, y)| a | (x ^ y))
                == 0
    })
}

async fn user_for(st: &AppState, obj: &Value) -> Result<Option<i64>, AppError> {
    if let Some(id) = obj["metadata"]["user_id"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
    {
        return Ok(Some(id));
    }
    if let Some(c) = obj["customer"].as_str() {
        return Ok(
            sqlx::query_scalar("SELECT id FROM users WHERE stripe_customer = ?")
                .bind(c)
                .fetch_optional(&st.db)
                .await?,
        );
    }
    Ok(None)
}

/// Webhook Stripe : paiements confirmés, abonnements créés / modifiés / résiliés.
pub async fn webhook(
    State(st): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, AppError> {
    let secret = env("STRIPE_WEBHOOK_SECRET").ok_or(AppError::NotFound)?;
    let sig = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !verify(&body, sig, &secret) {
        return Err(AppError::Unauthorized);
    }
    let ev: Value = serde_json::from_slice(&body).map_err(|_| bad("JSON invalide."))?;
    let id = ev["id"].as_str().unwrap_or("").to_string();
    let kind = ev["type"].as_str().unwrap_or("").to_string();
    // Un événement déjà traité (Stripe renvoie parfois) ne crédite jamais deux fois.
    let fresh = sqlx::query("INSERT OR IGNORE INTO stripe_events (id, type) VALUES (?, ?)")
        .bind(&id)
        .bind(&kind)
        .execute(&st.db)
        .await?
        .rows_affected()
        == 1;
    if !fresh {
        return Ok(Json(json!({ "ok": true, "duplicate": true })));
    }
    let obj = &ev["data"]["object"];
    match kind.as_str() {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            let Some(uid) = user_for(&st, obj).await? else {
                return Ok(Json(json!({ "ok": true })));
            };
            if let Some(c) = obj["customer"].as_str() {
                sqlx::query(
                    "UPDATE users SET stripe_customer = COALESCE(stripe_customer, ?) WHERE id = ?",
                )
                .bind(c)
                .bind(uid)
                .execute(&st.db)
                .await?;
            }
        }
        "customer.subscription.created"
        | "customer.subscription.updated"
        | "customer.subscription.deleted" => {
            let Some(uid) = user_for(&st, obj).await? else {
                return Ok(Json(json!({ "ok": true })));
            };
            let status = if kind.ends_with("deleted") {
                "canceled".to_string()
            } else {
                obj["status"].as_str().unwrap_or("").to_string()
            };
            let item = &obj["items"]["data"][0];
            let price = item["price"]["id"].as_str().unwrap_or("");
            let end = item["current_period_end"]
                .as_i64()
                .or(obj["current_period_end"].as_i64())
                .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string());
            if let Some(plan) = plan_of_price(price) {
                sqlx::query("UPDATE users SET plan = ?, plan_source = 'stripe', sub_id = ?, sub_status = ?, sub_end = ?, stripe_customer = COALESCE(stripe_customer, ?) WHERE id = ?")
                    .bind(plan).bind(obj["id"].as_str()).bind(&status).bind(&end).bind(obj["customer"].as_str()).bind(uid).execute(&st.db).await?;
            } else {
                sqlx::query(
                    "UPDATE users SET sub_status = ?, sub_end = ? WHERE id = ? AND sub_id = ?",
                )
                .bind(&status)
                .bind(&end)
                .bind(uid)
                .bind(obj["id"].as_str())
                .execute(&st.db)
                .await?;
            }
        }
        _ => {}
    }
    Ok(Json(json!({ "ok": true })))
}
