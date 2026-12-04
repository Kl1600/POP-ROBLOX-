//! Codes promo Forge Pro (#986), gérés par les admins de POP et appliqués par Stripe.
//!
//! Un code = un coupon Stripe (la réduction) + un code de promotion (le mot que l'on tape au paiement). Chaque code
//! est créé avec « première commande seulement » (`restrictions[first_time_transaction]`) : un client Stripe qui a
//! déjà payé ne peut plus l'utiliser. Comme chaque compte POP a un seul client Stripe (`stripe::customer`), un code
//! ne sert qu'une fois par compte. Le nombre maximum d'utilisations et la date de fin sont tenus par Stripe.
//! POP ne garde rien : la liste vient de Stripe à chaque ouverture de l'onglet.

use crate::{
    auth::AuthUser,
    error::{bad, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Version de l'API Stripe fixée pour ces appels : la forme des paramètres de `promotion_codes` en dépend.
const STRIPE_VERSION: &str = "2024-06-20";

fn cle() -> Result<String, AppError> {
    std::env::var("STRIPE_SECRET_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| bad("Les paiements ne sont pas encore ouverts : les codes promo se créent une fois Stripe configuré."))
}

async fn appel(
    st: &AppState,
    post: bool,
    path: &str,
    form: &[(String, String)],
) -> Result<Value, AppError> {
    let key = cle()?;
    let base = std::env::var("POP_STRIPE_BASE").unwrap_or_else(|_| "https://api.stripe.com".into());
    let req = if post {
        st.http.post(format!("{base}/v1/{path}")).form(form)
    } else {
        st.http.get(format!("{base}/v1/{path}")).query(form)
    };
    let r = req
        .bearer_auth(key)
        .header("Stripe-Version", STRIPE_VERSION)
        .send()
        .await
        .map_err(|e| AppError::Internal(e.into()))?;
    let status = r.status();
    let v: Value = r.json().await.map_err(|e| AppError::Internal(e.into()))?;
    if !status.is_success() {
        tracing::warn!("Stripe {path} : {status} {}", v["error"]["message"]);
        // Code déjà pris : la seule erreur qu'un admin peut corriger lui-même.
        if v["error"]["code"] == "resource_already_exists"
            || v["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains("already exists")
        {
            return Err(bad(
                "Ce code existe déjà chez Stripe : choisissez-en un autre.",
            ));
        }
        return Err(bad(
            "Stripe a refusé la demande. Réessayez dans un instant.",
        ));
    }
    Ok(v)
}

#[derive(Deserialize, Debug, Default)]
pub struct PromoIn {
    pub code: String,
    /// Réduction en pourcentage (1 à 100), ou…
    #[serde(default)]
    pub pourcent: Option<f64>,
    /// … en euros (0,50 à 1 000).
    #[serde(default)]
    pub euros: Option<f64>,
    /// "once" (le premier paiement), "repeating" (pendant `mois` mois) ou "forever".
    pub duree: String,
    #[serde(default)]
    pub mois: Option<i64>,
    #[serde(default)]
    pub max_utilisations: Option<i64>,
    /// Fin de validité, en jours à partir d'aujourd'hui (1 à 730).
    #[serde(default)]
    pub jours: Option<i64>,
}

/// Contrôle les valeurs et prépare les deux formulaires Stripe (coupon, code). Fonction pure, testée.
pub fn formulaires(
    b: &PromoIn,
    maintenant: i64,
) -> Result<(Vec<(String, String)>, Vec<(String, String)>), AppError> {
    let code = b.code.trim().to_uppercase();
    if code.len() < 3
        || code.len() > 30
        || !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(bad(
            "Le code doit faire 3 à 30 caractères : lettres, chiffres, - et _.",
        ));
    }
    let mut coupon: Vec<(String, String)> = vec![
        ("name".into(), format!("POP {code}")),
        ("metadata[cree_par]".into(), "pop-admin".into()),
    ];
    match (b.pourcent, b.euros) {
        (Some(p), None) if (1.0..=100.0).contains(&p) => {
            coupon.push(("percent_off".into(), format!("{p}")))
        }
        (None, Some(e)) if (0.5..=1000.0).contains(&e) => {
            coupon.push((
                "amount_off".into(),
                ((e * 100.0).round() as i64).to_string(),
            ));
            coupon.push(("currency".into(), "eur".into()));
        }
        _ => {
            return Err(bad(
                "Indiquez une réduction : entre 1 et 100 %, ou entre 0,50 et 1 000 €.",
            ))
        }
    }
    match b.duree.as_str() {
        "once" | "forever" => coupon.push(("duration".into(), b.duree.clone())),
        "repeating" => {
            let m = b
                .mois
                .filter(|m| (1..=24).contains(m))
                .ok_or_else(|| bad("Durée : entre 1 et 24 mois."))?;
            coupon.push(("duration".into(), "repeating".into()));
            coupon.push(("duration_in_months".into(), m.to_string()));
        }
        _ => return Err(bad("Durée inconnue.")),
    }
    let mut promo: Vec<(String, String)> = vec![
        ("code".into(), code),
        // Une seule fois par compte : réservé aux clients qui n'ont encore jamais payé.
        ("restrictions[first_time_transaction]".into(), "true".into()),
    ];
    if let Some(n) = b.max_utilisations {
        if !(1..=100_000).contains(&n) {
            return Err(bad("Utilisations maximum : entre 1 et 100 000."));
        }
        promo.push(("max_redemptions".into(), n.to_string()));
    }
    if let Some(j) = b.jours {
        if !(1..=730).contains(&j) {
            return Err(bad("Fin de validité : entre 1 et 730 jours."));
        }
        promo.push(("expires_at".into(), (maintenant + j * 86_400).to_string()));
    }
    Ok((coupon, promo))
}

fn val_de(f: &[(String, String)], k: &str) -> String {
    f.iter()
        .find(|(a, _)| a == k)
        .map(|(_, b)| b.clone())
        .unwrap_or_default()
}

/// `GET /api/admin/promos` : les codes, du plus récent au plus ancien.
pub async fn liste(State(st): State<AppState>, u: AuthUser) -> ApiResult<Value> {
    crate::security::require_admin(&st, &u).await?;
    if cle().is_err() {
        return Ok(Json(json!({ "configured": false, "codes": [] })));
    }
    let v = appel(
        &st,
        false,
        "promotion_codes",
        &[("limit".into(), "100".into())],
    )
    .await?;
    let codes: Vec<Value> = v["data"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let c = &p["coupon"];
            json!({
                "id": p["id"], "code": p["code"], "active": p["active"],
                "utilisations": p["times_redeemed"], "max": p["max_redemptions"], "fin": p["expires_at"],
                "pourcent": c["percent_off"], "centimes": c["amount_off"],
                "duree": c["duration"], "mois": c["duration_in_months"],
            })
        })
        .collect();
    Ok(Json(json!({ "configured": true, "codes": codes })))
}

/// `POST /api/admin/promos` : crée le coupon puis le code.
pub async fn creer(
    State(st): State<AppState>,
    u: AuthUser,
    Json(b): Json<PromoIn>,
) -> ApiResult<Value> {
    crate::security::require_admin(&st, &u).await?;
    let (coupon, mut promo) = formulaires(&b, chrono::Utc::now().timestamp())?;
    // Code déjà pris : on le dit avant de créer quoi que ce soit chez Stripe (sinon un coupon resterait orphelin).
    let code = val_de(&promo, "code");
    let deja = appel(
        &st,
        false,
        "promotion_codes",
        &[("code".into(), code), ("limit".into(), "1".into())],
    )
    .await?;
    if deja["data"].as_array().is_some_and(|d| !d.is_empty()) {
        return Err(bad(
            "Ce code existe déjà chez Stripe : choisissez-en un autre.",
        ));
    }
    let c = appel(&st, true, "coupons", &coupon).await?;
    let cid = c["id"]
        .as_str()
        .ok_or_else(|| bad("Stripe a refusé la demande. Réessayez dans un instant."))?
        .to_string();
    promo.push(("coupon".into(), cid));
    let p = appel(&st, true, "promotion_codes", &promo).await?;
    crate::security::audit(
        &st,
        Some(u.id),
        "code_promo_créé",
        p["code"].as_str().unwrap_or(""),
        "",
    )
    .await;
    Ok(Json(
        json!({ "ok": true, "id": p["id"], "code": p["code"] }),
    ))
}

/// `POST /api/admin/promos/{id}/desactiver` : le code ne marche plus (Stripe ne permet pas de le supprimer).
pub async fn desactiver(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    crate::security::require_admin(&st, &u).await?;
    if !id.starts_with("promo_")
        || id.len() > 80
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(bad("Code inconnu."));
    }
    let p = appel(
        &st,
        true,
        &format!("promotion_codes/{id}"),
        &[("active".into(), "false".into())],
    )
    .await?;
    crate::security::audit(
        &st,
        Some(u.id),
        "code_promo_désactivé",
        p["code"].as_str().unwrap_or(""),
        "",
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val(f: &[(String, String)], k: &str) -> Option<String> {
        Some(val_de(f, k)).filter(|v| !v.is_empty())
    }
    /// (code, %, €, durée, mois, max, jours)
    type Cas = (
        &'static str,
        Option<f64>,
        Option<f64>,
        &'static str,
        Option<i64>,
        Option<i64>,
        Option<i64>,
    );
    fn promo(c: Cas) -> PromoIn {
        PromoIn {
            code: c.0.into(),
            pourcent: c.1,
            euros: c.2,
            duree: c.3.into(),
            mois: c.4,
            max_utilisations: c.5,
            jours: c.6,
        }
    }

    #[test]
    fn formulaires_controles() {
        let (c, p) = formulaires(
            &promo((
                "noel-26",
                Some(50.0),
                None,
                "repeating",
                Some(3),
                Some(100),
                Some(10),
            )),
            1_000,
        )
        .unwrap();
        assert_eq!(val(&c, "percent_off").as_deref(), Some("50"));
        assert_eq!(val(&c, "duration_in_months").as_deref(), Some("3"));
        assert_eq!(val(&p, "code").as_deref(), Some("NOEL-26"));
        // Une fois par compte, toujours.
        assert_eq!(
            val(&p, "restrictions[first_time_transaction]").as_deref(),
            Some("true")
        );
        assert_eq!(val(&p, "max_redemptions").as_deref(), Some("100"));
        assert_eq!(val(&p, "expires_at").as_deref(), Some("865000"));
        let (c, _) = formulaires(
            &promo(("CINQ", None, Some(5.0), "once", None, None, None)),
            0,
        )
        .unwrap();
        assert_eq!(
            (
                val(&c, "amount_off").as_deref(),
                val(&c, "currency").as_deref()
            ),
            (Some("500"), Some("eur"))
        );
        // Refus.
        let mauvais: [Cas; 9] = [
            ("<b>", Some(10.0), None, "once", None, None, None),
            ("OK123", Some(-10.0), None, "once", None, None, None),
            ("OK123", Some(150.0), None, "once", None, None, None),
            ("OK123", Some(10.0), Some(5.0), "once", None, None, None),
            ("OK123", None, Some(-1.0), "once", None, None, None),
            ("OK123", Some(10.0), None, "repeating", Some(0), None, None),
            ("OK123", Some(10.0), None, "toujours", None, None, None),
            ("OK123", Some(10.0), None, "once", None, Some(-1), None),
            ("OK123", Some(10.0), None, "once", None, None, Some(0)),
        ];
        for m in mauvais {
            assert!(formulaires(&promo(m), 0).is_err(), "{m:?}");
        }
    }

    #[tokio::test]
    async fn reserve_aux_admins() {
        let st = crate::test_state().await;
        let uid: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('lea@exemple.fr', 'Léa', 'x') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let u = AuthUser {
            id: uid,
            email: "lea@exemple.fr".into(),
            name: "Léa".into(),
            sid: String::new(),
        };
        assert!(liste(State(st.clone()), u.clone()).await.is_err());
        let b = PromoIn {
            code: "TEST10".into(),
            pourcent: Some(10.0),
            duree: "once".into(),
            ..Default::default()
        };
        assert!(creer(State(st.clone()), u.clone(), Json(b)).await.is_err());
        assert!(desactiver(State(st), u, Path("promo_123".into()))
            .await
            .is_err());
    }
}
