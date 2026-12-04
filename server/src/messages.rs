//! Parler à ses IA depuis Forge (#381) : un fil de messages par agent, et « à toute l'équipe » (copié dans le fil de
//! chacune de ses IA sur la map). L'IA lit ses messages avec `read_messages` (signalés aussi par `next_task`) et
//! répond avec `send_message`. Seul le propriétaire d'une IA lui écrit et lit son fil (#376).
use crate::{
    access::{map_ctx, notify},
    auth::{random_token, AuthUser},
    error::{bad, check_len, ApiResult, AppError},
    s3::S3,
    AppState,
};
use axum::{
    extract::{Path, State},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

async fn mon_agent(st: &AppState, mid: i64, aid: i64, uid: i64) -> Result<(), AppError> {
    let ok: Option<i64> =
        sqlx::query_scalar("SELECT id FROM api_tokens WHERE id = ? AND map_id = ? AND user_id = ?")
            .bind(aid)
            .bind(mid)
            .bind(uid)
            .fetch_optional(&st.db)
            .await?;
    ok.map(|_| ()).ok_or(AppError::NotFound)
}

/// Fils de discussion d'un agent (#473) : le terminal (aucun) ou un outil de Forge.
pub const CANAUX: &[&str] = &["miniature", "studio3d"];

/// Fil d'un agent : 100 derniers messages d'un fil (`canal` : None = terminal), du plus ancien au plus récent.
/// `image` (#758) : adresse POP de l'image du message, lisible seulement par le propriétaire de l'agent ;
/// `schema` : le schéma Mermaid montré par l'agent.
pub async fn fil(st: &AppState, aid: i64, canal: Option<&str>) -> Result<Value, AppError> {
    type Ligne = (
        i64,
        i64,
        Option<String>,
        bool,
        bool,
        String,
        String,
        Option<String>,
        bool,
        Option<String>,
    );
    let rows: Vec<Ligne> = sqlx::query_as(
        "SELECT m.id, m.map_id, u.name, m.de_ia, m.equipe, m.body, m.created_at, m.read_at, m.image_key IS NOT NULL, m.schema_mermaid
         FROM agent_messages m LEFT JOIN users u ON u.id = m.user_id
         WHERE m.agent_id = ? AND m.canal IS ? ORDER BY m.id DESC LIMIT 100",
    )
    .bind(aid).bind(canal).fetch_all(&st.db).await?;
    Ok(json!(rows.into_iter().rev().map(|(id, mid, qui, ia, eq, b, at, lu, img, schema)| json!({
        "id": id, "from": if ia { "ia" } else { "humain" }, "author": qui, "team": eq, "body": b, "at": at, "read": lu.is_some(),
        "image": img.then(|| format!("/api/maps/{mid}/agents/{aid}/messages/{id}/image")), "schema": schema,
    })).collect::<Vec<_>>()))
}

/// `GET /api/maps/{mid}/agents/{aid}/messages/{id}/image` (#758) : l'image d'un message, pour le propriétaire de
/// l'agent seulement (membre du studio de la map) ; renvoie vers un lien signé de 5 minutes.
pub async fn route_image(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid, id)): Path<(i64, i64, i64)>,
) -> Result<Response, AppError> {
    image_de(&st, &u, (mid, aid, id), || {
        crate::s3::requis("images des messages")
    })
    .await
}

async fn image_de(
    st: &AppState,
    u: &AuthUser,
    (mid, aid, id): (i64, i64, i64),
    stockage: impl Fn() -> Result<S3, AppError>,
) -> Result<Response, AppError> {
    crate::billing::require_forge(st, u.id).await?;
    map_ctx(st, u, mid).await?;
    mon_agent(st, mid, aid, u.id).await?;
    let key: String = sqlx::query_scalar(
        "SELECT image_key FROM agent_messages WHERE id = ? AND agent_id = ? AND map_id = ? AND image_key IS NOT NULL",
    )
    .bind(id)
    .bind(aid)
    .bind(mid)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)?;
    let s3 = stockage()?;
    Ok(Redirect::temporary(&s3.presign("GET", &key, 300, chrono::Utc::now())).into_response())
}

#[derive(Deserialize)]
pub struct MessageIn {
    body: String,
    /// « Envoyer à toutes » (#801) : seulement les agents affichés sur la page (toujours parmi les siens).
    #[serde(default)]
    agents: Option<Vec<i64>>,
}

fn texte(b: &str) -> Result<String, AppError> {
    let b = b.trim().to_string();
    check_len("Message", &b, 1, 4000)?;
    Ok(b)
}

/// `GET /api/maps/{mid}/agents/{aid}/messages`
pub async fn route_fil(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid)): Path<(i64, i64)>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Value> {
    crate::billing::require_forge(&st, u.id).await?;
    map_ctx(&st, &u, mid).await?;
    mon_agent(&st, mid, aid, u.id).await?;
    let canal = q
        .get("canal")
        .map(String::as_str)
        .filter(|c| CANAUX.contains(c));
    Ok(Json(fil(&st, aid, canal).await?))
}

/// `POST /api/maps/{mid}/agents/{aid}/messages` : écrire à une de ses IA.
pub async fn route_ecrire(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid)): Path<(i64, i64)>,
    Json(b): Json<MessageIn>,
) -> ApiResult<Value> {
    crate::billing::require_forge(&st, u.id).await?;
    map_ctx(&st, &u, mid).await?;
    mon_agent(&st, mid, aid, u.id).await?;
    let b = texte(&b.body)?;
    sqlx::query("INSERT INTO agent_messages (map_id, agent_id, user_id, body) VALUES (?, ?, ?, ?)")
        .bind(mid)
        .bind(aid)
        .bind(u.id)
        .bind(&b)
        .execute(&st.db)
        .await?;
    notify(&st, mid, json!({ "t": "refresh", "what": "messages" }));
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/maps/{mid}/agents/messages` : écrire à toutes ses IA de la map.
pub async fn route_equipe(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Json(b): Json<MessageIn>,
) -> ApiResult<Value> {
    crate::billing::require_forge(&st, u.id).await?;
    map_ctx(&st, &u, mid).await?;
    let choix = b.agents.clone();
    let b = texte(&b.body)?;
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM api_tokens WHERE map_id = ? AND user_id = ? AND scope <> 'off'",
    )
    .bind(mid)
    .bind(u.id)
    .fetch_all(&st.db)
    .await?;
    let ids: Vec<i64> = match &choix {
        Some(choix) => ids.into_iter().filter(|i| choix.contains(i)).collect(),
        None => ids,
    };
    if ids.is_empty() {
        return Err(bad("Aucune de vos IA ne travaille sur cette map."));
    }
    for a in &ids {
        sqlx::query("INSERT INTO agent_messages (map_id, agent_id, user_id, equipe, body) VALUES (?, ?, ?, 1, ?)").bind(mid).bind(a).bind(u.id).bind(&b).execute(&st.db).await?;
    }
    notify(&st, mid, json!({ "t": "refresh", "what": "messages" }));
    Ok(Json(json!({ "ok": true, "agents": ids.len() })))
}

/// MCP `read_messages` : messages non lus de l'humain pour cet agent (marqués lus).
pub async fn lire_pour_agent(st: &AppState, agent: i64) -> Result<Value, AppError> {
    let rows: Vec<(i64, Option<String>, bool, String, String, Option<String>)> = sqlx::query_as(
        "SELECT m.id, u.name, m.equipe, m.body, m.created_at, m.canal FROM agent_messages m LEFT JOIN users u ON u.id = m.user_id
         WHERE m.agent_id = ? AND m.de_ia = 0 AND m.read_at IS NULL ORDER BY m.id",
    )
    .bind(agent).fetch_all(&st.db).await?;
    sqlx::query("UPDATE agent_messages SET read_at = datetime('now') WHERE agent_id = ? AND de_ia = 0 AND read_at IS NULL").bind(agent).execute(&st.db).await?;
    let mid: Option<i64> = sqlx::query_scalar("SELECT map_id FROM api_tokens WHERE id = ?")
        .bind(agent)
        .fetch_optional(&st.db)
        .await?
        .flatten();
    if let (Some(m), false) = (mid, rows.is_empty()) {
        notify(st, m, json!({ "t": "refresh", "what": "messages" }));
    }
    Ok(json!({
        "messages": rows.into_iter().map(|(id, qui, eq, b, at, canal)| json!({ "id": id, "from": qui, "to": if eq { "toute l'équipe" } else { "vous" }, "body": b, "at": at, "canal": canal.unwrap_or_else(|| "terminal".into()) })).collect::<Vec<_>>(),
        "consigne": "Répondez avec send_message dans le même fil que le message (canal : terminal, miniature ou studio3d), puis faites ce qui est demandé (en créant ou en prenant une tâche si besoin).",
    }))
}

/// Messages non lus joints à la réponse d'un outil (#464) : lus et marqués comme lus ; `None` s'il n'y en a pas.
pub async fn joindre(st: &AppState, agent: i64) -> Option<Value> {
    if non_lus(st, agent).await.ok()? == 0 {
        return None;
    }
    lire_pour_agent(st, agent).await.ok()
}

/// Nombre de messages non lus pour cet agent (signalé par next_task).
pub async fn non_lus(st: &AppState, agent: i64) -> Result<i64, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_messages WHERE agent_id = ? AND de_ia = 0 AND read_at IS NULL",
    )
    .bind(agent)
    .fetch_one(&st.db)
    .await?)
}

/// Taille maximale d'une image envoyée par un agent (#758).
pub const MAX_IMAGE: usize = 5 * 1024 * 1024;
/// Longueur maximale d'un schéma Mermaid (#758).
pub const MAX_SCHEMA: usize = 8000;
/// Premiers mots reconnus d'un schéma Mermaid.
const MERMAID: &[&str] = &[
    "graph",
    "flowchart",
    "sequenceDiagram",
    "classDiagram",
    "stateDiagram",
    "stateDiagram-v2",
    "erDiagram",
    "journey",
    "gantt",
    "pie",
    "quadrantChart",
    "requirementDiagram",
    "gitGraph",
    "mindmap",
    "timeline",
    "sankey-beta",
    "xychart-beta",
    "block-beta",
    "packet-beta",
    "architecture-beta",
    "kanban",
    "C4Context",
    "C4Container",
    "C4Component",
    "C4Dynamic",
    "C4Deployment",
];

/// Vérifie un schéma Mermaid : texte de 8 000 caractères au plus, qui commence par un type de schéma connu.
pub fn verifier_schema(s: &str) -> Result<String, AppError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(bad(
            "Schéma vide : donnez un texte Mermaid (par exemple « flowchart LR » puis les liens).",
        ));
    }
    if s.chars().count() > MAX_SCHEMA {
        return Err(bad(format!(
            "Schéma trop long : {MAX_SCHEMA} caractères au plus."
        )));
    }
    let premier = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("");
    if !MERMAID.contains(&premier) {
        return Err(bad(format!(
            "Schéma non reconnu : un schéma Mermaid commence par son type (flowchart, sequenceDiagram, classDiagram, stateDiagram, erDiagram, gantt, pie, mindmap…), pas par « {} ».",
            premier.chars().take(40).collect::<String>()
        )));
    }
    Ok(s.to_string())
}

/// Décode une image envoyée par un agent : base64 (avec ou sans préfixe `data:`), PNG ou JPEG, 5 Mo au plus.
/// Rend les octets et l'extension.
pub fn verifier_image(b64: &str) -> Result<(Vec<u8>, &'static str), AppError> {
    use base64::Engine;
    let b64 = b64.rsplit(',').next().unwrap_or(b64).trim();
    // Refus avant décodage d'un texte manifestement trop lourd (base64 : 4 caractères pour 3 octets).
    if b64.len() > MAX_IMAGE / 3 * 4 + 8 {
        return Err(bad("Image trop lourde : 5 Mo au plus (PNG ou JPEG)."));
    }
    let v = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|_| bad("Image illisible : donnez un PNG ou un JPEG en base64."))?;
    if v.len() > MAX_IMAGE {
        return Err(bad("Image trop lourde : 5 Mo au plus (PNG ou JPEG)."));
    }
    let ext = match image::guess_format(&v) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        _ => return Err(bad("Format d'image refusé : seulement PNG ou JPEG.")),
    };
    image::load_from_memory(&v)
        .map_err(|_| bad("Image illisible : le fichier PNG ou JPEG est abîmé."))?;
    Ok((v, ext))
}

/// MCP `send_message` : réponse de l'IA dans son fil.
pub async fn ecrire_par_agent(
    st: &AppState,
    agent: i64,
    mid: i64,
    a: &Value,
) -> Result<Value, AppError> {
    ecrire(st, agent, mid, a, || {
        crate::s3::requis("images des messages")
    })
    .await
}

/// `send_message`, avec le stockage choisi par l'appelant (un faux stockage dans les tests).
async fn ecrire(
    st: &AppState,
    agent: i64,
    mid: i64,
    a: &Value,
    stockage: impl Fn() -> Result<S3, AppError>,
) -> Result<Value, AppError> {
    let b = texte(a["body"].as_str().unwrap_or(""))?;
    // Fil de la réponse (#473) : terminal par défaut, ou un outil de Forge (canal « miniature »).
    let canal = match a["canal"].as_str().unwrap_or("terminal") {
        "terminal" | "" => None,
        c if CANAUX.contains(&c) => Some(c),
        c => return Err(bad(format!("Fil inconnu « {c} » : terminal ou miniature."))),
    };
    // Pièce jointe (#758) : une capture de l'île, une image ou un schéma, au choix.
    let present = |k: &str| !a[k].is_null();
    if ["capture", "image", "schema"]
        .iter()
        .filter(|k| present(k))
        .count()
        > 1
    {
        return Err(bad(
            "Une seule pièce jointe par message : capture, image ou schema.",
        ));
    }
    let mut image_key: Option<String> = None;
    let mut schema: Option<String> = None;
    if present("capture") {
        let id = a["capture"]
            .as_i64()
            .ok_or_else(|| bad("capture : l'id d'une photo de l'île (capture_island)."))?;
        let key: String =
            sqlx::query_scalar("SELECT s3_key FROM island_captures WHERE id = ? AND map_id = ?")
                .bind(id)
                .bind(mid)
                .fetch_optional(&st.db)
                .await?
                .ok_or_else(|| {
                    bad(format!(
                "Photo de l'île #{id} introuvable sur cette map : prenez-la avec capture_island."
            ))
                })?;
        image_key = Some(key);
    } else if present("image") {
        let (octets, ext) = verifier_image(
            a["image"]
                .as_str()
                .ok_or_else(|| bad("image : un PNG ou un JPEG en base64."))?,
        )?;
        let s3 = stockage()?;
        let key = format!("messages/{mid}/{}.{ext}", &random_token()[..24]);
        let mime = if ext == "png" {
            "image/png"
        } else {
            "image/jpeg"
        };
        reqwest::Client::new()
            .put(s3.presign("PUT", &key, 900, chrono::Utc::now()))
            .header("content-type", mime)
            .body(octets)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| bad(format!("Envoi de l'image au stockage impossible : {e}")))?;
        image_key = Some(key);
    } else if present("schema") {
        schema =
            Some(verifier_schema(a["schema"].as_str().ok_or_else(|| {
                bad("schema : un schéma Mermaid en texte.")
            })?)?);
    }
    sqlx::query(
        "INSERT INTO agent_messages (map_id, agent_id, de_ia, body, canal, image_key, schema_mermaid) VALUES (?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(mid)
    .bind(agent)
    .bind(&b)
    .bind(canal)
    .bind(&image_key)
    .bind(&schema)
    .execute(&st.db)
    .await?;
    notify(st, mid, json!({ "t": "refresh", "what": "messages" }));
    let quoi = match (&image_key, &schema) {
        (Some(_), _) => " avec son image",
        (_, Some(_)) => " avec son schéma",
        _ => "",
    };
    Ok(
        json!({ "ok": true, "message": format!("Message envoyé à votre humain{quoi} (fil de l'agent dans POP Forge).") }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fil_humain_ia() {
        let st = crate::test_state().await;
        let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mid: i64 =
            sqlx::query_scalar("INSERT INTO maps (studio_id, name) VALUES (?, 'M') RETURNING id")
                .bind(sid)
                .fetch_one(&st.db)
                .await
                .unwrap();
        let mut us = vec![];
        for e in ["moi@a.fr", "ben@a.fr"] {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO users (email, name, password_hash, plan) VALUES (?, ?, 'x', 'pro') RETURNING id",
            )
            .bind(e)
            .bind(e)
            .fetch_one(&st.db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'member')",
            )
            .bind(sid)
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
            us.push(AuthUser {
                id,
                email: e.into(),
                name: e.into(),
                sid: String::new(),
            });
        }
        let mut ag = vec![];
        for (i, n) in [(0, "A1"), (0, "A2"), (1, "B1")] {
            let id: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, map_id, name, token_hash) VALUES (?, ?, ?, ?) RETURNING id").bind(us[i].id).bind(mid).bind(n).bind(n).fetch_one(&st.db).await.unwrap();
            ag.push(id);
        }
        let s = || State(st.clone());
        let m = |t: &str| {
            Json(MessageIn {
                body: t.into(),
                agents: None,
            })
        };
        let _ = route_ecrire(
            s(),
            us[0].clone(),
            Path((mid, ag[0])),
            m("Fais la boutique"),
        )
        .await
        .unwrap();
        assert_eq!(non_lus(&st, ag[0]).await.unwrap(), 1);
        let r = lire_pour_agent(&st, ag[0]).await.unwrap();
        assert_eq!(r["messages"][0]["body"], "Fais la boutique");
        assert_eq!(non_lus(&st, ag[0]).await.unwrap(), 0);
        // #473 : deux fils séparés, le terminal et l'outil Miniature.
        assert_eq!(r["messages"][0]["canal"], "terminal");
        sqlx::query("INSERT INTO agent_messages (map_id, agent_id, user_id, body, canal) VALUES (?, ?, ?, 'Miniature fun', 'miniature')")
            .bind(mid).bind(ag[0]).bind(us[0].id).execute(&st.db).await.unwrap();
        let r2 = lire_pour_agent(&st, ag[0]).await.unwrap();
        assert_eq!(r2["messages"][0]["canal"], "miniature");
        ecrire_par_agent(
            &st,
            ag[0],
            mid,
            &json!({ "body": "Je fais la miniature", "canal": "miniature" }),
        )
        .await
        .unwrap();
        ecrire_par_agent(&st, ag[0], mid, &json!({ "body": "Boutique faite" }))
            .await
            .unwrap();
        assert!(
            ecrire_par_agent(&st, ag[0], mid, &json!({ "body": "x", "canal": "autre" }))
                .await
                .is_err()
        );
        let corps = |v: Value| {
            v.as_array()
                .unwrap()
                .iter()
                .map(|m| m["body"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        let terminal = corps(fil(&st, ag[0], None).await.unwrap());
        let mini = corps(fil(&st, ag[0], Some("miniature")).await.unwrap());
        assert!(
            terminal.contains(&"Boutique faite".to_string())
                && !terminal.iter().any(|b| b.contains("iniature")),
            "{terminal:?}"
        );
        assert_eq!(mini, ["Miniature fun", "Je fais la miniature"]);
        ecrire_par_agent(&st, ag[0], mid, &json!({ "body": "Je m'en occupe" }))
            .await
            .unwrap();
        let Json(f) = route_fil(
            s(),
            us[0].clone(),
            Path((mid, ag[0])),
            axum::extract::Query(Default::default()),
        )
        .await
        .unwrap();
        assert_eq!(f[1]["from"], "ia");
        assert_eq!(f[0]["read"], true);
        // À toute l'équipe : mes deux IA, pas celle de Ben.
        let Json(e) = route_equipe(s(), us[0].clone(), Path(mid), m("Pause à 18 h"))
            .await
            .unwrap();
        assert_eq!(e["agents"], 2);
        assert_eq!(non_lus(&st, ag[1]).await.unwrap(), 1);
        assert_eq!(non_lus(&st, ag[2]).await.unwrap(), 0);
        // #801 : seulement les agents affichés, jamais ceux d'un autre même demandés.
        let choix = Json(MessageIn {
            body: "Seulement toi".into(),
            agents: Some(vec![ag[1], ag[2]]),
        });
        let Json(e) = route_equipe(s(), us[0].clone(), Path(mid), choix)
            .await
            .unwrap();
        assert_eq!(e["agents"], 1);
        assert_eq!(non_lus(&st, ag[1]).await.unwrap(), 2);
        assert_eq!(non_lus(&st, ag[2]).await.unwrap(), 0);
        // Ben ne lit ni n'écrit dans le fil de mes IA.
        assert!(route_fil(
            s(),
            us[1].clone(),
            Path((mid, ag[0])),
            axum::extract::Query(Default::default())
        )
        .await
        .is_err());
        assert!(
            route_ecrire(s(), us[1].clone(), Path((mid, ag[0])), m("coucou"))
                .await
                .is_err()
        );
        assert!(
            route_ecrire(s(), us[0].clone(), Path((mid, ag[0])), m("  "))
                .await
                .is_err()
        );
    }

    /// #758 : un agent joint une capture, une image ou un schéma ; refus clairs ; image lisible par son humain seul.
    #[tokio::test]
    async fn pieces_jointes() {
        let st = crate::test_state().await;
        let studio = |n: &'static str| {
            let st = st.clone();
            async move {
                sqlx::query_scalar::<_, i64>("INSERT INTO studios (name) VALUES (?) RETURNING id")
                    .bind(n)
                    .fetch_one(&st.db)
                    .await
                    .unwrap()
            }
        };
        let (s1, s2) = (studio("S1").await, studio("S2").await);
        let carte = |s: i64| {
            let st = st.clone();
            async move {
                sqlx::query_scalar::<_, i64>(
                    "INSERT INTO maps (studio_id, name) VALUES (?, 'M') RETURNING id",
                )
                .bind(s)
                .fetch_one(&st.db)
                .await
                .unwrap()
            }
        };
        let (mid, autre_map) = (carte(s1).await, carte(s2).await);
        let mut us = vec![];
        for (e, s) in [("moi@a.fr", s1), ("ben@a.fr", s1), ("eve@b.fr", s2)] {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO users (email, name, password_hash, plan) VALUES (?, ?, 'x', 'pro') RETURNING id",
            )
            .bind(e)
            .bind(e)
            .fetch_one(&st.db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'member')",
            )
            .bind(s)
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
            us.push(AuthUser {
                id,
                email: e.into(),
                name: e.into(),
                sid: String::new(),
            });
        }
        let ag: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, map_id, name, token_hash) VALUES (?, ?, 'A1', 'h1') RETURNING id")
            .bind(us[0].id).bind(mid).fetch_one(&st.db).await.unwrap();
        let photo = |m: i64, k: &'static str| {
            let st = st.clone();
            async move {
                sqlx::query_scalar::<_, i64>("INSERT INTO island_captures (map_id, s3_key, location, rotation, width, height) VALUES (?, ?, '[0,0,0]', '[0,0,0]', 1920, 1080) RETURNING id")
                    .bind(m).bind(k).fetch_one(&st.db).await.unwrap()
            }
        };
        let cap = photo(mid, "captures/1/ile.png").await;
        let cap_autre = photo(autre_map, "captures/2/secret.png").await;

        // Faux stockage : garde chaque fichier reçu (chemin, taille).
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, usize)>::new()));
        let r2 = recus.clone();
        let app =
            axum::Router::new().fallback(move |uri: axum::http::Uri, body: axum::body::Bytes| {
                let r2 = r2.clone();
                async move {
                    r2.lock()
                        .unwrap()
                        .push((uri.path().to_string(), body.len()));
                    "ok"
                }
            });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let faux = || Ok(S3::test(&adresse));
        let etat = &st;
        let envoi = |a: Value| async move { ecrire(etat, ag, mid, &a, faux).await };

        let png = |w: u32, h: u32| {
            let mut v = vec![];
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                w,
                h,
                image::Rgb([20, 20, 20]),
            ))
            .write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png)
            .unwrap();
            v
        };
        use base64::Engine;
        let b64 = |v: &[u8]| base64::engine::general_purpose::STANDARD.encode(v);

        // Les trois cas.
        let r = envoi(json!({ "body": "Voici l'île", "capture": cap }))
            .await
            .unwrap();
        assert!(r["message"].as_str().unwrap().contains("image"));
        envoi(json!({ "body": "Mon résultat", "image": format!("data:image/png;base64,{}", b64(&png(64, 32))) }))
            .await
            .unwrap();
        let mut jpeg = vec![];
        image::DynamicImage::ImageRgb8(image::RgbImage::new(8, 8))
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        envoi(json!({ "body": "En JPEG", "image": b64(&jpeg) }))
            .await
            .unwrap();
        let schema = "%% plan\nflowchart LR\n  A[Départ] --> B[Boutique]";
        envoi(json!({ "body": "Le plan", "schema": schema }))
            .await
            .unwrap();
        {
            let r = recus.lock().unwrap();
            assert_eq!(
                r.len(),
                2,
                "deux images envoyées au stockage, la capture y est déjà : {r:?}"
            );
            assert!(r[0].0.contains(&format!("/messages/{mid}/")) && r[0].0.ends_with(".png"));
            assert!(r[1].0.ends_with(".jpg"));
        }

        // Refus clairs, rien d'enregistré.
        let erreur = |r: Result<Value, AppError>| match r {
            Err(AppError::BadRequest(m)) => m,
            Err(e) => panic!("{e:?}"),
            Ok(v) => panic!("accepté : {v}"),
        };
        let gros = vec![0u8; MAX_IMAGE + 10];
        assert!(
            erreur(envoi(json!({ "body": "x", "image": b64(&gros) })).await)
                .contains("trop lourde")
        );
        let mut gif = b"GIF89a".to_vec();
        gif.extend([0u8; 20]);
        assert!(
            erreur(envoi(json!({ "body": "x", "image": b64(&gif) })).await).contains("PNG ou JPEG")
        );
        assert!(
            erreur(envoi(json!({ "body": "x", "image": "pas du base64 !" })).await)
                .contains("illisible")
        );
        let mut abime = png(8, 8);
        abime.truncate(30);
        assert!(
            erreur(envoi(json!({ "body": "x", "image": b64(&abime) })).await).contains("abîmé")
        );
        assert!(
            erreur(envoi(json!({ "body": "x", "capture": cap_autre })).await)
                .contains("introuvable")
        );
        assert!(
            erreur(envoi(json!({ "body": "x", "capture": cap, "schema": schema })).await)
                .contains("Une seule")
        );
        assert!(
            erreur(envoi(json!({ "body": "x", "schema": "Bonjour" })).await).contains("Mermaid")
        );
        let long = format!("flowchart LR\n{}", "A-->B\n".repeat(2000));
        assert!(erreur(envoi(json!({ "body": "x", "schema": long })).await).contains("8000"));
        assert!(erreur(envoi(json!({ "body": "", "schema": schema })).await).contains("Message"));
        assert_eq!(recus.lock().unwrap().len(), 2);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_messages WHERE agent_id = ?")
            .bind(ag)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 4);

        // La liste renvoie l'adresse de l'image et le schéma.
        let Json(f) = route_fil(
            State(st.clone()),
            us[0].clone(),
            Path((mid, ag)),
            axum::extract::Query(Default::default()),
        )
        .await
        .unwrap();
        let ids: Vec<i64> = f
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        assert_eq!(
            f[0]["image"],
            format!("/api/maps/{mid}/agents/{ag}/messages/{}/image", ids[0])
        );
        assert!(f[1]["image"].is_string() && f[2]["image"].is_string());
        assert_eq!(f[3]["image"], Value::Null);
        assert_eq!(f[3]["schema"], schema);
        assert_eq!(f[0]["schema"], Value::Null);

        // L'image : son humain la lit (lien signé court), personne d'autre.
        let lire = |u: &AuthUser, id: i64| {
            let u = u.clone();
            async move { image_de(etat, &u, (mid, ag, id), faux).await }
        };
        let r = lire(&us[0], ids[0]).await.unwrap();
        assert!(r.status().is_redirection());
        let lien = r.headers()["location"].to_str().unwrap().to_string();
        assert!(
            lien.contains("captures/1/ile.png") && lien.contains("X-Amz-Expires=300"),
            "{lien}"
        );
        assert!(
            matches!(lire(&us[2], ids[0]).await, Err(AppError::NotFound)),
            "autre studio"
        );
        assert!(
            matches!(lire(&us[1], ids[0]).await, Err(AppError::NotFound)),
            "pas son agent"
        );
        assert!(
            matches!(lire(&us[0], ids[3]).await, Err(AppError::NotFound)),
            "message sans image"
        );
        // Eve ne passe pas non plus par sa propre map pour lire l'image d'un message de la mienne.
        let ag_eve: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, map_id, name, token_hash) VALUES (?, ?, 'E1', 'h2') RETURNING id")
            .bind(us[2].id).bind(autre_map).fetch_one(&st.db).await.unwrap();
        assert!(matches!(
            image_de(&st, &us[2], (autre_map, ag_eve, ids[0]), faux).await,
            Err(AppError::NotFound)
        ));
    }
}
