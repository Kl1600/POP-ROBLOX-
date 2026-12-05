//! Compte local unique de POP Roblox (BRIEF §6, étape 1) : pas d'inscription, pas de mot de passe.
//!
//! L'application (Forge) démarre le serveur avec un jeton tiré au hasard, connu d'elle seule, puis ouvre
//! `/api/local/entrer?jeton=…` dans sa fenêtre : le serveur crée le compte au premier lancement, ouvre une session
//! (cookie) et renvoie vers l'interface. Le jeton ne sert qu'une fois ; un autre processus du PC ne peut pas le
//! deviner (32 octets aléatoires) et le serveur n'écoute que sur 127.0.0.1.
use crate::{
    auth::{open_session_opt, sha256_hex},
    error::{ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Query, State},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Mutex;

/// Identifiant du compte local (colonne `email`, qui sert d'identifiant de connexion).
pub const IDENTIFIANT: &str = "local";
/// Nom affiché du compte local.
pub const NOM: &str = "Kl1600";

/// Empreinte du jeton d'entrée en attente (aucun : entrée fermée).
static JETON: Mutex<Option<String>> = Mutex::new(None);

/// Donne le jeton d'entrée (appelé par `run` au démarrage). Seule son empreinte est gardée.
pub fn armer(jeton: &str) {
    *JETON.lock().unwrap() = Some(sha256_hex(jeton));
}

/// Vrai une seule fois pour le bon jeton ; l'entrée se referme ensuite.
fn consommer(jeton: &str) -> bool {
    let mut g = JETON.lock().unwrap();
    let ok = match g.as_deref() {
        // Comparaison d'empreintes de même longueur, octet par octet sans sortie anticipée.
        Some(e) => {
            let d = sha256_hex(jeton);
            e.len() == d.len() && e.bytes().zip(d.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
        }
        None => false,
    };
    if ok {
        *g = None;
    }
    ok
}

/// Crée le compte local s'il n'existe pas ; renvoie son id.
pub async fn compte(st: &AppState) -> Result<i64, AppError> {
    if let Some(id) = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE email = ?")
        .bind(IDENTIFIANT)
        .fetch_optional(&st.db)
        .await?
    {
        return Ok(id);
    }
    // « ! » n'est l'empreinte d'aucun mot de passe : la connexion par formulaire est impossible.
    let id: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, terms_at, email_verified_at, plan, plan_source) VALUES (?, ?, '!', datetime('now'), datetime('now'), 'pro', 'manual') RETURNING id")
        .bind(IDENTIFIANT)
        .bind(NOM)
        .fetch_one(&st.db)
        .await?;
    crate::studio::ensure_personal(st, id).await?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct EntrerQ {
    jeton: String,
    /// Écran à ouvrir ensuite (lien `pop-roblox://map/…`) : un chemin sous `/forge`, rien d'autre.
    vers: Option<String>,
}

/// Chemin de retour accepté : `/forge`, `/forge?…` ou `/forge/…`, sans `//`, `\\` ni caractère de contrôle.
fn retour(vers: Option<&str>) -> String {
    match vers {
        Some(v)
            if (v == "/forge" || v.starts_with("/forge?") || v.starts_with("/forge/"))
                && !v.contains("//")
                && !v.contains('\\')
                && !v.chars().any(|c| c.is_control()) =>
        {
            v.to_string()
        }
        _ => "/forge".into(),
    }
}

/// `GET /api/local/entrer?jeton=…` : ouvre la session du compte local et renvoie vers l'interface de l'application.
pub async fn entrer(
    State(st): State<AppState>,
    jar: CookieJar,
    Query(q): Query<EntrerQ>,
) -> Result<Response, AppError> {
    if !consommer(&q.jeton) {
        return Err(AppError::Unauthorized);
    }
    let id = compte(&st).await?;
    let jar = open_session_opt(&st, jar, id, "127.0.0.1", "POP Roblox", false, true).await?;
    Ok((jar, Redirect::to(&retour(q.vers.as_deref()))).into_response())
}

/// `GET /api/local` : dit à l'interface que POP Roblox tourne en local (pas de déconnexion, pas de compte à gérer).
pub async fn etat() -> ApiResult<Value> {
    Ok(Json(json!({ "local": true, "nom": NOM })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn jeton_une_seule_fois_et_compte_unique() {
        let st = crate::test_state().await;
        armer("secret-de-test");
        assert!(!consommer("mauvais"));
        assert!(consommer("secret-de-test"));
        assert!(
            !consommer("secret-de-test"),
            "le jeton ne doit servir qu'une fois"
        );
        let a = compte(&st).await.unwrap();
        let b = compte(&st).await.unwrap();
        assert_eq!(a, b);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        // Pas de connexion par mot de passe pour le compte local.
        let h: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
            .bind(a)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert!(!crate::auth::verify_password("", &h));
    }

    #[test]
    fn retour_reste_dans_l_application() {
        assert_eq!(retour(None), "/forge");
        assert_eq!(
            retour(Some("/forge?map=12&tache=3")),
            "/forge?map=12&tache=3"
        );
        assert_eq!(
            retour(Some("/forge/terminal?map=1")),
            "/forge/terminal?map=1"
        );
        for mauvais in [
            "https://exemple.com",
            "//exemple.com",
            "/forge//x",
            "/autre",
            "/forgerie",
            "/forge\\x",
        ] {
            assert_eq!(retour(Some(mauvais)), "/forge", "{mauvais}");
        }
    }
}
