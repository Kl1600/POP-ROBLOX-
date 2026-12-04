//! Abonnements (décision du 30/11, #892) : la version gratuite (plan `starter`) comprend une map ; l'abonnement unique
//! Forge Pro (plan `pro`, 24,99 €/mois) donne tout : maps illimitées et Analyse. Plus d'essai pour les nouveaux comptes
//! (un essai déjà en cours reste valable jusqu'à sa date).
//! - La catégorie Analyse (marché, maps qui marchent, démarrages, tendances vidéo) suit le plan du compte.
//! - L'onglet « Marché » d'un studio suit le plan du créateur (propriétaire) du studio : ses membres y ont
//!   accès seulement dans ce studio.
use crate::{auth::AuthUser, error::AppError, AppState};

/// Gratuit (`starter`, une map) et Forge Pro (`pro`, tout).
pub const PLANS: &[&str] = &["starter", "pro"];
/// Condition SQL « le compte a Analyse » (plan Pro ou essai en cours), sur la table users aliasée `u`.
pub const SQL_PRO: &str = "((u.plan = 'pro' AND (u.plan_source <> 'stripe' OR u.sub_status IN ('active', 'trialing', 'past_due'))) OR u.trial_until > datetime('now'))";

/// Bêta (#924, décision du 30/11 « les comptes bêta gardent leur accès pendant la bêta ») : la bêta dure tant que la
/// variable d'environnement `POP_BETA` ne vaut pas `0`. Mettre `POP_BETA=0` sur le serveur termine la bêta.
pub fn beta_en_cours() -> bool {
    std::env::var("POP_BETA")
        .map(|v| v.trim() != "0")
        .unwrap_or(true)
}
/// Condition SQL « compte bêta », sur la table users aliasée `u` : compte créé ou passé en bêta par l'équipe
/// (`plan_source = 'manual'`) ou inscrit avec un lien d'accès de la liste d'attente de la bêta.
pub const SQL_BETA: &str = "(u.plan_source = 'manual' OR EXISTS (SELECT 1 FROM waitlist w WHERE w.registered_user = u.id))";

/// Le compte est-il un compte bêta, la bêta étant en cours ? (maps illimitées pendant la bêta, #924)
pub async fn user_beta(st: &AppState, uid: i64) -> Result<bool, AppError> {
    if !beta_en_cours() {
        return Ok(false);
    }
    Ok(sqlx::query_scalar::<_, i64>(crate::sql!(
        "SELECT COUNT(*) FROM users u WHERE u.id = ? AND {SQL_BETA}"
    ))
    .bind(uid)
    .fetch_one(&st.db)
    .await?
        > 0)
}

/// Nombre de maps permis au compte : `None` = illimité (Forge Pro, essai en cours, compte bêta pendant la bêta),
/// `Some(1)` = version gratuite.
pub async fn limite_maps(st: &AppState, uid: i64) -> Result<Option<i64>, AppError> {
    if user_analyse(st, uid).await? || user_beta(st, uid).await? {
        Ok(None)
    } else {
        Ok(Some(1))
    }
}

/// Version gratuite (#892) : une map par compte. Un compte bêta n'est pas limité pendant la bêta (#924). Créer une map dans un studio dont un propriétaire n'a pas Forge Pro
/// (ni bêta Pro, ni essai en cours) est refusé dès que ce propriétaire a déjà une map dans ses studios. Un studio sans
/// propriétaire (données anciennes, tests) n'est pas limité.
pub async fn verifier_nouvelle_map(st: &AppState, sid: i64) -> Result<(), AppError> {
    let beta = if beta_en_cours() {
        format!("AND NOT {SQL_BETA}")
    } else {
        String::new()
    };
    let bloque: Option<i64> = sqlx::query_scalar(crate::sql!(
        "SELECT u.id FROM memberships m JOIN users u ON u.id = m.user_id
          WHERE m.studio_id = ? AND m.role = 'owner' AND NOT COALESCE({SQL_PRO}, 0) {beta}
            AND (SELECT COUNT(*) FROM maps mp JOIN memberships o ON o.studio_id = mp.studio_id
                  WHERE o.user_id = u.id AND o.role = 'owner') >= 1
          LIMIT 1"
    ))
    .bind(sid)
    .fetch_optional(&st.db)
    .await?;
    if bloque.is_some() {
        return Err(AppError::Guard(
            "gratuit_une_map",
            "La version gratuite comprend une map. Passez à Forge Pro pour en créer d'autres : Mon abonnement.".into(),
        ));
    }
    Ok(())
}

pub async fn user_plan(st: &AppState, uid: i64) -> Result<String, AppError> {
    Ok(sqlx::query_scalar("SELECT plan FROM users WHERE id = ?")
        .bind(uid)
        .fetch_optional(&st.db)
        .await?
        .unwrap_or_else(|| "starter".into()))
}

/// Fin de l'essai de Pro, s'il est en cours.
pub async fn trial_until(st: &AppState, uid: i64) -> Result<Option<String>, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT trial_until FROM users WHERE id = ? AND trial_until > datetime('now')",
    )
    .bind(uid)
    .fetch_optional(&st.db)
    .await?
    .flatten())
}

pub async fn user_analyse(st: &AppState, uid: i64) -> Result<bool, AppError> {
    Ok(sqlx::query_scalar::<_, i64>(crate::sql!(
        "SELECT COUNT(*) FROM users u WHERE u.id = ? AND {SQL_PRO}"
    ))
    .bind(uid)
    .fetch_one(&st.db)
    .await?
        > 0)
}

/// Le créateur du studio a-t-il un plan qui comprend Analyse ?
pub async fn studio_analyse(st: &AppState, sid: i64) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar(crate::sql!("SELECT COUNT(*) FROM memberships m JOIN users u ON u.id = m.user_id WHERE m.studio_id = ? AND m.role = 'owner' AND {SQL_PRO}"))
        .bind(sid).fetch_one(&st.db).await?;
    Ok(n > 0)
}

fn refused() -> AppError {
    AppError::Guard("plan", "Analyse est comprise dans le plan Pro.".into())
}

/// Toute la catégorie Analyse : plan du compte.
pub async fn require_analyse(st: &AppState, u: &AuthUser) -> Result<(), AppError> {
    if user_analyse(st, u.id).await? {
        Ok(())
    } else {
        Err(refused())
    }
}

/// Chiffres du marché (genres, fiche d'une île) : plan du compte, ou membre d'un studio dont le créateur a le plan.
pub async fn require_market(st: &AppState, u: &AuthUser) -> Result<(), AppError> {
    if user_analyse(st, u.id).await? {
        return Ok(());
    }
    let ok: i64 = sqlx::query_scalar(crate::sql!(
        "SELECT COUNT(*) FROM memberships me JOIN studios s ON s.id = me.studio_id AND s.personal = 0
         JOIN memberships o ON o.studio_id = s.id AND o.role = 'owner' JOIN users u ON u.id = o.user_id
         WHERE me.user_id = ? AND {SQL_PRO}",
    )).bind(u.id).fetch_one(&st.db).await?;
    if ok > 0 {
        Ok(())
    } else {
        Err(refused())
    }
}

/// Tendances vidéo d'un studio (ou de l'espace perso) : plan du créateur de ce studio.
pub async fn require_studio(st: &AppState, sid: i64) -> Result<(), AppError> {
    if studio_analyse(st, sid).await? {
        Ok(())
    } else {
        Err(refused())
    }
}

/// POP Forge (#847, décision du 30/11) : tout compte qui a accès à POP (bêta, essai, Starter, Pro) y a accès, comme au
/// site ; un compte dont l'essai est fini sans abonnement actif (`access_state` « expired ») ne l'a pas. Les
/// administrateurs de la plateforme y ont toujours accès.
pub async fn has_forge(st: &AppState, uid: i64) -> Result<bool, AppError> {
    Ok(crate::stripe::access_state(st, uid).await? == "ok"
        || crate::admin::is_admin(st, uid).await?)
}

/// Refus en français des routes propres à Forge pour un compte sans accès à POP.
pub async fn require_forge(st: &AppState, uid: i64) -> Result<(), AppError> {
    if has_forge(st, uid).await? {
        Ok(())
    } else {
        Err(AppError::Guard(
            "abonnement",
            "Votre essai est terminé : passez à Forge Pro pour continuer.".into(),
        ))
    }
}

/// `GET /api/forge/download` (#80) : dernière version publiée de l'installateur de Forge (fichier construit par le
/// workflow « relais Windows » dans web/public/downloads). Ouvert à tout compte (#404, #847).
pub async fn forge_download(
    _u: crate::auth::AuthUser,
) -> crate::error::ApiResult<serde_json::Value> {
    let dir = std::path::PathBuf::from(
        std::env::var("POP_WEB_DIR").unwrap_or_else(|_| "../web/dist".into()),
    )
    .join("downloads");
    let info: serde_json::Value = std::fs::read_to_string(dir.join("pop-forge.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let dispo = dir.join("pop-forge-setup.exe").is_file();
    Ok(axum::Json(serde_json::json!({
        "available": dispo,
        "version": info["version"],
        "date": info["date"],
        "url": if dispo { serde_json::json!("/downloads/pop-forge-setup.exe") } else { serde_json::Value::Null },
        "size": std::fs::metadata(dir.join("pop-forge-setup.exe")).map(|m| m.len()).unwrap_or(0),
    })))
}

/// `GET /api/forge/latest` (#79) : dernière version de Forge au format du module de mise à jour de Tauri (version,
/// date, signature et adresse de l'installateur). Sans fichier de signature publié : 204, « pas de mise à jour ».
/// Public : Forge l'interroge avant toute connexion. L'adresse de l'installateur est celle du POP qui répond.
pub async fn forge_latest(headers: axum::http::HeaderMap) -> axum::response::Response {
    let dir = std::path::PathBuf::from(
        std::env::var("POP_WEB_DIR").unwrap_or_else(|_| "../web/dist".into()),
    )
    .join("downloads");
    derniere_forge(&dir, &origine(&headers))
}

fn derniere_forge(dir: &std::path::Path, origine: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    let info: serde_json::Value = std::fs::read_to_string(dir.join("pop-forge.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let (Some(version), Ok(sig)) = (
        info["version"].as_str(),
        std::fs::read_to_string(dir.join("pop-forge-setup.exe.sig")),
    ) else {
        return axum::http::StatusCode::NO_CONTENT.into_response();
    };
    let date = info["date"].as_str().unwrap_or("2026-01-01");
    axum::Json(serde_json::json!({
        "version": version,
        "notes": info["notes"].as_str().unwrap_or("Nouvelle version de POP Forge."),
        "pub_date": format!("{date}T00:00:00Z"),
        "platforms": { "windows-x86_64": {
            "signature": sig.trim(),
            "url": format!("{origine}/downloads/pop-forge-setup.exe"),
        } },
    }))
    .into_response()
}

/// Adresse publique de ce POP : `POP_PUBLIC_URL`, sinon l'hôte de la requête.
fn origine(h: &axum::http::HeaderMap) -> String {
    if let Ok(u) = std::env::var("POP_PUBLIC_URL") {
        return u.trim_end_matches('/').to_string();
    }
    let hote = h
        .get("x-forwarded-host")
        .or(h.get("host"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("127.0.0.1:8080");
    let proto = h
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    format!("{proto}://{hote}")
}

#[cfg(test)]
mod tests_maj_forge {
    /// #79 : sans signature publiée, pas de mise à jour (204) ; avec, le format attendu par Tauri.
    #[tokio::test]
    async fn derniere_version() {
        use axum::http::StatusCode;
        let dir = std::env::temp_dir().join(format!("pop-maj-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = super::derniere_forge(&dir, "http://pop.test");
        assert_eq!(r.status(), StatusCode::NO_CONTENT);
        std::fs::write(
            dir.join("pop-forge.json"),
            r#"{"version":"0.3.0","date":"2026-11-26"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("pop-forge-setup.exe.sig"),
            "SIG
",
        )
        .unwrap();
        let r = super::derniere_forge(&dir, "http://pop.test");
        assert_eq!(r.status(), StatusCode::OK);
        let b = axum::body::to_bytes(r.into_body(), 1 << 16).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
        assert_eq!(v["version"], "0.3.0");
        assert_eq!(v["platforms"]["windows-x86_64"]["signature"], "SIG");
        assert_eq!(
            v["platforms"]["windows-x86_64"]["url"],
            "http://pop.test/downloads/pop-forge-setup.exe"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests_gratuit {
    // #892 : version gratuite = une map ; Forge Pro = illimité ; un studio sans propriétaire n'est pas limité.
    #[tokio::test]
    async fn une_map_en_gratuit() {
        let st = crate::test_state().await;
        let u: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, plan, plan_source) VALUES ('g@a.fr', 'G', 'x', 'starter', 'trial') RETURNING id")
            .fetch_one(&st.db).await.unwrap();
        let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(sid)
            .bind(u)
            .execute(&st.db)
            .await
            .unwrap();
        crate::studio::insert_map(&st, sid, "Une", "", None)
            .await
            .unwrap();
        let e = crate::studio::insert_map(&st, sid, "Deux", "", None)
            .await
            .unwrap_err();
        assert!(format!("{e:?}").contains("gratuit_une_map"));
        sqlx::query("UPDATE users SET plan = 'pro', plan_source = 'manual' WHERE id = ?")
            .bind(u)
            .execute(&st.db)
            .await
            .unwrap();
        crate::studio::insert_map(&st, sid, "Deux", "", None)
            .await
            .unwrap();
        let libre: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('L') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        crate::studio::insert_map(&st, libre, "A", "", None)
            .await
            .unwrap();
        crate::studio::insert_map(&st, libre, "B", "", None)
            .await
            .unwrap();
    }

    // #924 : pendant la bêta, un compte bêta sans Forge Pro (créé par l'équipe, ou inscrit par la liste d'attente)
    // crée plusieurs maps ; un compte gratuit hors bêta reste à une map.
    async fn studio_de(st: &crate::AppState, email: &str, source: &str) -> (i64, i64) {
        let u: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, plan, plan_source) VALUES (?, 'B', 'x', 'starter', ?) RETURNING id")
            .bind(email).bind(source).fetch_one(&st.db).await.unwrap();
        let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(sid)
            .bind(u)
            .execute(&st.db)
            .await
            .unwrap();
        (u, sid)
    }

    #[tokio::test]
    async fn maps_illimitees_en_beta() {
        let st = crate::test_state().await;
        // Compte bêta créé par l'équipe (plan starter, source manual) : 3 maps.
        let (u, sid) = studio_de(&st, "beta@a.fr", "manual").await;
        for n in ["Une", "Deux", "Trois"] {
            crate::studio::insert_map(&st, sid, n, "", None)
                .await
                .unwrap();
        }
        assert!(crate::billing::user_beta(&st, u).await.unwrap());
        assert_eq!(crate::billing::limite_maps(&st, u).await.unwrap(), None);
        // Compte inscrit avec un lien d'accès de la liste d'attente de la bêta : 3 maps aussi.
        let (w, wsid) = studio_de(&st, "liste@a.fr", "trial").await;
        sqlx::query("INSERT INTO waitlist (email, name, status, registered_user) VALUES ('liste@a.fr', 'L', 'registered', ?)")
            .bind(w).execute(&st.db).await.unwrap();
        for n in ["Une", "Deux", "Trois"] {
            crate::studio::insert_map(&st, wsid, n, "", None)
                .await
                .unwrap();
        }
        // Compte gratuit hors bêta : une map, puis refus.
        let (g, gsid) = studio_de(&st, "gratuit@a.fr", "trial").await;
        crate::studio::insert_map(&st, gsid, "Une", "", None)
            .await
            .unwrap();
        let e = crate::studio::insert_map(&st, gsid, "Deux", "", None)
            .await
            .unwrap_err();
        assert!(format!("{e:?}").contains("gratuit_une_map"));
        assert!(!crate::billing::user_beta(&st, g).await.unwrap());
        assert_eq!(crate::billing::limite_maps(&st, g).await.unwrap(), Some(1));
    }
}
