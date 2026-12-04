//! Connexion et création de compte avec Discord (#945), en OAuth 2 (code d'autorisation, scopes `identify` et
//! `email`). Le `state` est gardé dans un cookie court (10 minutes, HttpOnly), comme pour Google (#932). Après
//! l'échange du code, l'identité vient de `GET /users/@me` : seule une adresse vérifiée par Discord est acceptée.
//! Mêmes règles de compte que Google (`google::compte_pour_fournisseur`).
//! Réglages : `DISCORD_CLIENT_ID` et `DISCORD_CLIENT_SECRET` (dans l'environnement du serveur, jamais dans le dépôt).
//! Adresse de retour à déclarer chez Discord : `{POP_PUBLIC_URL}/api/auth/discord/retour`.

use crate::google::{compte_pour_fournisseur, egal, jeton_court, Flux, Fournisseur, Identite};
use crate::{auth, AppState};
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Redirect, Response},
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde::Deserialize;
use serde_json::{json, Value};

const AUTH_URL: &str = "https://discord.com/oauth2/authorize";
const COOKIE: &str = "pop_discord";
const SECURE_COOKIE: &str = "__Host-pop_discord";

struct Config {
    id: String,
    secret: String,
}

fn config() -> Option<Config> {
    let id = std::env::var("DISCORD_CLIENT_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    let secret = std::env::var("DISCORD_CLIENT_SECRET")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    Some(Config {
        id: id.trim().into(),
        secret: secret.trim().into(),
    })
}

fn api() -> String {
    // Remplaçable seulement pour les tests.
    std::env::var("DISCORD_API_URL").unwrap_or_else(|_| "https://discord.com/api".into())
}

fn retour_url() -> String {
    format!("{}/api/auth/discord/retour", crate::mail::public_url())
}

/// `GET /api/auth/discord` : le bouton Discord n'apparaît que si c'est configuré.
pub async fn etat() -> Json<Value> {
    Json(json!({ "enabled": config().is_some() }))
}

#[derive(Deserialize)]
pub struct StartIn {
    #[serde(default)]
    invite: Option<String>,
    #[serde(default)]
    access: Option<String>,
    #[serde(default)]
    remember: Option<String>,
}

fn nom_cookie(st: &AppState) -> &'static str {
    if st.secure_cookies {
        SECURE_COOKIE
    } else {
        COOKIE
    }
}

fn cookie_flux(st: &AppState, valeur: String, age: time::Duration) -> Cookie<'static> {
    Cookie::build((nom_cookie(st), valeur))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(st.secure_cookies)
        .path("/")
        .max_age(age)
        .build()
}

/// `GET /api/auth/discord/start` : part chez Discord.
pub async fn start(
    State(st): State<AppState>,
    jar: CookieJar,
    Query(q): Query<StartIn>,
) -> Response {
    let Some(cfg) = config() else {
        return Redirect::to("/connexion?discord=config").into_response();
    };
    let flux = Flux {
        state: auth::random_token(),
        verifier: String::new(),
        nonce: String::new(),
        remember: q.remember.as_deref() != Some("0"),
        invite: jeton_court(q.invite),
        access: jeton_court(q.access),
    };
    let url = reqwest::Url::parse_with_params(
        AUTH_URL,
        &[
            ("client_id", cfg.id.as_str()),
            ("redirect_uri", retour_url().as_str()),
            ("response_type", "code"),
            ("scope", "identify email"),
            ("state", flux.state.as_str()),
            ("prompt", "none"),
        ],
    )
    .expect("adresse Discord valide");
    let valeur = B64.encode(serde_json::to_vec(&flux).unwrap_or_default());
    let jar = jar.add(cookie_flux(&st, valeur, time::Duration::minutes(10)));
    (jar, Redirect::to(url.as_str())).into_response()
}

#[derive(Deserialize)]
pub struct RetourIn {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// Ce qu'on garde de `GET /users/@me` : l'identifiant, l'adresse (vérifiée) et le nom affiché.
fn identite(u: &Value) -> Result<Identite, &'static str> {
    let sub = u["id"].as_str().unwrap_or("").to_string();
    if sub.is_empty() || sub.len() > 40 || !sub.chars().all(|c| c.is_ascii_digit()) {
        return Err("erreur");
    }
    let email = u["email"].as_str().unwrap_or("").trim().to_lowercase();
    if u["verified"].as_bool() != Some(true) || !email.contains('@') || email.len() > 200 {
        return Err("verifie");
    }
    let nom = u["global_name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .or(u["username"].as_str())
        .unwrap_or("");
    let mut name: String = crate::error::nettoyer_nom(nom).chars().take(80).collect();
    if name.is_empty() {
        name = email
            .split('@')
            .next()
            .unwrap_or("")
            .chars()
            .take(80)
            .collect();
    }
    Ok(Identite { sub, email, name })
}

/// `GET /api/auth/discord/retour` : retour de Discord.
pub async fn retour(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Query(q): Query<RetourIn>,
) -> Response {
    let flux: Option<Flux> = jar
        .get(nom_cookie(&st))
        .and_then(|c| B64.decode(c.value()).ok())
        .and_then(|b| serde_json::from_slice(&b).ok());
    // Le cookie ne sert qu'une fois.
    let jar = jar.remove(cookie_flux(&st, String::new(), time::Duration::ZERO));
    let refus = |jar: CookieJar, raison: &str| {
        (jar, Redirect::to(&format!("/connexion?discord={raison}"))).into_response()
    };
    let Some(cfg) = config() else {
        return refus(jar, "config");
    };
    if q.error.is_some() {
        return refus(jar, "annule");
    }
    let (Some(flux), Some(code), Some(state)) = (flux, q.code, q.state) else {
        return refus(jar, "erreur");
    };
    if !egal(state.as_bytes(), flux.state.as_bytes()) {
        return refus(jar, "erreur");
    }
    if auth::rate_limit(&st, &format!("ip:discord:{ip}")).is_err() {
        return refus(jar, "erreur");
    }
    let jeton: Option<String> = match st
        .http
        .post(format!("{}/oauth2/token", api()))
        .basic_auth(&cfg.id, Some(&cfg.secret))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", retour_url().as_str()),
        ])
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v["access_token"].as_str().map(String::from)),
        Ok(r) => {
            tracing::warn!("Discord : échange du code refusé ({})", r.status());
            None
        }
        Err(e) => {
            tracing::warn!("Discord : échange du code impossible ({e})");
            None
        }
    };
    let Some(jeton) = jeton else {
        return refus(jar, "erreur");
    };
    let moi: Option<Value> = match st
        .http
        .get(format!("{}/users/@me", api()))
        .bearer_auth(&jeton)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        _ => None,
    };
    let Some(moi) = moi else {
        return refus(jar, "erreur");
    };
    let ident = match identite(&moi) {
        Ok(i) => i,
        Err(r) => return refus(jar, r),
    };
    let uid = match compte_pour_fournisseur(
        &st,
        Fournisseur::Discord,
        &ident,
        &ip,
        flux.invite.as_deref(),
        flux.access.as_deref(),
    )
    .await
    {
        Ok(u) => u,
        Err(r) => return refus(jar, &r),
    };
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    match auth::open_session_opt(&st, jar.clone(), uid, &ip, &ua, false, flux.remember).await {
        Ok(jar) => (jar, Redirect::to("/")).into_response(),
        Err(_) => refus(jar, "erreur"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identite_discord() {
        let i = identite(&json!({ "id": "80351110224678912", "username": "nelly", "global_name": "Nelly", "email": "Nelly@Exemple.fr", "verified": true })).unwrap();
        assert_eq!(
            (i.sub.as_str(), i.email.as_str(), i.name.as_str()),
            ("80351110224678912", "nelly@exemple.fr", "Nelly")
        );
        let i = identite(&json!({ "id": "1", "username": "tom", "global_name": null, "email": "t@e.fr", "verified": true })).unwrap();
        assert_eq!(i.name, "tom");
        assert_eq!(
            identite(&json!({ "id": "1", "email": "t@e.fr", "verified": false })).unwrap_err(),
            "verifie"
        );
        assert_eq!(
            identite(&json!({ "id": "1", "verified": true })).unwrap_err(),
            "verifie"
        );
        assert_eq!(
            identite(&json!({ "id": "abc", "email": "t@e.fr", "verified": true })).unwrap_err(),
            "erreur"
        );
    }

    #[tokio::test]
    async fn comptes_et_state_faux() {
        let st = crate::test_state().await;
        // Un compte existant se relie à Discord, puis un autre compte Discord avec la même adresse est refusé.
        let tom: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('tom@exemple.fr', 'Tom', 'x') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let tom_d = Identite {
            sub: "111".into(),
            email: "tom@exemple.fr".into(),
            name: "Tom".into(),
        };
        assert_eq!(
            compte_pour_fournisseur(&st, Fournisseur::Discord, &tom_d, "1.2.3.4", None, None)
                .await
                .unwrap(),
            tom
        );
        let lie: Option<String> =
            sqlx::query_scalar("SELECT discord_login_id FROM users WHERE id = ?")
                .bind(tom)
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert_eq!(lie.as_deref(), Some("111"));
        let autre = Identite {
            sub: "222".into(),
            email: "tom@exemple.fr".into(),
            name: "X".into(),
        };
        assert_eq!(
            compte_pour_fournisseur(&st, Fournisseur::Discord, &autre, "1.2.3.4", None, None)
                .await
                .unwrap_err(),
            "autre"
        );
        // Nouvelle adresse sans accès : liste d'attente.
        let x = Identite {
            sub: "333".into(),
            email: "x@exemple.fr".into(),
            name: "X".into(),
        };
        assert_eq!(
            compte_pour_fournisseur(&st, Fournisseur::Discord, &x, "1.2.3.4", None, None)
                .await
                .unwrap_err(),
            "liste"
        );

        std::env::set_var("DISCORD_CLIENT_ID", "did-test");
        std::env::set_var("DISCORD_CLIENT_SECRET", "secret-test");
        let r = start(
            State(st.clone()),
            CookieJar::new(),
            Query(StartIn {
                invite: None,
                access: None,
                remember: None,
            }),
        )
        .await;
        let l = r
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(
            l.starts_with(AUTH_URL)
                && l.contains("client_id=did-test")
                && l.contains("scope=identify+email"),
            "{l}"
        );
        let set = r
            .headers()
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let valeur = set
            .split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_string();
        let r = retour(
            State(st),
            crate::security::ClientIp("1.2.3.4".into()),
            HeaderMap::new(),
            CookieJar::new().add(Cookie::new(COOKIE, valeur)),
            Query(RetourIn {
                code: Some("c".into()),
                state: Some("faux".into()),
                error: None,
            }),
        )
        .await;
        assert_eq!(
            r.headers().get("location").and_then(|v| v.to_str().ok()),
            Some("/connexion?discord=erreur")
        );
    }
}
