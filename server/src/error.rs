use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Erreur renvoyée par l'API. Les messages internes ne sont jamais exposés au client.
#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict(String),
    TooMany,
    /// Trop de demandes, avec un message qui dit quand réessayer.
    TooManyMsg(String),
    /// Refus avec un code que l'interface sait traiter (ex. confirmation du mot de passe pour l'administration).
    Guard(&'static str, String),
    Internal(anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Guard(c, m) = &self {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": m, "code": c })),
            )
                .into_response();
        }
        let (code, msg) = match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "Connexion requise.".into()),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                "Action non autorisée pour votre rôle.".into(),
            ),
            AppError::NotFound => (StatusCode::NOT_FOUND, "Introuvable.".into()),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m),
            AppError::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "Trop de tentatives, réessayez dans une minute.".into(),
            ),
            AppError::TooManyMsg(m) => (StatusCode::TOO_MANY_REQUESTS, m),
            AppError::Guard(_, m) => (StatusCode::FORBIDDEN, m),
            AppError::Internal(e) => {
                tracing::error!("erreur interne : {e:?}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Erreur interne.".into())
            }
        };
        (code, Json(json!({ "error": msg }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => AppError::NotFound,
            other => AppError::Internal(other.into()),
        }
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Internal(e.into())
    }
}

pub type ApiResult<T> = Result<Json<T>, AppError>;

pub fn bad(msg: impl Into<String>) -> AppError {
    AppError::BadRequest(msg.into())
}

/// Vérifie la longueur d'un texte saisi par l'utilisateur.
pub fn check_len(field: &str, v: &str, min: usize, max: usize) -> Result<(), AppError> {
    let n = v.trim().chars().count();
    if n < min || n > max {
        return Err(bad(format!(
            "« {field} » doit faire entre {min} et {max} caractères."
        )));
    }
    Ok(())
}

/// Caractères refusés dans un nom affiché (utilisateur, studio, map, #977) : ceux du code (balises, gabarits,
/// variables, échappements) et les caractères de contrôle. Un nom ne sert qu'à être lu : rien ne doit pouvoir y
/// glisser un script, ni une consigne déguisée pour une page ou pour une IA qui le lit.
pub fn caractere_interdit_nom(c: char) -> bool {
    matches!(
        c,
        '<' | '>' | '{' | '}' | '[' | ']' | '`' | '$' | '\\' | '|' | '^' | '~'
    ) || c.is_control()
}

/// Longueur et caractères d'un nom affiché (#977).
pub fn check_nom(field: &str, v: &str, min: usize, max: usize) -> Result<(), AppError> {
    check_len(field, v, min, max)?;
    if v.chars().any(caractere_interdit_nom) {
        return Err(bad(format!(
            "« {field} » ne peut pas contenir ces caractères : < > {{ }} [ ] ` $ \\ | ^ ~"
        )));
    }
    Ok(())
}

/// Nom venu d'un service extérieur (Google, Discord, #977) : on retire les caractères refusés au lieu de refuser.
pub fn nettoyer_nom(v: &str) -> String {
    v.chars()
        .filter(|c| !caractere_interdit_nom(*c))
        .collect::<String>()
        .trim()
        .to_string()
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Le message lisible (affiché dans le suivi d'envoi Verse, #5) ; le détail technique reste dans `{:?}`.
        match self {
            AppError::BadRequest(m)
            | AppError::Conflict(m)
            | AppError::TooManyMsg(m)
            | AppError::Guard(_, m) => f.write_str(m),
            AppError::Unauthorized => f.write_str("Connexion requise."),
            AppError::Forbidden => f.write_str("Action non autorisée pour votre rôle."),
            AppError::NotFound => f.write_str("Introuvable."),
            AppError::TooMany => f.write_str("Trop de tentatives, réessayez dans une minute."),
            AppError::Internal(e) => write!(f, "Erreur interne : {e}"),
        }
    }
}
impl std::error::Error for AppError {}

#[cfg(test)]
mod traductions {
    //! Contrôle de #585 : tout message d'erreur affiché par l'interface (`bad`, `Conflict`, `BadRequest`, `TooManyMsg`,
    //! `Guard`) a son anglais dans `web/src/i18n/app-en.ts`, où `tx()` le trouve (phrase exacte ou modèle `{0}`).
    //! Les messages de `mcp.rs`, lus par les IA, restent en français (KB/DECISIONS.md, 28/11).
    use regex::Regex;
    use std::collections::BTreeMap;
    use std::path::Path;

    fn fichiers(d: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                fichiers(&p, out)
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p)
            }
        }
    }

    /// `"« {field} » doit faire…"` → `« {0} » doit faire…` ; `{{` et `}}` redeviennent des accolades.
    fn modele(brut: &str) -> String {
        // Continuation de ligne Rust : une barre oblique inversée en fin de ligne, puis l'indentation.
        let t = Regex::new(r"\\\n\s*").unwrap().replace_all(brut, "");
        let t = t.replace("{{", "\u{1}").replace("}}", "\u{2}");
        let mut n = 0;
        let t = Regex::new(r"\{[^{}]*\}")
            .unwrap()
            .replace_all(&t, |_: &regex::Captures| {
                n += 1;
                format!("{{{}}}", n - 1)
            });
        t.replace('\u{1}', "{")
            .replace('\u{2}', "}")
            .replace("\\\"", "\"")
            .replace("\\n", "\n")
    }

    #[test]
    fn chaque_erreur_affichee_a_son_anglais() {
        let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let en = std::fs::read_to_string(racine.join("../web/src/i18n/app-en.ts")).unwrap();
        let cles: std::collections::HashSet<String> = Regex::new(r#"(?m)^\s*"((?:[^"\\]|\\.)*)":"#)
            .unwrap()
            .captures_iter(&en)
            .map(|c| c[1].replace("\\\"", "\"").replace("\\n", "\n"))
            .collect();
        let appel = Regex::new(
            r#"(?:\bbad\(|AppError::(?:Conflict|BadRequest|TooManyMsg)\(|AppError::Guard\(\s*"[^"]*"\s*,)\s*(?:format!\(\s*)?&?"((?:[^"\\]|\\.)*)""#,
        )
        .unwrap();
        let mut sources = vec![];
        fichiers(&racine.join("src"), &mut sources);
        let mut manquants = BTreeMap::new();
        for f in sources {
            if f.file_name().is_some_and(|n| n == "mcp.rs") {
                continue;
            }
            let t = std::fs::read_to_string(&f).unwrap();
            let code = t.split("#[cfg(test)]").next().unwrap_or("");
            for c in appel.captures_iter(code) {
                let m = modele(&c[1]);
                if !cles.contains(&m) {
                    let ligne = code[..c.get(0).unwrap().start()].matches('\n').count() + 1;
                    manquants.entry(m).or_insert(format!(
                        "{}:{ligne}",
                        f.strip_prefix(racine).unwrap_or(&f).display()
                    ));
                }
            }
        }
        assert!(
            manquants.is_empty(),
            "{} message(s) d'erreur sans anglais dans web/src/i18n/app-en.ts (clé = la phrase française, {{0}} pour \
             chaque valeur variable) :\n{}",
            manquants.len(),
            manquants
                .iter()
                .map(|(m, o)| format!("  {o}  {m:?}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    #[test]
    fn le_controle_voit_un_message_sans_anglais() {
        // Critère 3 de #585 : un nouveau bad("…") français sans anglais serait signalé.
        let appel = Regex::new(r#"\bbad\(\s*(?:format!\(\s*)?&?"((?:[^"\\]|\\.)*)""#).unwrap();
        let c = appel
            .captures(r#"return Err(bad(format!("Message tout neuf {x} sans traduction.")));"#)
            .unwrap();
        assert_eq!(modele(&c[1]), "Message tout neuf {0} sans traduction.");
    }

    /// Libellés des actions UEFN (`Ok((« libellé », …))` dans uefn.rs) : dernière action d'un agent et journal des
    /// actions, traduits par `txAction()` (#673). Un modèle sans texte fixe (« {0} {1} ») n'est pas contrôlé.
    fn libelles_sans_anglais(code: &str, cles: &std::collections::HashSet<String>) -> Vec<String> {
        let libelle = Regex::new(r#"Ok\(\(\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)*)""#).unwrap();
        let mut out = vec![];
        for c in libelle.captures_iter(code) {
            let m = modele(&c[1]);
            let fixe = Regex::new(r"\{\d+\}").unwrap().replace_all(&m, "");
            if fixe.trim().chars().any(char::is_alphabetic) && !cles.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    #[test]
    fn chaque_libelle_d_action_uefn_a_son_anglais() {
        let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let en = std::fs::read_to_string(racine.join("../web/src/i18n/app-en.ts")).unwrap();
        let cles: std::collections::HashSet<String> = Regex::new(r#"(?m)^\s*"((?:[^"\\]|\\.)*)":"#)
            .unwrap()
            .captures_iter(&en)
            .map(|c| c[1].replace("\\\"", "\"").replace("\\n", "\n"))
            .collect();
        let t = std::fs::read_to_string(racine.join("src/uefn.rs")).unwrap();
        let code = t.split("#[cfg(test)]").next().unwrap_or("");
        let manquants = libelles_sans_anglais(code, &cles);
        assert!(
            manquants.is_empty(),
            "{} libellé(s) d'action UEFN (src/uefn.rs) sans anglais dans web/src/i18n/app-en.ts : {manquants:?}",
            manquants.len()
        );
        // Critère 3 de #673 : un nouveau libellé français sans anglais serait signalé.
        assert_eq!(
            libelles_sans_anglais(
                r#"Ok((format!("Peinture du sol : {quoi}"), Value::Null, None))"#,
                &cles
            ),
            vec!["Peinture du sol : {0}".to_string()]
        );
    }
}
