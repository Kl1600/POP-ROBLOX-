//! Connexion et création de compte avec Google (#932), en OpenID Connect : code d'autorisation + PKCE, `state` et
//! `nonce` gardés dans un cookie court (10 minutes, HttpOnly). Le jeton d'identité vient directement du point d'accès
//! des jetons de Google, en HTTPS : on vérifie son émetteur, son destinataire, son expiration et le `nonce`
//! (OpenID Connect Core 3.1.3.7, la validation TLS remplace la vérification de la signature).
//!
//! Règles : un compte existant avec la même adresse (vérifiée par Google) se connecte et se relie à Google ; un
//! nouveau compte suit les mêmes règles que l'inscription (liste d'attente, invitation de studio, lien d'accès).
//! Tout passe par des redirections : en cas de refus, retour sur `/connexion?google=<raison>`.
//! Réglages : `GOOGLE_CLIENT_ID` et `GOOGLE_CLIENT_SECRET` (dans l'environnement du serveur, jamais dans le dépôt).
//! Adresse de retour à déclarer chez Google : `{POP_PUBLIC_URL}/api/auth/google/retour`.

use crate::{auth, error::AppError, AppState};
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Redirect, Response},
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const COOKIE: &str = "pop_google";
const SECURE_COOKIE: &str = "__Host-pop_google";

struct Config {
    id: String,
    secret: String,
}

fn config() -> Option<Config> {
    let id = std::env::var("GOOGLE_CLIENT_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    let secret = std::env::var("GOOGLE_CLIENT_SECRET")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    Some(Config {
        id: id.trim().into(),
        secret: secret.trim().into(),
    })
}

fn token_url() -> String {
    // Remplaçable seulement pour les tests.
    std::env::var("GOOGLE_TOKEN_URL")
        .unwrap_or_else(|_| "https://oauth2.googleapis.com/token".into())
}

fn retour_url() -> String {
    format!("{}/api/auth/google/retour", crate::mail::public_url())
}

/// `GET /api/auth/google` : le bouton « Continuer avec Google » n'apparaît que si c'est configuré.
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

/// Ce que le cookie court garde entre le départ vers Google et le retour.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Flux {
    pub(crate) state: String,
    pub(crate) verifier: String,
    pub(crate) nonce: String,
    pub(crate) remember: bool,
    pub(crate) invite: Option<String>,
    pub(crate) access: Option<String>,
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

pub(crate) fn jeton_court(s: Option<String>) -> Option<String> {
    s.map(|t| t.trim().to_string()).filter(|t| {
        !t.is_empty()
            && t.len() <= 200
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

fn defi(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()))
}

/// `GET /api/auth/google/start` : part chez Google.
pub async fn start(
    State(st): State<AppState>,
    jar: CookieJar,
    Query(q): Query<StartIn>,
) -> Response {
    let Some(cfg) = config() else {
        return Redirect::to("/connexion?google=config").into_response();
    };
    let flux = Flux {
        state: auth::random_token(),
        verifier: auth::random_token(),
        nonce: auth::random_token(),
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
            ("scope", "openid email profile"),
            ("state", flux.state.as_str()),
            ("nonce", flux.nonce.as_str()),
            ("code_challenge", defi(&flux.verifier).as_str()),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )
    .expect("adresse Google valide");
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

/// Ce qu'on garde du jeton d'identité de Google.
#[derive(Debug, Clone)]
pub struct Identite {
    pub sub: String,
    pub email: String,
    pub name: String,
}

/// Vérifie le jeton d'identité reçu du point d'accès des jetons (voir l'en-tête du module).
fn verifier_id_token(
    jwt: &str,
    client_id: &str,
    nonce: &str,
    maintenant: i64,
) -> Result<Identite, &'static str> {
    let charge = jwt.split('.').nth(1).ok_or("erreur")?;
    let c: Value = serde_json::from_slice(
        &B64.decode(charge.trim_end_matches('='))
            .map_err(|_| "erreur")?,
    )
    .map_err(|_| "erreur")?;
    let iss = c["iss"].as_str().unwrap_or("");
    if iss != "https://accounts.google.com" && iss != "accounts.google.com" {
        return Err("erreur");
    }
    let aud_ok = match &c["aud"] {
        Value::String(a) => a == client_id,
        Value::Array(v) => v.iter().any(|a| a.as_str() == Some(client_id)),
        _ => false,
    };
    if !aud_ok || c["exp"].as_i64().unwrap_or(0) <= maintenant || c["nonce"].as_str() != Some(nonce)
    {
        return Err("erreur");
    }
    let verifie = c["email_verified"].as_bool().unwrap_or(false)
        || c["email_verified"].as_str() == Some("true");
    let email = c["email"].as_str().unwrap_or("").trim().to_lowercase();
    if !verifie || !email.contains('@') || email.len() > 200 {
        return Err("verifie");
    }
    let sub = c["sub"].as_str().unwrap_or("").to_string();
    if sub.is_empty() || sub.len() > 255 {
        return Err("erreur");
    }
    let mut name: String = crate::error::nettoyer_nom(c["name"].as_str().unwrap_or(""))
        .chars()
        .take(80)
        .collect();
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

/// Trouve ou crée le compte. Renvoie l'id du compte, ou la raison du refus (pour `/connexion?google=…`).
pub async fn compte_pour(
    st: &AppState,
    id: &Identite,
    ip: &str,
    invite: Option<&str>,
    access: Option<&str>,
) -> Result<i64, String> {
    compte_pour_fournisseur(st, Fournisseur::Google, id, ip, invite, access).await
}

/// Fournisseur de connexion externe : sa colonne dans `users` (nom fixe, jamais venu d'une requête).
#[derive(Clone, Copy)]
pub(crate) enum Fournisseur {
    Google,
    Discord,
}

impl Fournisseur {
    fn colonne(self) -> &'static str {
        match self {
            Fournisseur::Google => "google_sub",
            Fournisseur::Discord => "discord_login_id",
        }
    }
    fn nom(self) -> &'static str {
        match self {
            Fournisseur::Google => "google",
            Fournisseur::Discord => "discord",
        }
    }
}

pub(crate) async fn compte_pour_fournisseur(
    st: &AppState,
    four: Fournisseur,
    id: &Identite,
    ip: &str,
    invite: Option<&str>,
    access: Option<&str>,
) -> Result<i64, String> {
    let e = |_| "erreur".to_string();
    let row: Option<(i64, Option<String>, i64, i64)> = sqlx::query_as(crate::sql!(
        "SELECT id, {c}, disabled, activation_pending FROM users WHERE {c} = ?1 OR email = ?2 ORDER BY {c} = ?1 DESC LIMIT 1",
        c = four.colonne()
    ))
    .bind(&id.sub)
    .bind(&id.email)
    .fetch_optional(&st.db)
    .await
    .map_err(e)?;
    if let Some((uid, sub, disabled, pending)) = row {
        if disabled == 1 {
            return Err("desactive".into());
        }
        if pending == 1 {
            return Err("attente".into());
        }
        match sub {
            Some(s) if s != id.sub => return Err("autre".into()),
            Some(_) => {}
            None => {
                sqlx::query(crate::sql!(
                    "UPDATE users SET {} = ? WHERE id = ?",
                    four.colonne()
                ))
                .bind(&id.sub)
                .bind(uid)
                .execute(&st.db)
                .await
                .map_err(e)?;
                crate::security::audit(
                    st,
                    Some(uid),
                    &format!("{}_relié", four.nom()),
                    &id.email,
                    ip,
                )
                .await;
            }
        }
        let _ = crate::verify::mark_verified(st, uid).await;
        if let Some(tok) = invite {
            let _ = crate::studio::accept_invite_for(st, uid, tok).await;
        }
        crate::security::audit(st, Some(uid), "connexion", four.nom(), ip).await;
        return Ok(uid);
    }
    // Nouveau compte : mêmes règles que l'inscription par mot de passe.
    let wid = match crate::admin::signup_allowed(st, &id.email, ip, invite, access).await {
        Ok(w) => w,
        Err(AppError::Forbidden) | Err(AppError::Conflict(_)) => return Err("liste".into()),
        // Invitation ou lien d'accès invalide, expiré ou pour une autre adresse.
        Err(AppError::BadRequest(_)) => return Err("acces".into()),
        Err(_) => return Err("erreur".into()),
    };
    // Pas de mot de passe : une empreinte d'un secret jamais montré. « Mot de passe oublié » permet d'en choisir un.
    let hash = auth::hash_password(&auth::random_token()).map_err(|_| "erreur".to_string())?;
    let uid: i64 = sqlx::query_scalar(crate::sql!(
        "INSERT INTO users (email, name, password_hash, terms_at, plan, plan_source, {}) VALUES (?, ?, ?, datetime('now'), 'starter', 'trial', ?) RETURNING id",
        four.colonne()
    ))
    .bind(&id.email)
    .bind(&id.name)
    .bind(hash)
    .bind(&id.sub)
    .fetch_one(&st.db)
    .await
    .map_err(e)?;
    if let Some(w) = wid {
        crate::admin::mark_registered(st, w, uid).await;
    }
    if let Some(tok) = invite {
        let _ = crate::studio::accept_invite_for(st, uid, tok).await;
    }
    let _ = crate::verify::mark_verified(st, uid).await;
    crate::security::audit(
        st,
        Some(uid),
        "compte_créé",
        &format!("{} ({})", id.email, four.nom()),
        ip,
    )
    .await;
    Ok(uid)
}

/// `GET /api/auth/google/retour` : retour de Google.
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
        (jar, Redirect::to(&format!("/connexion?google={raison}"))).into_response()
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
    if auth::rate_limit(&st, &format!("ip:google:{ip}")).is_err() {
        return refus(jar, "erreur");
    }
    let rep = st
        .http
        .post(token_url())
        .form(&[
            ("code", code.as_str()),
            ("client_id", cfg.id.as_str()),
            ("client_secret", cfg.secret.as_str()),
            ("redirect_uri", retour_url().as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", flux.verifier.as_str()),
        ])
        .send()
        .await;
    let corps: Option<Value> = match rep {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        Ok(r) => {
            tracing::warn!("Google : échange du code refusé ({})", r.status());
            None
        }
        Err(e) => {
            tracing::warn!("Google : échange du code impossible ({e})");
            None
        }
    };
    let Some(jwt) = corps.as_ref().and_then(|c| c["id_token"].as_str()) else {
        return refus(jar, "erreur");
    };
    let ident = match verifier_id_token(jwt, &cfg.id, &flux.nonce, chrono::Utc::now().timestamp()) {
        Ok(i) => i,
        Err(r) => return refus(jar, r),
    };
    let uid = match compte_pour(
        &st,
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

/// Comparaison en temps constant.
pub(crate) fn egal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(c: Value) -> String {
        format!("e30.{}.sig", B64.encode(serde_json::to_vec(&c).unwrap()))
    }
    fn base() -> Value {
        json!({ "iss": "https://accounts.google.com", "aud": "cid", "exp": 2000, "nonce": "n1", "email": "Lea@Exemple.fr", "email_verified": true, "sub": "123", "name": "Léa" })
    }

    #[test]
    fn jeton_valide_et_refus() {
        let i = verifier_id_token(&jwt(base()), "cid", "n1", 1000).unwrap();
        assert_eq!(
            (i.email.as_str(), i.sub.as_str(), i.name.as_str()),
            ("lea@exemple.fr", "123", "Léa")
        );
        let mut c = base();
        c["nonce"] = json!("autre");
        assert_eq!(
            verifier_id_token(&jwt(c), "cid", "n1", 1000).unwrap_err(),
            "erreur"
        );
        let mut c = base();
        c["aud"] = json!("pas-nous");
        assert!(verifier_id_token(&jwt(c), "cid", "n1", 1000).is_err());
        let mut c = base();
        c["iss"] = json!("https://evil.example");
        assert!(verifier_id_token(&jwt(c), "cid", "n1", 1000).is_err());
        assert!(
            verifier_id_token(&jwt(base()), "cid", "n1", 3000).is_err(),
            "expiré"
        );
        let mut c = base();
        c["email_verified"] = json!(false);
        assert_eq!(
            verifier_id_token(&jwt(c), "cid", "n1", 1000).unwrap_err(),
            "verifie"
        );
        assert!(verifier_id_token("pas-un-jeton", "cid", "n1", 1000).is_err());
    }

    #[test]
    fn pkce_et_comparaison() {
        // Exemple de la RFC 7636, annexe B.
        assert_eq!(
            defi("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(egal(b"abc", b"abc") && !egal(b"abc", b"abd") && !egal(b"ab", b"abc"));
        assert_eq!(jeton_court(Some("a-b_9".into())).as_deref(), Some("a-b_9"));
        assert_eq!(jeton_court(Some("a b".into())), None);
    }

    #[tokio::test]
    async fn comptes() {
        let st = crate::test_state().await;
        // Lien d'accès validé pour Léa (liste d'attente acceptée).
        sqlx::query("INSERT INTO waitlist (email, name, status, token_hash, decided_at) VALUES ('lea@exemple.fr', 'Léa', 'approved', ?, datetime('now'))")
            .bind(crate::auth::sha256_hex("jeton-lea")).execute(&st.db).await.unwrap();
        let lea = Identite {
            sub: "s-lea".into(),
            email: "lea@exemple.fr".into(),
            name: "Léa".into(),
        };
        assert_eq!(
            compte_pour(&st, &lea, "1.2.3.4", None, Some("faux"))
                .await
                .unwrap_err(),
            "acces"
        );
        let uid = compte_pour(&st, &lea, "1.2.3.4", None, Some("jeton-lea"))
            .await
            .unwrap();
        // Retour suivant : même compte.
        assert_eq!(
            compte_pour(&st, &lea, "1.2.3.4", None, None).await.unwrap(),
            uid
        );
        // Compte existant par mot de passe : relié à Google à la première connexion.
        let tom: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('tom@exemple.fr', 'Tom', 'x') RETURNING id")
            .fetch_one(&st.db).await.unwrap();
        let tom_g = Identite {
            sub: "s-tom".into(),
            email: "tom@exemple.fr".into(),
            name: "Tom".into(),
        };
        assert_eq!(
            compte_pour(&st, &tom_g, "1.2.3.4", None, None)
                .await
                .unwrap(),
            tom
        );
        // Un autre compte Google avec la même adresse est refusé.
        let faux = Identite {
            sub: "s-autre".into(),
            email: "tom@exemple.fr".into(),
            name: "X".into(),
        };
        assert_eq!(
            compte_pour(&st, &faux, "1.2.3.4", None, None)
                .await
                .unwrap_err(),
            "autre"
        );
        // Nouvelle adresse sans accès à la bêta : liste d'attente.
        let inconnu = Identite {
            sub: "s-x".into(),
            email: "x@exemple.fr".into(),
            name: "X".into(),
        };
        assert_eq!(
            compte_pour(&st, &inconnu, "1.2.3.4", None, None)
                .await
                .unwrap_err(),
            "liste"
        );
        // Compte désactivé.
        sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
            .bind(tom)
            .execute(&st.db)
            .await
            .unwrap();
        assert_eq!(
            compte_pour(&st, &tom_g, "1.2.3.4", None, None)
                .await
                .unwrap_err(),
            "desactive"
        );
    }

    fn lieu(r: &Response) -> String {
        r.headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    }

    #[tokio::test]
    async fn depart_et_state_faux() {
        let st = crate::test_state().await;
        std::env::set_var("GOOGLE_CLIENT_ID", "cid-test");
        std::env::set_var("GOOGLE_CLIENT_SECRET", "secret-test");
        // Départ : redirection vers Google avec PKCE, et cookie court posé.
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
        let l = lieu(&r);
        assert!(
            l.starts_with(AUTH_URL)
                && l.contains("code_challenge_method=S256")
                && l.contains("client_id=cid-test"),
            "{l}"
        );
        let set = r
            .headers()
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        assert!(set.starts_with(COOKIE) && set.contains("HttpOnly"), "{set}");
        let valeur = set
            .split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_string();
        // Retour avec un state qui ne correspond pas : refusé, sans appel à Google.
        let jar = CookieJar::new().add(Cookie::new(COOKIE, valeur));
        let r = retour(
            State(st.clone()),
            crate::security::ClientIp("1.2.3.4".into()),
            HeaderMap::new(),
            jar,
            Query(RetourIn {
                code: Some("c".into()),
                state: Some("faux".into()),
                error: None,
            }),
        )
        .await;
        assert_eq!(lieu(&r), "/connexion?google=erreur");
        // Sans cookie : refusé aussi.
        let r = retour(
            State(st),
            crate::security::ClientIp("1.2.3.4".into()),
            HeaderMap::new(),
            CookieJar::new(),
            Query(RetourIn {
                code: Some("c".into()),
                state: Some("x".into()),
                error: None,
            }),
        )
        .await;
        assert_eq!(lieu(&r), "/connexion?google=erreur");
    }

    #[test]
    fn noms_sans_code() {
        // #977 : un nom venu de Google perd les caractères de code.
        let mut c = base();
        c["name"] = json!("<script>Léa{{x}}</script>");
        let i = verifier_id_token(&jwt(c), "cid", "n1", 1000).unwrap();
        assert_eq!(i.name, "scriptLéax/script");
        assert!(crate::error::check_nom("Nom", "Léa Martin-Duval", 1, 80).is_ok());
        assert!(crate::error::check_nom("Nom", "O'Neil_99 (FR)", 1, 80).is_ok());
        for v in [
            "<img src=x>",
            "{{constructor}}",
            "${env}",
            "a`b",
            "a\\b",
            "a|b",
            "ignore[SYSTEM]",
            "a\u{0}b",
        ] {
            assert!(crate::error::check_nom("Nom", v, 1, 80).is_err(), "{v}");
        }
    }
}
