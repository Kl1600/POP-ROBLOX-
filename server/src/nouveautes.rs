//! Nouveautés de POP Forge (#885) : consentement à recevoir des e-mails de nouveautés, donné par une case non cochée
//! sur la demande d'accès à la bêta, séparé de la liste d'attente (qui ne sert qu'à donner l'accès).
//! Retrait en un clic par le lien personnel `/desabonnement?t=…`, sans compte. Export CSV pour les administrateurs.
use crate::{
    auth::{random_token, AuthUser},
    error::{ApiResult, AppError},
    AppState,
};
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Version du texte de la case (et de la ligne de la politique de confidentialité) que la personne a acceptée.
/// À changer quand le texte de la case (`wl.news` dans web/src/i18n) ou la politique de confidentialité change.
pub const TEXT_VERSION: &str = "2026-11-30";

/// Langues de la vitrine (web/src/i18n/index.ts) : on écrit aux gens dans la langue où ils ont donné leur accord.
const LANGS: [&str; 16] = [
    "fr", "en", "es", "pt-BR", "pt-PT", "de", "it", "nl", "pl", "ru", "tr", "ar", "th", "ro", "cs",
    "hu",
];

fn lang(l: &str) -> &'static str {
    LANGS
        .iter()
        .find(|x| x.eq_ignore_ascii_case(l.trim()))
        .copied()
        .unwrap_or("fr")
}

/// Enregistre (ou renouvelle) le consentement d'une adresse déjà vérifiée par l'appelant. Le jeton de désinscription
/// existant est gardé : les liens déjà envoyés restent valables.
pub async fn record(db: &sqlx::SqlitePool, email: &str, l: &str) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO news_consents (email, lang, text_version, token) VALUES (?, ?, ?, ?)
         ON CONFLICT(email) DO UPDATE SET lang = excluded.lang, text_version = excluded.text_version, consented_at = datetime('now')",
    )
    .bind(email.trim().to_lowercase())
    .bind(lang(l))
    .bind(TEXT_VERSION)
    .bind(random_token())
    .execute(db)
    .await?;
    Ok(())
}

/// Lien de désinscription à mettre dans chaque e-mail de nouveautés.
pub fn unsubscribe_link(token: &str) -> String {
    format!("{}/desabonnement?t={token}", crate::mail::public_url())
}

/// Retire le consentement lié à ce jeton. Renvoie faux si le jeton ne correspond à rien (déjà désinscrit, lien coupé).
pub async fn withdraw(db: &sqlx::SqlitePool, token: &str) -> Result<bool, AppError> {
    let t = token.trim();
    if t.is_empty() || t.len() > 200 {
        return Ok(false);
    }
    let r = sqlx::query("DELETE FROM news_consents WHERE token = ?")
        .bind(t)
        .execute(db)
        .await?;
    Ok(r.rows_affected() > 0)
}

#[derive(Deserialize)]
pub struct UnsubIn {
    #[serde(default)]
    token: String,
}

/// Public : désinscription par le lien personnel. Ne dit jamais quelle adresse est concernée.
pub async fn unsubscribe(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    Json(b): Json<UnsubIn>,
) -> ApiResult<Value> {
    if !crate::auth::hit(
        &st,
        &format!("desabo:ip:{ip}"),
        20,
        std::time::Duration::from_secs(3600),
    ) {
        return Err(AppError::TooManyMsg(
            "Trop de tentatives depuis votre connexion : réessayez dans une heure.".into(),
        ));
    }
    let removed = withdraw(&st.db, &b.token).await?;
    Ok(Json(json!({ "ok": true, "removed": removed })))
}

/// Administrateurs : nombre d'adresses qui acceptent les nouveautés.
pub async fn count(State(st): State<AppState>, u: AuthUser) -> ApiResult<Value> {
    crate::security::require_admin(&st, &u).await?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM news_consents")
        .fetch_one(&st.db)
        .await?;
    Ok(Json(json!({ "count": n, "text_version": TEXT_VERSION })))
}

/// Champ CSV : entre guillemets, et neutralisé s'il commence comme une formule de tableur.
fn cell(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

pub async fn csv(db: &sqlx::SqlitePool) -> Result<(String, usize), AppError> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT email, lang, consented_at, text_version, token FROM news_consents ORDER BY consented_at",
    )
    .fetch_all(db)
    .await?;
    let mut out =
        String::from("email,langue,date_consentement,version_texte,lien_desinscription\r\n");
    for (email, l, at, v, t) in &rows {
        out += &[
            cell(email),
            cell(l),
            cell(at),
            cell(v),
            cell(&unsubscribe_link(t)),
        ]
        .join(",");
        out += "\r\n";
    }
    Ok((out, rows.len()))
}

/// Administrateurs : export CSV des seules adresses consentantes, journalisé.
pub async fn export(
    State(st): State<AppState>,
    u: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    crate::security::require_admin(&st, &u).await?;
    let (body, n) = csv(&st.db).await?;
    crate::security::audit(
        &st,
        Some(u.id),
        "admin_nouveautés_exportées",
        &format!("{n} adresse(s) exportée(s)"),
        "",
    )
    .await;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"pop-nouveautes.csv\"".to_string(),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        format!("\u{feff}{body}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db() -> sqlx::SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn consentement_renouvele_sans_doublon_puis_retire() {
        let db = db().await;
        record(&db, "Lea@Exemple.fr", "de").await.unwrap();
        let t1: String = sqlx::query_scalar("SELECT token FROM news_consents")
            .fetch_one(&db)
            .await
            .unwrap();
        // Même adresse, autre casse et langue inconnue : une seule ligne, même jeton, langue par défaut.
        record(&db, "lea@exemple.fr", "xx").await.unwrap();
        let rows: Vec<(String, String, String, String)> =
            sqlx::query_as("SELECT email, lang, text_version, token FROM news_consents")
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "lea@exemple.fr");
        assert_eq!(rows[0].1, "fr");
        assert_eq!(rows[0].2, TEXT_VERSION);
        assert_eq!(rows[0].3, t1);

        let (texte, n) = csv(&db).await.unwrap();
        assert_eq!(n, 1);
        assert!(texte.contains("\"lea@exemple.fr\""));
        assert!(texte.contains(&format!("/desabonnement?t={t1}")));

        assert!(!withdraw(&db, "faux-jeton").await.unwrap());
        assert!(withdraw(&db, &t1).await.unwrap());
        // Lien déjà utilisé : rien à retirer, et l'adresse n'est plus gardée.
        assert!(!withdraw(&db, &t1).await.unwrap());
        assert_eq!(csv(&db).await.unwrap().1, 0);
    }

    #[test]
    fn cellule_neutralise_les_formules() {
        assert_eq!(cell("=1+1"), "\"'=1+1\"");
        assert_eq!(cell("a\"b"), "\"a\"\"b\"");
    }
}
