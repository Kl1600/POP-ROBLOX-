//! Liaison UEFN simplifiée : POP Forge relie tous les projets UEFN du PC avec un code de studio (#404).
//! Au premier lancement, le relais envoie les projets UEFN trouvés sur le PC ; POP crée une map par projet.
use crate::{
    access::{studio_role, Role},
    auth::{random_token, sha256_hex, AuthUser},
    error::{bad, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Code de studio valable 24 h (#404) : POP Forge l'utilise pour créer la map de chaque projet UEFN du PC et les
/// relier d'un coup (`/api/relay/pair-studio`). Remplace le pop-link.exe « déjà configuré ».
pub async fn code(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Member {
        return Err(AppError::Forbidden);
    }
    let code = random_token()[..24].to_string();
    sqlx::query("INSERT INTO studio_pairings (code_hash, studio_id, user_id, expires_at) VALUES (?, ?, ?, datetime('now', '+1 day'))")
        .bind(sha256_hex(&code)).bind(sid).bind(u.id).execute(&st.db).await?;
    Ok(Json(json!({ "code": code })))
}

#[derive(Deserialize)]
pub struct ProjectIn {
    name: String,
    /// Espace Creator du projet (`klmaps@fortnite.com`), lu par le relais dans `projectVersePath` (#143).
    #[serde(default)]
    creator_space: Option<String>,
    /// Identifiant Lore du projet (`.lore/id`), s'il existe.
    #[serde(default)]
    lore_id: Option<String>,
}

/// Espace Creator normalisé : `klmaps@fortnite.com`, en minuscules ; vide → aucun.
pub fn espace(s: Option<&str>) -> Option<String> {
    let s = s?.trim().trim_matches('/').to_lowercase();
    let s = s.split('/').next().unwrap_or("").to_string();
    (!s.is_empty() && s.len() <= 120 && s.contains('@')).then_some(s)
}

/// Studio où ranger un projet de l'espace `space` (#143) : celui relié à cet espace dont la personne est admin,
/// sinon celui du code de liaison.
async fn studio_cible(
    st: &AppState,
    uid: i64,
    sid: i64,
    space: Option<&str>,
) -> Result<i64, AppError> {
    let Some(space) = space else { return Ok(sid) };
    let relie: Option<i64> = sqlx::query_scalar(
        "SELECT s.id FROM studios s JOIN memberships m ON m.studio_id = s.id WHERE s.creator_space = ? AND m.user_id = ? AND m.role IN ('owner', 'admin') ORDER BY s.id LIMIT 1",
    )
    .bind(space)
    .bind(uid)
    .fetch_optional(&st.db)
    .await?;
    Ok(relie.unwrap_or(sid))
}

/// Map déjà créée pour ce projet (#143) : même id Lore dans un studio de la personne, sinon même nom dans le
/// studio cible, sinon même nom et même espace Creator dans un studio de la personne.
async fn map_existante(
    st: &AppState,
    uid: i64,
    cible: i64,
    name: &str,
    space: Option<&str>,
    lore: Option<&str>,
) -> Result<Option<i64>, AppError> {
    if let Some(l) = lore {
        let m: Option<i64> = sqlx::query_scalar("SELECT p.id FROM maps p JOIN memberships m ON m.studio_id = p.studio_id WHERE m.user_id = ? AND p.lore_id = ? ORDER BY p.id LIMIT 1")
            .bind(uid).bind(l).fetch_optional(&st.db).await?;
        if m.is_some() {
            return Ok(m);
        }
    }
    let m: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM maps WHERE studio_id = ? AND lower(name) = lower(?) ORDER BY id LIMIT 1",
    )
    .bind(cible)
    .bind(name)
    .fetch_optional(&st.db)
    .await?;
    if m.is_some() {
        return Ok(m);
    }
    let Some(space) = space else { return Ok(None) };
    Ok(sqlx::query_scalar("SELECT p.id FROM maps p JOIN memberships m ON m.studio_id = p.studio_id WHERE m.user_id = ? AND lower(p.name) = lower(?) AND p.creator_space = ? ORDER BY p.id LIMIT 1")
        .bind(uid).bind(name).bind(space).fetch_optional(&st.db).await?)
}

#[derive(Deserialize)]
pub struct PairStudioIn {
    code: String,
    device: Option<String>,
    projects: Vec<ProjectIn>,
}

/// Appelé par le relais : une map par projet UEFN (réutilise la map du même nom), un jeton par map.
pub async fn pair_studio(
    State(st): State<AppState>,
    Json(b): Json<PairStudioIn>,
) -> ApiResult<Value> {
    let row: Option<(i64, i64)> = sqlx::query_as("SELECT studio_id, user_id FROM studio_pairings WHERE code_hash = ? AND expires_at > datetime('now')").bind(sha256_hex(b.code.trim())).fetch_optional(&st.db).await?;
    let (sid, uid) = row.ok_or_else(|| {
        bad("Code expiré : relancez « Créer les maps et relier » dans POP Forge.")
    })?;
    if b.projects.is_empty() {
        return Err(bad(
            "Aucun projet UEFN trouvé sur ce PC (Documents\\Fortnite Projects).",
        ));
    }
    let device = b
        .device
        .unwrap_or_else(|| "PC UEFN".into())
        .chars()
        .take(60)
        .collect::<String>();
    // Le premier espace Creator vu en solo devient celui de la personne (le plus fréquent de cette liaison) :
    // ses propres projets ne sont pas proposés « à ranger » (#143).
    if crate::studio::is_personal(&st, sid).await? {
        let a: Option<String> = sqlx::query_scalar("SELECT creator_space FROM users WHERE id = ?")
            .bind(uid)
            .fetch_one(&st.db)
            .await?;
        if a.is_none() {
            let mut n: Vec<(String, usize)> = vec![];
            for p in &b.projects {
                if let Some(e) = espace(p.creator_space.as_deref()) {
                    match n.iter_mut().find(|x| x.0 == e) {
                        Some(x) => x.1 += 1,
                        None => n.push((e, 1)),
                    }
                }
            }
            if let Some((e, _)) = n.iter().fold(None::<&(String, usize)>, |m, x| match m {
                Some(m) if m.1 >= x.1 => Some(m),
                _ => Some(x),
            }) {
                sqlx::query("UPDATE users SET creator_space = ? WHERE id = ?")
                    .bind(e)
                    .bind(uid)
                    .execute(&st.db)
                    .await?;
            }
        }
    }
    let mut links = vec![];
    let (mut refuses, mut refus) = (Vec::<String>::new(), None::<AppError>);
    for p in b.projects.iter().take(40) {
        let name: String = p.name.trim().chars().take(80).collect();
        if name.is_empty() {
            continue;
        }
        let space = espace(p.creator_space.as_deref());
        let lore: Option<String> = p
            .lore_id
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty() && l.len() <= 100)
            .map(String::from);
        let cible = studio_cible(&st, uid, sid, space.as_deref()).await?;
        // #153 : sans map trouvée par #143, une seule map du même nom dans un autre studio où la personne peut éditer
        // est reliée telle quelle, sans créer de double ; plusieurs : on ne choisit pas, le projet n'est pas relié ici.
        let mid =
            match map_existante(&st, uid, cible, &name, space.as_deref(), lore.as_deref()).await? {
                Some(m) => m,
                None => match maps_du_nom(&st, uid, &name).await?.as_slice() {
                    // #925 : en version gratuite, seule la première map est créée ; les autres projets ne sont
                    // pas reliés et la réponse le dit, au lieu d'une erreur au milieu de la liaison.
                    [] => match crate::studio::insert_map(&st, cible, &name, "", None).await {
                        Ok(m) => m,
                        Err(e @ AppError::Guard("gratuit_une_map", _)) => {
                            refuses.push(name);
                            refus.get_or_insert(e);
                            continue;
                        }
                        Err(e) => return Err(e),
                    },
                    [(m, _, _)] => *m,
                    _ => continue,
                },
            };
        sqlx::query("UPDATE maps SET creator_space = COALESCE(?, creator_space), lore_id = COALESCE(?, lore_id) WHERE id = ?")
            .bind(&space)
            .bind(&lore)
            .bind(mid)
            .execute(&st.db)
            .await?;
        // Un seul relais actif par map et par PC : on remplace l'ancien jeton du même appareil.
        sqlx::query("DELETE FROM relay_devices WHERE map_id = ? AND user_id = ? AND name = ?")
            .bind(mid)
            .bind(uid)
            .bind(&device)
            .execute(&st.db)
            .await?;
        let token = random_token();
        sqlx::query(
            "INSERT INTO relay_devices (map_id, user_id, name, token_hash) VALUES (?, ?, ?, ?)",
        )
        .bind(mid)
        .bind(uid)
        .bind(&device)
        .bind(sha256_hex(&token))
        .execute(&st.db)
        .await?;
        links.push(json!({ "project": name, "map_id": mid, "token": token }));
    }
    // Rien de relié à cause de la limite : le refus habituel (code et texte gardés, le relais l'affiche).
    if links.is_empty() {
        if let Some(e) = refus {
            return Err(e);
        }
    }
    sqlx::query("UPDATE studio_pairings SET used_at = datetime('now') WHERE code_hash = ?")
        .bind(sha256_hex(b.code.trim()))
        .execute(&st.db)
        .await?;
    if let Some(m) = links.first().and_then(|l| l["map_id"].as_i64()) {
        crate::access::notify(&st, m, json!({ "t": "refresh", "what": "me" }));
    }
    let message = (!refuses.is_empty()).then(|| {
        format!(
            "La version gratuite comprend une map : {} projet(s) non relié(s). Passez à Forge Pro pour les relier.",
            refuses.len()
        )
    });
    Ok(Json(
        json!({ "links": links, "refuses": refuses, "message": message }),
    ))
}

/// Pour l'écran d'accueil : le studio a-t-il des maps et des relais connectés ?
pub async fn studio_status(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    studio_role(&st, &u, sid).await?;
    let maps: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM maps WHERE studio_id = ? ORDER BY id")
            .bind(sid)
            .fetch_all(&st.db)
            .await?;
    Ok(Json(
        json!({ "maps": maps.iter().map(|(id, n)| json!({ "id": id, "name": n, "status": st.relays.status(*id, u.id) })).collect::<Vec<_>>() }),
    ))
}

/// « Continuer sans UEFN » : une première map vide.
pub async fn skip(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
    Json(b): Json<Value>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Member {
        return Err(AppError::Forbidden);
    }
    let name = b["name"]
        .as_str()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Ma première map")
        .chars()
        .take(80)
        .collect::<String>();
    let mid = crate::studio::insert_map(&st, sid, &name, "", None).await?;
    Ok(Json(json!({ "map_id": mid })))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn user(st: &AppState, email: &str) -> (i64, AuthUser) {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO users (email, name, password_hash, plan, plan_source) VALUES (?, ?, 'x', 'pro', 'manual') RETURNING id",
        )
        .bind(email)
        .bind(email)
        .fetch_one(&st.db)
        .await
        .unwrap();
        let u = AuthUser {
            id,
            email: email.into(),
            name: email.into(),
            sid: String::new(),
        };
        (crate::studio::ensure_personal(st, id).await.unwrap(), u)
    }

    async fn relier(st: &AppState, sid: i64, uid: i64, projets: Value) -> Value {
        let code = random_token()[..24].to_string();
        sqlx::query("INSERT INTO studio_pairings (code_hash, studio_id, user_id, expires_at) VALUES (?, ?, ?, datetime('now', '+1 day'))")
            .bind(sha256_hex(&code)).bind(sid).bind(uid).execute(&st.db).await.unwrap();
        let b: PairStudioIn =
            serde_json::from_value(json!({ "code": code, "device": "PC", "projects": projets }))
                .unwrap();
        pair_studio(State(st.clone()), Json(b)).await.unwrap().0
    }

    async fn studio_de(st: &AppState, nom: &str) -> i64 {
        sqlx::query_scalar("SELECT studio_id FROM maps WHERE name = ?")
            .bind(nom)
            .fetch_one(&st.db)
            .await
            .unwrap()
    }

    /// Les 10 projets du PC de test (#143) : relevé du 21/11 dans l'issue.
    fn projets() -> Value {
        let k = "/klmaps@fortnite.com/VaultRush";
        let b = "/beysir@fortnite.com/X";
        json!([
            { "name": "VaultRush", "creator_space": k, "lore_id": "lore-vault" },
            { "name": "TestPopHub", "creator_space": "/klmaps@fortnite.com/TestPopHub" },
            { "name": "AuraDuels", "creator_space": b, "lore_id": "lore-aura" },
            { "name": "Escape", "creator_space": b },
            { "name": "HeistOnRails", "creator_space": b },
            { "name": "InfintyBattleKPop", "creator_space": b },
            { "name": "CTFBasic", "creator_space": "" },
            { "name": "DarkConvoy_MVP" },
            { "name": "First_Island" },
            { "name": "PinBallMadness" }
        ])
    }

    #[tokio::test]
    async fn ranger_par_espace() {
        let st = crate::test_state().await;
        let (perso, u) = user(&st, "kl@a.fr").await;
        // 1. Tout arrive en solo ; seuls VaultRush et TestPopHub sont « à ranger · klmaps ».
        relier(&st, perso, u.id, projets()).await;
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM maps WHERE studio_id = ?")
            .bind(perso)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 10);
        let r = crate::ranger::liste(State(st.clone()), u.clone())
            .await
            .unwrap()
            .0;
        assert_eq!(r["mine"], "beysir@fortnite.com");
        assert_eq!(r["groups"].as_array().unwrap().len(), 1, "{r}");
        assert_eq!(r["groups"][0]["label"], "klmaps");
        let noms: Vec<&str> = r["groups"][0]["maps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert_eq!(noms, ["TestPopHub", "VaultRush"]);
        // 2. Créer le studio et y passer les maps, relier l'espace (ce que fait l'interface).
        let vault = r["groups"][0]["maps"][1]["id"].as_i64().unwrap();
        let hub = r["groups"][0]["maps"][0]["id"].as_i64().unwrap();
        let m: crate::studio::MoveIn =
            serde_json::from_value(json!({ "new_studio": "klmaps" })).unwrap();
        let sid = crate::studio::move_map(State(st.clone()), u.clone(), Path(vault), Json(m))
            .await
            .unwrap()
            .0["studio_id"]
            .as_i64()
            .unwrap();
        let m: crate::studio::MoveIn = serde_json::from_value(json!({ "studio_id": sid })).unwrap();
        crate::studio::move_map(State(st.clone()), u.clone(), Path(hub), Json(m))
            .await
            .unwrap();
        let e: crate::ranger::EspaceIn =
            serde_json::from_value(json!({ "space": "klmaps" })).unwrap();
        crate::ranger::changer_espace_studio(State(st.clone()), u.clone(), Path(sid), Json(e))
            .await
            .unwrap();
        let r = crate::ranger::liste(State(st.clone()), u.clone())
            .await
            .unwrap()
            .0;
        assert!(r["groups"].as_array().unwrap().is_empty(), "{r}");
        // 3. Seconde liaison depuis le perso : aucun doublon, VaultRush reste dans le studio.
        let l = relier(&st, perso, u.id, projets()).await;
        assert_eq!(l["links"].as_array().unwrap().len(), 10);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM maps")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 10, "aucune map en double");
        assert_eq!(studio_de(&st, "VaultRush").await, sid);
        assert_eq!(studio_de(&st, "Escape").await, perso);
        // Un nouveau projet klmaps va directement dans le studio relié.
        relier(
            &st,
            perso,
            u.id,
            json!([{ "name": "Nouveau", "creator_space": "/klmaps@fortnite.com/Nouveau" }]),
        )
        .await;
        assert_eq!(studio_de(&st, "Nouveau").await, sid);

        // 4. Un membre non admin du studio klmaps : ses projets klmaps restent chez lui, « à ranger ».
        let (perso2, u2) = user(&st, "membre@a.fr").await;
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'member')")
            .bind(sid)
            .bind(u2.id)
            .execute(&st.db)
            .await
            .unwrap();
        relier(&st, perso2, u2.id, json!([{ "name": "Autre", "creator_space": "/klmaps@fortnite.com/Autre" }, { "name": "Perso2", "creator_space": "/membre@fortnite.com/P" }, { "name": "Perso3", "creator_space": "/membre@fortnite.com/Q" }])).await;
        assert_eq!(studio_de(&st, "Autre").await, perso2);
        let r = crate::ranger::liste(State(st.clone()), u2.clone())
            .await
            .unwrap()
            .0;
        assert_eq!(r["groups"][0]["label"], "klmaps", "{r}");
        // 5. « Laisser en solo » : le bloc disparaît pour cet espace.
        let e: crate::ranger::EspaceIn =
            serde_json::from_value(json!({ "space": "klmaps@fortnite.com" })).unwrap();
        crate::ranger::laisser_solo(State(st.clone()), u2.clone(), Json(e))
            .await
            .unwrap();
        let r = crate::ranger::liste(State(st.clone()), u2.clone())
            .await
            .unwrap()
            .0;
        assert!(r["groups"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn gratuit_relie_une_map_et_le_dit() {
        // #925 : compte gratuit, 3 projets UEFN → 1 map créée et reliée, message clair pour les 2 autres.
        let st = crate::test_state().await;
        let (perso, u) = user(&st, "g@a.fr").await;
        sqlx::query("UPDATE users SET plan = 'starter', plan_source = 'trial', trial_until = NULL WHERE id = ?")
            .bind(u.id)
            .execute(&st.db)
            .await
            .unwrap();
        let l = relier(
            &st,
            perso,
            u.id,
            json!([{ "name": "A" }, { "name": "B" }, { "name": "C" }]),
        )
        .await;
        assert_eq!(l["links"].as_array().unwrap().len(), 1, "{l}");
        assert_eq!(l["links"][0]["project"], "A");
        assert_eq!(l["refuses"], json!(["B", "C"]));
        assert_eq!(
            l["message"],
            "La version gratuite comprend une map : 2 projet(s) non relié(s). Passez à Forge Pro pour les relier."
        );
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM maps")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        // Relier à nouveau : A est reprise, B et C toujours refusés, pas d'erreur.
        let l = relier(&st, perso, u.id, json!([{ "name": "A" }, { "name": "B" }])).await;
        assert_eq!(l["links"].as_array().unwrap().len(), 1, "{l}");
        assert_eq!(l["refuses"], json!(["B"]));
        // Que des projets refusés : le refus habituel, rien de relié.
        let code = random_token()[..24].to_string();
        sqlx::query("INSERT INTO studio_pairings (code_hash, studio_id, user_id, expires_at) VALUES (?, ?, ?, datetime('now', '+1 day'))")
            .bind(sha256_hex(&code)).bind(perso).bind(u.id).execute(&st.db).await.unwrap();
        let b: PairStudioIn = serde_json::from_value(
            json!({ "code": code, "device": "PC", "projects": [{ "name": "B" }] }),
        )
        .unwrap();
        let e = pair_studio(State(st.clone()), Json(b)).await.unwrap_err();
        assert!(format!("{e:?}").contains("gratuit_une_map"), "{e:?}");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM relay_devices")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 1, "un seul jeton (A, remplacé)");
    }
}

/// Maps du nom donné (sans tenir compte de la casse) dans les studios où la personne peut éditer : (id, nom, studio).
async fn maps_du_nom(
    st: &AppState,
    uid: i64,
    nom: &str,
) -> Result<Vec<(i64, String, String)>, AppError> {
    Ok(sqlx::query_as(
        "SELECT m.id, m.name, s.name FROM maps m JOIN studios s ON s.id = m.studio_id          JOIN memberships ms ON ms.studio_id = m.studio_id AND ms.user_id = ?          WHERE lower(m.name) = lower(?) AND ms.role IN ('owner', 'admin', 'member') ORDER BY m.id",
    )
    .bind(uid)
    .bind(nom.trim())
    .fetch_all(&st.db)
    .await?)
}

#[derive(Deserialize)]
pub struct DiscoverIn {
    project: String,
    device: Option<String>,
}

/// `POST /api/relay/discover` (#153) : le relais signale un nouveau projet UEFN du PC, avec le jeton d'un projet déjà
/// relié (qui identifie la personne). Une seule map du même nom dans un studio où elle peut éditer : POP la relie et
/// rend son jeton. Aucune ou plusieurs : rien n'est relié ni créé, Forge demande (`candidates`).
pub async fn discover(
    State(st): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(b): Json<DiscoverIn>,
) -> ApiResult<Value> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;
    let uid: i64 = sqlx::query_scalar(
        "SELECT user_id FROM relay_devices WHERE token_hash = ? AND pair_code_hash IS NULL",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::Unauthorized)?;
    let nom: String = b.project.trim().chars().take(80).collect();
    if nom.is_empty() {
        return Err(bad("Nom de projet manquant."));
    }
    let maps = maps_du_nom(&st, uid, &nom).await?;
    let [(mid, map, _)] = maps.as_slice() else {
        return Ok(Json(
            json!({ "candidates": maps.iter().map(|(id, m, s)| json!({ "map_id": id, "map": m, "studio": s })).collect::<Vec<_>>() }),
        ));
    };
    let device: String = b
        .device
        .unwrap_or_else(|| "POP Forge".into())
        .chars()
        .take(60)
        .collect();
    sqlx::query("DELETE FROM relay_devices WHERE map_id = ? AND user_id = ? AND name = ?")
        .bind(mid)
        .bind(uid)
        .bind(&device)
        .execute(&st.db)
        .await?;
    let jeton = random_token();
    sqlx::query(
        "INSERT INTO relay_devices (map_id, user_id, name, token_hash) VALUES (?, ?, ?, ?)",
    )
    .bind(mid)
    .bind(uid)
    .bind(&device)
    .bind(sha256_hex(&jeton))
    .execute(&st.db)
    .await?;
    crate::access::notify(&st, *mid, json!({ "t": "uefn", "what": "status" }));
    Ok(Json(json!({ "map_id": mid, "map": map, "token": jeton })))
}

#[cfg(test)]
mod tests_decouverte {
    //! #153 : un projet découvert sur le PC est relié à la map du même nom, dans n'importe quel studio où la
    //! personne peut éditer ; aucune ou plusieurs : rien en silence.
    use super::*;

    async fn id(st: &AppState, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
            .fetch_one(&st.db)
            .await
            .unwrap()
    }

    async fn appel(st: &AppState, jeton: &str, projet: &str) -> Result<Value, AppError> {
        let mut h = axum::http::HeaderMap::new();
        h.insert("authorization", format!("Bearer {jeton}").parse().unwrap());
        discover(
            State(st.clone()),
            h,
            Json(DiscoverIn {
                project: projet.into(),
                device: Some("PC".into()),
            }),
        )
        .await
        .map(|Json(v)| v)
    }

    #[tokio::test]
    async fn quatre_cas() {
        let st = crate::test_state().await;
        let u = id(&st, "INSERT INTO users (email, name, password_hash) VALUES ('a@a.fr', 'A', 'x') RETURNING id").await;
        let perso = id(
            &st,
            "INSERT INTO studios (name, personal) VALUES ('Perso', 1) RETURNING id",
        )
        .await;
        let equipe = id(
            &st,
            "INSERT INTO studios (name) VALUES ('POP Studio') RETURNING id",
        )
        .await;
        let lecture = id(
            &st,
            "INSERT INTO studios (name) VALUES ('Lecture') RETURNING id",
        )
        .await;
        for (s, r) in [(perso, "owner"), (equipe, "member"), (lecture, "viewer")] {
            sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)")
                .bind(s)
                .bind(u)
                .bind(r)
                .execute(&st.db)
                .await
                .unwrap();
        }
        let map = |s: i64, n: &str| {
            format!("INSERT INTO maps (studio_id, name) VALUES ({s}, '{n}') RETURNING id")
        };
        let solo = id(&st, &map(perso, "Solo")).await;
        let grass = id(&st, &map(equipe, "GrassCutter")).await;
        id(&st, &map(perso, "Double")).await;
        id(&st, &map(equipe, "Double")).await;
        id(&st, &map(lecture, "Interdite")).await;
        // Jeton d'un projet déjà relié (Solo) : il identifie la personne.
        sqlx::query(
            "INSERT INTO relay_devices (map_id, user_id, name, token_hash) VALUES (?, ?, 'PC', ?)",
        )
        .bind(solo)
        .bind(u)
        .bind(sha256_hex("jeton-solo"))
        .execute(&st.db)
        .await
        .unwrap();

        // Une seule map du même nom, dans un autre studio : reliée, avec un jeton qui marche pour le relais.
        let r = appel(&st, "jeton-solo", "grasscutter").await.unwrap();
        assert_eq!(r["map_id"], grass);
        let t = r["token"].as_str().unwrap();
        let m: i64 = sqlx::query_scalar("SELECT map_id FROM relay_devices WHERE token_hash = ?")
            .bind(sha256_hex(t))
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(m, grass);
        // Aucune : rien n'est créé.
        let avant = id(&st, "SELECT COUNT(*) FROM maps").await;
        let r = appel(&st, "jeton-solo", "TestDetect").await.unwrap();
        assert!(r["token"].is_null() && r["candidates"].as_array().unwrap().is_empty());
        assert_eq!(id(&st, "SELECT COUNT(*) FROM maps").await, avant);
        // Plusieurs : POP demande laquelle.
        let r = appel(&st, "jeton-solo", "Double").await.unwrap();
        assert!(r["token"].is_null());
        assert_eq!(r["candidates"].as_array().unwrap().len(), 2);
        // Studio où la personne ne peut pas éditer : jamais relié.
        let r = appel(&st, "jeton-solo", "Interdite").await.unwrap();
        assert!(r["token"].is_null() && r["candidates"].as_array().unwrap().is_empty());
        // Jeton inconnu : refusé.
        assert!(matches!(
            appel(&st, "faux", "GrassCutter").await,
            Err(AppError::Unauthorized)
        ));
    }
}
