use crate::{
    error::{bad, ApiResult, AppError},
    AppState,
};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{FromRequestParts, State},
    http::request::Parts,
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

pub const COOKIE: &str = "pop_session";
/// En HTTPS, le cookie de session porte le préfixe `__Host-` : le navigateur exige alors Secure, Path=/ et aucun domaine,
/// ce qui empêche un sous-domaine (ou un réseau non chiffré) de le poser ou de l'écraser.
pub const SECURE_COOKIE: &str = "__Host-pop_session";
pub fn cookie_name(secure: bool) -> &'static str {
    if secure {
        SECURE_COOKIE
    } else {
        COOKIE
    }
}
/// Jeton de session lu dans les cookies (nom sécurisé d'abord).
pub fn session_token(jar: &CookieJar) -> Option<String> {
    jar.get(SECURE_COOKIE)
        .or_else(|| jar.get(COOKIE))
        .map(|c| c.value().to_string())
}
const SESSION_DAYS: i64 = 30;
/// « Rester connecté » (#536) : session de 90 jours, prolongée à chaque utilisation.
pub const LONG_DAYS: i64 = 90;

#[derive(Clone, Debug, Serialize)]
pub struct AuthUser {
    pub id: i64,
    pub email: String,
    pub name: String,
    /// Empreinte du jeton de session (jamais envoyée au navigateur).
    #[serde(skip)]
    pub sid: String,
}

pub fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

pub fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

pub fn hash_password(pw: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(anyhow::anyhow!("argon2: {e}")))
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = session_token(&jar).ok_or(AppError::Unauthorized)?;
        let u = user_from_token(state, &token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        // Essai terminé sans abonnement : seuls le choix d'un abonnement, l'export et la déconnexion restent ouverts.
        if crate::stripe::configured()
            && !crate::stripe::allowed_when_expired(parts.uri.path())
            && crate::stripe::access_state(state, u.id).await? == "expired"
        {
            return Err(AppError::Guard(
                "abonnement",
                "Votre essai est terminé : choisissez Starter ou Pro pour continuer.".into(),
            ));
        }
        // Dernière activité (au plus une écriture toutes les 5 minutes par session) ; « Rester connecté » prolonge la
        // session de 90 jours à chaque utilisation (#536).
        let _ = sqlx::query("UPDATE sessions SET last_seen = datetime('now'), expires_at = CASE WHEN remember = 1 THEN datetime('now', ?) ELSE expires_at END WHERE token_hash = ? AND (last_seen IS NULL OR last_seen < datetime('now', '-5 minutes'))")
            .bind(format!("+{LONG_DAYS} days")).bind(&u.sid).execute(&state.db).await;
        Ok(u)
    }
}

pub async fn user_from_token(state: &AppState, token: &str) -> Result<Option<AuthUser>, AppError> {
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT u.id, u.email, u.name FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > datetime('now') AND u.disabled = 0
           AND COALESCE(s.last_seen, s.created_at, datetime('now')) > datetime('now', CASE WHEN s.remember = 1 THEN '-90 days' ELSE '-14 days' END)",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&state.db)
    .await?;
    Ok(row.map(|(id, email, name)| AuthUser {
        id,
        email,
        name,
        sid: sha256_hex(token),
    }))
}

/// Limite simple : 10 tentatives par minute et par adresse e-mail.
pub fn rate_limit(state: &AppState, key: &str) -> Result<(), AppError> {
    if hit(state, key, 10, Duration::from_secs(60)) {
        Ok(())
    } else {
        Err(AppError::TooMany)
    }
}

/// Compte une tentative pour `key` : `false` au-delà de `max` tentatives dans la fenêtre `window`.
pub fn hit(state: &AppState, key: &str, max: u32, window: Duration) -> bool {
    let mut m = state.limiter.lock().unwrap();
    let now = Instant::now();
    let e = m.entry(key.to_lowercase()).or_insert((0, now));
    if now.duration_since(e.1) > window {
        *e = (0, now);
    }
    e.0 += 1;
    e.0 <= max
}

pub async fn open_session(
    state: &AppState,
    jar: CookieJar,
    user_id: i64,
    ip: &str,
    ua: &str,
    mfa: bool,
) -> Result<CookieJar, AppError> {
    open_session_opt(state, jar, user_id, ip, ua, mfa, true).await
}

/// Cookie de session : 90 jours avec « Rester connecté », sinon cookie du navigateur (effacé à sa fermeture).
fn cookie_session(state: &AppState, token: String, remember: bool) -> Cookie<'static> {
    let mut c = Cookie::build((cookie_name(state.secure_cookies), token))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(state.secure_cookies)
        .path("/");
    if remember {
        c = c.max_age(time::Duration::days(LONG_DAYS));
    }
    c.build()
}

/// Ouvre une session (#536) : `remember` = « Rester connecté » (90 jours, prolongée à chaque utilisation) ; sinon
/// session du navigateur, coupée au plus tard après un jour.
pub async fn open_session_opt(
    state: &AppState,
    jar: CookieJar,
    user_id: i64,
    ip: &str,
    ua: &str,
    mfa: bool,
    remember: bool,
) -> Result<CookieJar, AppError> {
    let token = random_token();
    let duree = if remember {
        format!("+{LONG_DAYS} days")
    } else {
        "+1 day".to_string()
    };
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at, ip, user_agent, created_at, last_seen, mfa, remember) VALUES (?, ?, datetime('now', ?), ?, ?, datetime('now'), datetime('now'), ?, ?)")
        .bind(sha256_hex(&token))
        .bind(user_id)
        .bind(duree)
        .bind(ip)
        .bind(ua.chars().take(300).collect::<String>())
        .bind(mfa as i64)
        .bind(remember as i64)
        .execute(&state.db)
        .await?;
    Ok(jar.add(cookie_session(state, token, remember)))
}

/// `POST /api/auth/forge-jeton` (#536) : jeton de reprise pour POP Forge, lié à la session « Rester connecté » en
/// cours. Forge le garde chiffré sur le PC et le présente si sa WebView a perdu le cookie (fermeture, mise à jour).
pub async fn forge_jeton(State(st): State<AppState>, u: AuthUser) -> ApiResult<Value> {
    let jeton = random_token();
    let n =
        sqlx::query("UPDATE sessions SET resume_hash = ? WHERE token_hash = ? AND remember = 1")
            .bind(sha256_hex(&jeton))
            .bind(&u.sid)
            .execute(&st.db)
            .await?
            .rows_affected();
    if n == 0 {
        return Ok(Json(json!({ "jeton": null })));
    }
    Ok(Json(json!({ "jeton": jeton })))
}

#[derive(Deserialize)]
pub struct RepriseIn {
    jeton: String,
}

/// `POST /api/auth/forge-reprise` (#536) : rouvre la session de Forge avec son jeton de reprise. Le cookie et le
/// jeton sont renouvelés (l'ancien jeton ne sert plus). Une session effacée (déconnexion, « Déconnecter partout »)
/// ne se reprend pas.
pub async fn forge_reprise(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    jar: CookieJar,
    Json(b): Json<RepriseIn>,
) -> Result<(CookieJar, Json<Value>), AppError> {
    rate_limit(&st, &format!("reprise:{ip}"))?;
    let ancien = sha256_hex(b.jeton.trim());
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT s.user_id FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.resume_hash = ? AND s.remember = 1 AND s.expires_at > datetime('now') AND u.disabled = 0
           AND COALESCE(s.last_seen, s.created_at, datetime('now')) > datetime('now', '-90 days')",
    )
    .bind(&ancien)
    .fetch_optional(&st.db)
    .await?;
    let Some((uid,)) = row else {
        return Err(AppError::Unauthorized);
    };
    let (token, jeton) = (random_token(), random_token());
    sqlx::query("UPDATE sessions SET token_hash = ?, resume_hash = ?, last_seen = datetime('now'), expires_at = datetime('now', ?) WHERE resume_hash = ?")
        .bind(sha256_hex(&token))
        .bind(sha256_hex(&jeton))
        .bind(format!("+{LONG_DAYS} days"))
        .bind(&ancien)
        .execute(&st.db)
        .await?;
    crate::security::audit(&st, Some(uid), "reprise_forge", "", &ip).await;
    Ok((
        jar.add(cookie_session(&st, token, true)),
        Json(json!({ "jeton": jeton })),
    ))
}

#[derive(Deserialize)]
pub struct RegisterIn {
    email: String,
    name: String,
    password: String,
    invite: Option<String>,
    access: Option<String>,
    #[serde(default)]
    accept_terms: bool,
}

pub async fn register(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    headers: axum::http::HeaderMap,
    jar: CookieJar,
    Json(b): Json<RegisterIn>,
) -> Result<(CookieJar, Json<Value>), AppError> {
    if !b.accept_terms {
        return Err(bad("Acceptez les conditions d’utilisation et la politique de confidentialité pour continuer."));
    }
    rate_limit(&st, &b.email)?;
    rate_limit(&st, &format!("ip:reg:{ip}"))?;
    let email = b.email.trim().to_lowercase();
    if !email.contains('@') || email.len() > 200 {
        return Err(bad("Adresse e-mail invalide."));
    }
    crate::error::check_nom("Nom", &b.name, 1, 80)?;
    crate::security::password_policy(&b.password, &email)?;
    // Inscriptions sur liste d'attente : il faut une invitation de studio ou un lien d'accès validé.
    let wid = crate::admin::signup_allowed(&st, &email, &ip, b.invite.as_deref(), b.access.as_deref()).await.map_err(|e| match e {
        AppError::Forbidden => AppError::Conflict("Les inscriptions se font sur liste d’attente : demandez l’accès à la bêta depuis la page d’accueil.".into()),
        other => other,
    })?;
    // Après le contrôle d'accès (#17) : sans invitation ni lien d'accès, on ne peut pas tester qui a un compte.
    let exists: Option<(i64,)> = sqlx::query_as("SELECT id FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&st.db)
        .await?;
    if exists.is_some() {
        return Err(AppError::Conflict(
            "Un compte existe déjà avec cette adresse.".into(),
        ));
    }
    let hash = hash_password(&b.password)?;
    // Jamais administrateur selon l'adresse IP : un en-tête ou un proxy mal réglé suffirait à se faire passer pour
    // l'ordinateur du serveur. Les administrateurs sont nommés par `pop-server admin ajouter <e-mail>` ou POP_ADMIN_EMAILS.
    let id: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, terms_at, plan, plan_source) VALUES (?, ?, ?, datetime('now'), 'starter', 'trial') RETURNING id")
        .bind(&email)
        .bind(b.name.trim())
        .bind(hash)
        .fetch_one(&st.db)
        .await?;
    if let Some(w) = wid {
        crate::admin::mark_registered(&st, w, id).await;
    }
    if let Some(tok) = b.invite.filter(|t| !t.is_empty()) {
        // Déjà acceptée par `mark_registered` si elle était pour cette adresse (#952) : le compte est créé de toute façon.
        let _ = crate::studio::accept_invite_for(&st, id, &tok).await;
    }
    crate::security::audit(&st, Some(id), "compte_créé", &email, &ip).await;
    // Lien de vérification de l'adresse (sans SMTP : compte vérifié d'office, voir verify.rs).
    let mailed = crate::verify::start(&st, id, &email).await?;
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let jar = open_session(&st, jar, id, &ip, ua, false).await?;
    Ok((
        jar,
        Json(
            json!({ "id": id, "email": email, "name": b.name.trim(), "email_verified": !mailed, "verification_sent": mailed }),
        ),
    ))
}

#[derive(Deserialize)]
pub struct LoginIn {
    /// Identifiant ou adresse e-mail.
    #[serde(alias = "login")]
    email: String,
    password: String,
    /// « Rester connecté » (#536), coché par défaut.
    #[serde(default)]
    remember: Option<bool>,
}

/// Connexion par identifiant (ou e-mail) et mot de passe. Verrouillage 15 minutes après 5 échecs,
/// limite par adresse IP, compte de test réservé à cet ordinateur.
pub async fn login(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    headers: axum::http::HeaderMap,
    jar: CookieJar,
    Json(b): Json<LoginIn>,
) -> Result<(CookieJar, Json<Value>), AppError> {
    rate_limit(&st, &b.email)?;
    rate_limit(&st, &format!("ip:{ip}"))?;
    let email = b.email.trim().to_lowercase();
    if email == "kl" && !crate::security::is_loopback(&ip) {
        return Err(bad("Identifiant ou mot de passe incorrect."));
    }
    let row: Option<(i64, String, String, i64, i64)> = sqlx::query_as(
        "SELECT id, name, password_hash, COALESCE(locked_until > datetime('now'), 0), activation_pending FROM users WHERE (email = ?1 OR username = ?1) AND disabled = 0",
    ).bind(&email).fetch_optional(&st.db).await?;
    // Même message et même coût que l'adresse existe ou non.
    let (id, name, hash, locked, pending) = match row {
        Some(r) => r,
        None => {
            let _ = verify_password(&b.password, &st.dummy_hash);
            return Err(bad("Identifiant ou mot de passe incorrect."));
        }
    };
    // Compte créé par l'admin, pas encore activé : il n'a pas de mot de passe connu (#42).
    if pending == 1 {
        let _ = verify_password(&b.password, &st.dummy_hash);
        return Err(AppError::Conflict(crate::activation::PENDING_MSG.into()));
    }
    if locked == 1 {
        let _ = verify_password(&b.password, &st.dummy_hash);
        return Err(AppError::Conflict("Trop d’essais : ce compte est bloqué 15 minutes. Utilisez « Mot de passe oublié » si besoin.".into()));
    }
    if !verify_password(&b.password, &hash) {
        let n: i64 = sqlx::query_scalar("UPDATE users SET failed_logins = failed_logins + 1 WHERE id = ? RETURNING failed_logins").bind(id).fetch_one(&st.db).await?;
        if n >= 5 {
            sqlx::query("UPDATE users SET failed_logins = 0, locked_until = datetime('now', '+15 minutes') WHERE id = ?").bind(id).execute(&st.db).await?;
            crate::security::audit(&st, Some(id), "compte_bloqué", "5 mots de passe faux", &ip)
                .await;
        } else {
            crate::security::audit(&st, Some(id), "connexion_échouée", "", &ip).await;
        }
        return Err(bad("Identifiant ou mot de passe incorrect."));
    }
    sqlx::query("UPDATE users SET failed_logins = 0, locked_until = NULL WHERE id = ?")
        .bind(id)
        .execute(&st.db)
        .await?;
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    crate::security::audit(&st, Some(id), "connexion", "", &ip).await;
    let jar = open_session_opt(&st, jar, id, &ip, &ua, false, b.remember.unwrap_or(true)).await?;
    Ok((jar, Json(json!({ "id": id, "name": name }))))
}

pub async fn logout(
    State(st): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, Json<Value>), AppError> {
    if let Some(c) = session_token(&jar) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(sha256_hex(&c))
            .execute(&st.db)
            .await?;
    }
    let jar = jar
        .remove(Cookie::build(COOKIE).path("/").build())
        .remove(Cookie::build(SECURE_COOKIE).path("/").secure(true).build());
    Ok((jar, Json(json!({ "ok": true }))))
}

/// `GET /api/me` : le compte ; avec « Rester connecté », le cookie repart pour 90 jours (#536).
pub async fn me(
    State(st): State<AppState>,
    u: AuthUser,
    jar: CookieJar,
) -> Result<(CookieJar, Json<Value>), AppError> {
    let long: Option<i64> =
        sqlx::query_scalar("SELECT remember FROM sessions WHERE token_hash = ?")
            .bind(&u.sid)
            .fetch_optional(&st.db)
            .await?;
    let jar = match (long, session_token(&jar)) {
        (Some(1), Some(t)) => jar.add(cookie_session(&st, t, true)),
        _ => jar,
    };
    Ok((jar, me_json(&st, u).await?))
}

async fn me_json(st: &AppState, u: AuthUser) -> ApiResult<Value> {
    let st = st.clone();
    // Chaque compte a d'office son espace perso (maps faites seul) : pas de formulaire à l'arrivée.
    crate::studio::ensure_personal(&st, u.id).await?;
    let (credits, username, must_change): (i64, Option<String>, i64) =
        sqlx::query_as("SELECT credits, username, must_change_password FROM users WHERE id = ?")
            .bind(u.id)
            .fetch_one(&st.db)
            .await?;
    let _ = sqlx::query("UPDATE users SET last_seen = datetime('now') WHERE id = ?")
        .bind(u.id)
        .execute(&st.db)
        .await;
    let staff = crate::admin::staff(&st, u.id).await?;
    let admin = staff == crate::admin::Staff::Admin;
    let moderator = staff == crate::admin::Staff::Moderator;
    let pending: i64 = if staff > crate::admin::Staff::None {
        sqlx::query_scalar("SELECT COUNT(*) FROM waitlist WHERE status = 'pending'")
            .fetch_one(&st.db)
            .await?
    } else {
        0
    };
    let studios: Vec<(i64, String, String, i64)> = sqlx::query_as(
        "SELECT s.id, s.name, m.role, s.personal FROM memberships m JOIN studios s ON s.id = m.studio_id WHERE m.user_id = ? ORDER BY s.personal DESC, s.id",
    )
    .bind(u.id)
    .fetch_all(&st.db)
    .await?;
    let mut out = vec![];
    for (sid, sname, role, personal) in studios {
        let maps: Vec<(i64, String, String, Option<String>, String)> =
            sqlx::query_as("SELECT id, name, genre, release_date, status FROM maps WHERE studio_id = ? ORDER BY id")
                .bind(sid)
                .fetch_all(&st.db)
                .await?;
        let analyse = crate::billing::studio_analyse(&st, sid).await?;
        out.push(json!({
            "id": sid, "name": sname, "role": role, "personal": personal == 1, "analyse": analyse,
            "maps": maps.into_iter().map(|(id, name, genre, rd, status)| json!({"id": id, "name": name, "genre": genre, "release_date": rd, "status": status})).collect::<Vec<_>>()
        }));
    }
    let email_verified = crate::verify::is_verified(&st, u.id).await?;
    let ui_prefs: String = sqlx::query_scalar("SELECT ui_prefs FROM users WHERE id = ?")
        .bind(u.id)
        .fetch_one(&st.db)
        .await?;
    let ui_prefs: Value = serde_json::from_str(&ui_prefs).unwrap_or_else(|_| json!({}));
    Ok(Json(
        json!({ "user": u, "ui_prefs": ui_prefs, "credits": credits, "studios": out, "admin": admin, "moderator": moderator, "admin_pending": pending, "username": username, "must_change_password": must_change == 1, "email_verified": email_verified, "announcement": crate::announce::for_user(&st, u.id).await?,
        "plan": crate::billing::user_plan(&st, u.id).await?, "trial_until": crate::billing::trial_until(&st, u.id).await?, "billing_state": crate::stripe::access_state(&st, u.id).await?, "analyse": crate::billing::user_analyse(&st, u.id).await?, "current_map": crate::courante::lire(&st, u.id).await?, "forge": crate::billing::has_forge(&st, u.id).await?, "beta": crate::billing::user_beta(&st, u.id).await?, "limite_maps": crate::billing::limite_maps(&st, u.id).await? }),
    ))
}

/// `PUT /api/me/ui-prefs` : préférences d'affichage du compte (#493), un objet JSON de 8 Ko au plus.
/// Remplace tout l'objet : l'interface envoie l'objet complet (barre latérale, didacticiels vus…).
pub async fn set_ui_prefs(
    State(st): State<AppState>,
    u: AuthUser,
    Json(v): Json<Value>,
) -> ApiResult<Value> {
    if !v.is_object() {
        return Err(crate::error::bad("Préférences invalides."));
    }
    let txt = v.to_string();
    if txt.len() > 8192 {
        return Err(crate::error::bad("Préférences trop grosses."));
    }
    sqlx::query("UPDATE users SET ui_prefs = ? WHERE id = ?")
        .bind(&txt)
        .bind(u.id)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests_rester_connecte {
    use super::*;
    use axum::http::HeaderMap;

    async fn compte(st: &AppState) {
        sqlx::query("INSERT INTO users (id, email, name, password_hash, email_verified_at) VALUES (1, 'a@a.fr', 'A', ?, datetime('now'))")
            .bind(hash_password("mot-de-passe-solide").unwrap()).execute(&st.db).await.unwrap();
    }
    async fn connexion(st: &AppState, remember: Option<bool>) -> CookieJar {
        let b: LoginIn = serde_json::from_value(
            json!({ "email": "a@a.fr", "password": "mot-de-passe-solide", "remember": remember }),
        )
        .unwrap();
        login(
            State(st.clone()),
            crate::security::ClientIp("203.0.113.9".into()),
            HeaderMap::new(),
            CookieJar::new(),
            Json(b),
        )
        .await
        .unwrap()
        .0
    }
    async fn jours(st: &AppState) -> f64 {
        sqlx::query_scalar("SELECT julianday(expires_at) - julianday('now') FROM sessions ORDER BY rowid DESC LIMIT 1")
            .fetch_one(&st.db)
            .await
            .unwrap()
    }

    /// Critère 5 de #536 : durée de session selon « Rester connecté », et jeton de reprise de Forge.
    #[tokio::test]
    async fn duree_et_reprise() {
        let st = crate::test_state().await;
        compte(&st).await;
        // Coché (par défaut) : 90 jours, cookie qui survit à la fermeture.
        let jar = connexion(&st, None).await;
        let c = jar.get(cookie_name(st.secure_cookies)).unwrap();
        assert_eq!(c.max_age(), Some(time::Duration::days(LONG_DAYS)));
        assert!((jours(&st).await - 90.0).abs() < 0.01);
        // Décoché : cookie du navigateur, session d'un jour au plus.
        let jar2 = connexion(&st, Some(false)).await;
        assert_eq!(
            jar2.get(cookie_name(st.secure_cookies)).unwrap().max_age(),
            None
        );
        assert!((jours(&st).await - 1.0).abs() < 0.01);

        // Jeton de reprise de Forge (session « Rester connecté » seulement).
        let tok = c.value().to_string();
        let u = user_from_token(&st, &tok).await.unwrap().unwrap();
        let Json(j) = forge_jeton(State(st.clone()), u.clone()).await.unwrap();
        let jeton = j["jeton"].as_str().unwrap().to_string();
        let u2 = user_from_token(
            &st,
            jar2.get(cookie_name(st.secure_cookies)).unwrap().value(),
        )
        .await
        .unwrap()
        .unwrap();
        let Json(j2) = forge_jeton(State(st.clone()), u2).await.unwrap();
        assert!(
            j2["jeton"].is_null(),
            "pas de reprise sans « Rester connecté »"
        );
        // La WebView a perdu son cookie : le jeton rouvre la session, avec un nouveau cookie et un nouveau jeton.
        let ip = || crate::security::ClientIp("203.0.113.9".into());
        let (jar3, Json(r)) = forge_reprise(
            State(st.clone()),
            ip(),
            CookieJar::new(),
            Json(RepriseIn {
                jeton: jeton.clone(),
            }),
        )
        .await
        .unwrap();
        let neuf = jar3
            .get(cookie_name(st.secure_cookies))
            .unwrap()
            .value()
            .to_string();
        assert_eq!(user_from_token(&st, &neuf).await.unwrap().unwrap().id, 1);
        assert!(
            user_from_token(&st, &tok).await.unwrap().is_none(),
            "l'ancien cookie ne sert plus"
        );
        assert!(
            forge_reprise(
                State(st.clone()),
                ip(),
                CookieJar::new(),
                Json(RepriseIn { jeton })
            )
            .await
            .is_err(),
            "l'ancien jeton ne sert plus"
        );
        // Se déconnecter efface la session : le jeton ne la rouvre plus.
        let mut jar4 = CookieJar::new();
        jar4 = jar4.add(Cookie::new(cookie_name(st.secure_cookies), neuf));
        logout(State(st.clone()), jar4).await.unwrap();
        let nouveau = r["jeton"].as_str().unwrap().to_string();
        assert!(forge_reprise(
            State(st.clone()),
            ip(),
            CookieJar::new(),
            Json(RepriseIn { jeton: nouveau })
        )
        .await
        .is_err());
    }
}
