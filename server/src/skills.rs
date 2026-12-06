//! Compétences (#113) : consignes que les IA connectées lisent avant de travailler. Celles de POP sont dans
//! `server/skills/` (la « recette » de POP) ; celles du studio sont écrites par l'équipe (membre et plus).
use crate::{
    access::{studio_role, Role},
    auth::AuthUser,
    error::{bad, check_len, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Compétences fournies par POP : (nom, titre, contenu). Chaque fait Roblox est vérifié dans la doc officielle
/// (create.roblox.com/docs) ; la source est en tête de chaque fichier.
pub const POP: &[(&str, &str, &str)] = &[
    (
        "luau",
        "Écrire du Luau pour Roblox : types de scripts, emplacements, ModuleScripts",
        include_str!("../skills/luau.md"),
    ),
    (
        "client-serveur",
        "Client et serveur : RemoteEvents, RemoteFunctions et sécurité (ne jamais faire confiance au client)",
        include_str!("../skills/client-serveur.md"),
    ),
    (
        "donnees",
        "Sauvegarder avec DataStoreService",
        include_str!("../skills/donnees.md"),
    ),
    (
        "achats",
        "Vendre avec MarketplaceService : passes et produits de développeur",
        include_str!("../skills/achats.md"),
    ),
    (
        "teleportation",
        "Téléporter avec TeleportService",
        include_str!("../skills/teleportation.md"),
    ),
    (
        "test-studio",
        "Construire et tester dans Roblox Studio : scripts (write_script), test de jeu, voir (screenshot), jouer, lire la sortie, assets",
        include_str!("../skills/test-studio.md"),
    ),
    (
        "regles-roblox",
        "Règles de Roblox à respecter : Community Standards, filtrage du texte, maturité, publication",
        include_str!("../skills/regles-roblox.md"),
    ),
    (
        "blockout",
        "Faire un blockout lisible, en couleurs",
        include_str!("../skills/blockout.md"),
    ),
    (
        "studio3d",
        "Modéliser avec Blender pour Roblox : échelle en studs, méthode, budgets, envoi sur Roblox",
        include_str!("../skills/studio3d.md"),
    ),
];

/// Exemples de scripts Blender vérifiés (#959), lus avec `get_skill` et `blender:<nom>` ; vérifiés par
/// `tools/blender_exemples.py`.
pub const EXEMPLES_BLENDER: &[(&str, &str)] = &[
    ("caisse", include_str!("../skills/blender/caisse.py")),
    ("barriere", include_str!("../skills/blender/barriere.py")),
    ("rocher", include_str!("../skills/blender/rocher.py")),
    ("arbre", include_str!("../skills/blender/arbre.py")),
    (
        "mur_modulaire",
        include_str!("../skills/blender/mur_modulaire.py"),
    ),
    // #965 : exemples repris de EL4CTEO/blender-skills (MIT), chacun le dit dans son en-tête.
    (
        "caisse_munitions",
        include_str!("../skills/blender/caisse_munitions.py"),
    ),
    (
        "table_controlee",
        include_str!("../skills/blender/table_controlee.py"),
    ),
    (
        "amas_rochers",
        include_str!("../skills/blender/amas_rochers.py"),
    ),
    (
        "sol_modulaire",
        include_str!("../skills/blender/sol_modulaire.py"),
    ),
    (
        "champignon_toon",
        include_str!("../skills/blender/champignon_toon.py"),
    ),
];

/// Compétences Blender détaillées (#965), adaptées de EL4CTEO/blender-skills (MIT, licence dans
/// `server/skills/blender/LICENSE-blender-skills.md`) : lues avec `get_skill` et `blender:<sujet>` ; la compétence
/// d'entrée (studio3d, §8) dit laquelle lire.
pub const COMPETENCES_BLENDER: &[(&str, &str, &str)] = &[
    (
        "bases",
        "Blender dans POP Roblox : bases du code bpy, API 5.x",
        include_str!("../skills/blender/bases.md"),
    ),
    (
        "scene",
        "Blender : unités, noms, pivot, propreté de la scène",
        include_str!("../skills/blender/scene.md"),
    ),
    (
        "hardsurface",
        "Blender : modélisation hard-surface (biseaux, booléens, normales)",
        include_str!("../skills/blender/hardsurface.md"),
    ),
    (
        "retopo-uv",
        "Blender : retopologie, Decimate, UV et densité de texels",
        include_str!("../skills/blender/retopo-uv.md"),
    ),
    (
        "materiaux",
        "Blender : matériaux PBR justes, valeurs mesurées",
        include_str!("../skills/blender/materiaux.md"),
    ),
    (
        "texturage",
        "Blender : usure, saleté, décalques, trim sheets",
        include_str!("../skills/blender/texturage.md"),
    ),
    (
        "cuisson",
        "Blender : cuisson de textures (état dans POP)",
        include_str!("../skills/blender/cuisson.md"),
    ),
    (
        "optimisation",
        "Blender : optimiser pour Roblox (triangles, matériaux, nettoyage)",
        include_str!("../skills/blender/optimisation.md"),
    ),
    (
        "controle",
        "Blender : contrôle qualité d'un asset",
        include_str!("../skills/blender/controle.md"),
    ),
    (
        "export",
        "Blender : exporter vers Roblox (FBX, limites, envoi, insertion dans Studio)",
        include_str!("../skills/blender/export.md"),
    ),
    (
        "decor",
        "Blender : décor, kits modulaires et amas",
        include_str!("../skills/blender/decor.md"),
    ),
    (
        "stylise",
        "Blender : style cartoon (couleurs plates, contour)",
        include_str!("../skills/blender/stylise.md"),
    ),
    (
        "recettes",
        "Blender : recettes de bout en bout pour Roblox",
        include_str!("../skills/blender/recettes.md"),
    ),
];

/// Liste des compétences (POP puis studio), sans le contenu.
pub async fn liste(st: &AppState, studio_id: i64) -> Result<Vec<Value>, AppError> {
    let mut out: Vec<Value> = POP
        .iter()
        .map(|(n, t, _)| json!({ "name": n, "title": t, "source": "pop" }))
        .chain(COMPETENCES_BLENDER.iter().map(
            |(n, t, _)| json!({ "name": format!("blender:{n}"), "title": t, "source": "pop" }),
        ))
        .collect();
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, name, title, updated_at FROM skills WHERE studio_id = ? ORDER BY name",
    )
    .bind(studio_id)
    .fetch_all(&st.db)
    .await?;
    out.extend(rows.into_iter().map(
        |r| json!({ "id": r.0, "name": r.1, "title": r.2, "source": "studio", "updated_at": r.3 }),
    ));
    Ok(out)
}

/// Une compétence par son nom : celle du studio si elle existe, sinon celle de POP.
pub async fn lire(st: &AppState, studio_id: i64, name: &str) -> Result<Value, AppError> {
    let r: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, title, content FROM skills WHERE studio_id = ? AND name = ?")
            .bind(studio_id)
            .bind(name)
            .fetch_optional(&st.db)
            .await?;
    if let Some((id, title, content)) = r {
        return Ok(
            json!({ "id": id, "name": name, "title": title, "content": content, "source": "studio" }),
        );
    }
    if let Some(ex) = name.strip_prefix("blender:") {
        if let Some((n, t, c)) = COMPETENCES_BLENDER.iter().find(|(n, _, _)| *n == ex) {
            return Ok(
                json!({ "name": format!("blender:{n}"), "title": t, "content": c, "source": "pop" }),
            );
        }
        return EXEMPLES_BLENDER
            .iter()
            .find(|(n, _)| *n == ex)
            .map(|(n, c)| json!({ "name": name, "title": format!("Exemple Blender vérifié : {n}"), "content": c, "source": "pop", "usage": "Adaptez ce script (dimensions, couleurs, formes) puis envoyez-le avec blender_build." }))
            // Même message que pour une compétence (déjà traduit) ; la liste des exemples est dans studio3d.
            .ok_or_else(|| bad(format!("Compétence inconnue : {name}. Voir list_skills.")));
    }
    // « blender » : la compétence Blender s'appelle studio3d (nom d'origine, #327).
    let name = if name == "blender" { "studio3d" } else { name };
    POP.iter()
        .find(|(n, _, _)| *n == name)
        .map(|(n, t, c)| json!({ "name": n, "title": t, "content": c, "source": "pop" }))
        .ok_or_else(|| bad(format!("Compétence inconnue : {name}. Voir list_skills.")))
}

pub async fn list(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    studio_role(&st, &u, sid).await?;
    Ok(Json(json!(liste(&st, sid).await?)))
}

pub async fn get(
    State(st): State<AppState>,
    u: AuthUser,
    Path((sid, name)): Path<(i64, String)>,
) -> ApiResult<Value> {
    studio_role(&st, &u, sid).await?;
    Ok(Json(lire(&st, sid, &name).await?))
}

#[derive(Deserialize)]
pub struct SkillIn {
    name: String,
    title: String,
    content: String,
}

/// Ajoute ou remplace une compétence du studio (membre et plus).
pub async fn save(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
    Json(b): Json<SkillIn>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Member {
        return Err(AppError::Forbidden);
    }
    let name = b.name.trim().to_lowercase();
    if name.is_empty()
        || name.len() > 40
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(bad(
            "Nom : lettres sans accent, chiffres et tirets, 40 au plus (ex. regles-du-studio).",
        ));
    }
    check_len("Titre", &b.title, 1, 120)?;
    check_len("Contenu", &b.content, 1, 20_000)?;
    let id: i64 = sqlx::query_scalar("INSERT INTO skills (studio_id, name, title, content, author_id) VALUES (?, ?, ?, ?, ?) ON CONFLICT(studio_id, name) DO UPDATE SET title = excluded.title, content = excluded.content, author_id = excluded.author_id, updated_at = datetime('now') RETURNING id")
        .bind(sid).bind(&name).bind(b.title.trim()).bind(&b.content).bind(u.id).fetch_one(&st.db).await?;
    Ok(Json(json!({ "id": id, "name": name })))
}

pub async fn delete(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let sid: i64 = sqlx::query_scalar("SELECT studio_id FROM skills WHERE id = ?")
        .bind(id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NotFound)?;
    if studio_role(&st, &u, sid).await? < Role::Member {
        return Err(AppError::Forbidden);
    }
    sqlx::query("DELETE FROM skills WHERE id = ?")
        .bind(id)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn membre(st: &AppState, email: &str, studio: i64, role: &str) -> AuthUser {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (email, name, password_hash) VALUES (?, ?, 'x') RETURNING id",
        )
        .bind(email)
        .bind(email)
        .fetch_one(&st.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)")
            .bind(studio)
            .bind(id)
            .bind(role)
            .execute(&st.db)
            .await
            .unwrap();
        AuthUser {
            id,
            email: email.into(),
            name: email.into(),
            sid: String::new(),
        }
    }

    #[tokio::test]
    async fn competences() {
        let st = crate::test_state().await;
        let s1: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('A') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let s2: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('B') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let m = membre(&st, "m@a.fr", s1, "member").await;
        let v = membre(&st, "v@a.fr", s1, "viewer").await;
        let o = membre(&st, "o@b.fr", s2, "owner").await;
        // Les compétences de POP sont là pour tous, avec leur contenu.
        let Json(l) = list(State(st.clone()), v.clone(), Path(s1)).await.unwrap();
        assert_eq!(
            l.as_array().unwrap().len(),
            POP.len() + COMPETENCES_BLENDER.len()
        );
        // Compétences Roblox (étape 3) : plus aucune compétence UEFN, et les points clés de la doc Roblox sont là.
        let noms = liste(&st, s1).await.unwrap();
        for ancienne in [
            "verse",
            "appareils",
            "session-test",
            "lore",
            "level-design",
            "habillage",
            "rangement",
            "miniature",
        ] {
            assert!(
                !noms.iter().any(|s| s["name"] == ancienne),
                "{ancienne} encore listée"
            );
            assert!(lire(&st, s1, ancienne).await.is_err(), "{ancienne}");
        }
        for (nom, faits) in [
            (
                "luau",
                &[
                    "RunContext",
                    "ModuleScript",
                    "LocalScript",
                    "ServerScriptService",
                    "task.wait",
                ][..],
            ),
            (
                "client-serveur",
                &[
                    "FireServer",
                    "OnServerEvent",
                    "InvokeClient",
                    "math.isfinite",
                    "FilterStringAsync",
                ][..],
            ),
            (
                "donnees",
                &[
                    "pcall",
                    "UpdateAsync",
                    "Enable Studio Access to API Services",
                    "BindToClose",
                    "LocalScript",
                ][..],
            ),
            (
                "achats",
                &[
                    "ProcessReceipt",
                    "PurchaseGranted",
                    "NotProcessedYet",
                    "PurchaseId",
                    "UserOwnsGamePassAsync",
                ][..],
            ),
            (
                "teleportation",
                &["TeleportAsync", "TeleportInitFailed", "GetJoinData"][..],
            ),
            (
                "test-studio",
                &[
                    "get_console_output",
                    "start_stop_play",
                    "execute_luau",
                    "save_place",
                    "write_script",
                    "patch_script",
                    "playtest_output",
                    "run_luau",
                    "empty_trash",
                    "stop_playtest",
                ][..],
            ),
            (
                "regles-roblox",
                &["Community Standards", "Restricted", "FilterStringAsync"][..],
            ),
        ] {
            let c = get(State(st.clone()), v.clone(), Path((s1, nom.into())))
                .await
                .unwrap()
                .0["content"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(
                c.contains("create.roblox.com") || c.contains("about.roblox.com"),
                "{nom} : source"
            );
            for f in faits {
                assert!(c.contains(f), "{nom} ne parle pas de {f}");
            }
            assert!(
                !c.contains("UEFN") && !c.contains("Verse"),
                "{nom} parle encore d'UEFN"
            );
        }
        // Blockout en couleurs (#667) : listé, palette gardée, en Roblox (Part ancrée, studs).
        assert!(noms.iter().any(|s| s["name"] == "blockout"));
        let bl = lire(&st, s1, "blockout").await.unwrap();
        let c = bl["content"].as_str().unwrap();
        assert!(
            c.contains("equipe-a") && c.contains("Anchored = true") && c.contains("stud"),
            "{c}"
        );
        assert!(!c.contains("Fortnite") && !c.contains("UEFN"), "{c}");
        // Un membre ajoute une compétence ; l'invité ne peut pas.
        let b = |n: &str| {
            Json(serde_json::from_value::<SkillIn>(json!({ "name": n, "title": "Règles du studio", "content": "Toujours nommer en français." })).unwrap())
        };
        save(
            State(st.clone()),
            m.clone(),
            Path(s1),
            b("regles-du-studio"),
        )
        .await
        .unwrap();
        assert!(matches!(
            save(State(st.clone()), v.clone(), Path(s1), b("x")).await,
            Err(AppError::Forbidden)
        ));
        assert!(
            save(State(st.clone()), m.clone(), Path(s1), b("Mauvais nom !"))
                .await
                .is_err()
        );
        let Json(l) = list(State(st.clone()), v.clone(), Path(s1)).await.unwrap();
        assert_eq!(
            l.as_array().unwrap().len(),
            POP.len() + COMPETENCES_BLENDER.len() + 1
        );
        // Un autre studio ne la voit pas.
        assert!(get(
            State(st.clone()),
            o.clone(),
            Path((s2, "regles-du-studio".into()))
        )
        .await
        .is_err());
        assert!(list(State(st.clone()), o.clone(), Path(s1)).await.is_err());
    }

    /// #958, #959 : la compétence Blender (aussi sous le nom « blender ») donne l'échelle de Roblox, la méthode, les
    /// limites et les exemples ;
    /// chaque exemple qu'elle cite se lit avec get_skill et utilise les outils de POP.
    #[tokio::test]
    async fn competence_blender() {
        let st = crate::test_state().await;
        for nom in ["studio3d", "blender"] {
            let c = lire(&st, 1, nom).await.unwrap()["content"]
                .as_str()
                .unwrap()
                .to_string();
            for x in [
                "1 stud = 28 cm",
                "dimensions_studs",
                "20 000 triangles",
                "Blockout",
                "UV",
                "blender_vers_roblox",
                "inserer_asset",
                "Regardez la planche",
                "script.py, ligne N",
            ] {
                assert!(c.contains(x), "{nom} : {x}");
            }
            for (n, _) in EXEMPLES_BLENDER {
                assert!(c.contains(&format!("`blender:{n}`")), "{n} cité");
            }
        }
        for (n, script) in EXEMPLES_BLENDER {
            let r = lire(&st, 1, &format!("blender:{n}")).await.unwrap();
            assert_eq!(r["content"], *script);
            assert!(
                script.contains("# ATTENDU dimensions_cm=") && script.contains("pop_finaliser(")
            );
        }
        let e = lire(&st, 1, "blender:fusee").await.unwrap_err();
        assert!(format!("{e:?}").contains("blender:fusee"), "{e:?}");
    }

    /// #965 : les compétences reprises de EL4CTEO/blender-skills sont listées et lues sous `blender:<sujet>`, avec la
    /// mention MIT ; la compétence d'entrée oriente vers chacune ; les exemples repris le disent aussi.
    #[tokio::test]
    async fn competences_blender_reprises() {
        let st = crate::test_state().await;
        let liste = liste(&st, 1).await.unwrap();
        let entree = lire(&st, 1, "blender").await.unwrap()["content"]
            .as_str()
            .unwrap()
            .to_string();
        let orientation = &entree[entree.find("## 8.").expect("§8 d'orientation")..];
        for (n, titre, contenu) in COMPETENCES_BLENDER {
            let nom = format!("blender:{n}");
            assert!(
                liste
                    .iter()
                    .any(|s| s["name"] == nom && s["title"] == *titre),
                "{nom} listée"
            );
            let r = lire(&st, 1, &nom).await.unwrap();
            assert_eq!(r["name"], nom);
            assert_eq!(r["content"], *contenu);
            assert!(
                contenu.contains("Adapté de EL4CTEO/blender-skills (MIT)")
                    && contenu.contains("LICENSE-blender-skills.md"),
                "{nom} : mention MIT"
            );
            assert!(orientation.contains(&format!("`{nom}`")), "{nom} orientée");
            // Ce qu'une compétence cite comme exemple vérifié existe.
            for (i, _) in contenu.match_indices("`blender:") {
                let cite = &contenu[i + 1..i + 1 + contenu[i + 1..].find('`').unwrap()];
                assert!(lire(&st, 1, cite).await.is_ok(), "{nom} cite {cite}");
            }
        }
        // Orientation : une demande → la bonne compétence (une ligne du tableau du §8).
        for (demande, nom) in [
            ("cartoon", "blender:stylise"),
            ("kit modulaire", "blender:decor"),
            ("trop de triangles", "blender:optimisation"),
            ("faces noires", "blender:controle"),
            ("objet dur", "blender:hardsurface"),
            ("FBX", "blender:export"),
        ] {
            let ligne = orientation
                .lines()
                .find(|l| l.contains(demande))
                .unwrap_or_else(|| panic!("aucune ligne pour {demande}"));
            assert!(ligne.contains(&format!("`{nom}`")), "{demande} → {ligne}");
        }
        let licence = include_str!("../skills/blender/LICENSE-blender-skills.md");
        assert!(licence.contains("Copyright (c) 2026 EL4CTEO") && licence.contains("MIT License"));
        for n in [
            "caisse_munitions",
            "table_controlee",
            "amas_rochers",
            "sol_modulaire",
            "champignon_toon",
        ] {
            let c = lire(&st, 1, &format!("blender:{n}")).await.unwrap()["content"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(c.contains("Adapté de EL4CTEO/blender-skills (MIT)"), "{n}");
        }
    }
}
