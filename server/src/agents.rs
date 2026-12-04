//! Registre des agents IA (#93) : chaque jeton MCP de POP est un agent (Claude Code, Codex, Cursor…). Un agent
//! réserve une tâche POP à la fois (`claim_task`) et une tâche n'a qu'un agent ; un agent ne modifie pas un fichier
//! Verse qu'un autre agent a écrit pour sa tâche en cours. Ses actions UEFN portent son identifiant dans le journal.
use crate::{
    access::map_ctx,
    auth::AuthUser,
    error::{bad, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

/// Agents de la map : type, humain responsable, droits, dernier appel, tâche réservée, dernière action UEFN.
pub async fn list(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    liberer_silencieux(&st).await?;
    retirer_cles_jamais_connectees(&st, mid).await?;
    let rows: Vec<(i64, String, String, String, String, Option<String>, i64, Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>, Option<i64>, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT a.id, a.name, a.kind, u.name, a.scope, a.last_used, a.calls, t.number, t.title, t.status, a.task_since,
                NULL, a.task_id, a.role,
                (SELECT c.tool FROM agent_calls c WHERE c.agent_id = a.id ORDER BY c.id DESC LIMIT 1), a.forge
         FROM api_tokens a JOIN users u ON u.id = a.user_id LEFT JOIN tasks t ON t.id = a.task_id
         WHERE a.map_id = ? AND a.user_id = ? ORDER BY a.last_used IS NULL, a.last_used DESC, a.id DESC",
    )
    .bind(mid)
    .bind(u.id)
    .fetch_all(&st.db)
    .await?;
    let orch = crate::orchestre::de_la_map(&st, mid).await?;
    // Agents qui ont signalé leur fin (#649) : end_session, tâche faite ou libérée, sans appel depuis.
    let finis: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM api_tokens WHERE map_id = ? AND fini_at IS NOT NULL")
            .bind(mid)
            .fetch_all(&st.db)
            .await?;
    let mut out = vec![];
    for r in rows {
        // Étape de la tâche (#298) : écrit, compilé, testé, relu.
        let step = match r.12 {
            Some(tid) => etape(&st, r.0, tid).await?,
            None => None,
        };
        // Dernière action UEFN et son heure (#701) : la fiche dit depuis quand, au lieu de la montrer comme récente.
        let action: Option<(String, String)> = sqlx::query_as(
            "SELECT summary, at FROM uefn_actions WHERE agent_id = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(r.0)
        .fetch_optional(&st.db)
        .await?;
        // Tâches attribuées et pas encore prises (#95) : l'agent les reçoit avec next_task.
        let attribuees: Vec<(i64, String)> = sqlx::query_as(
            "SELECT number, title FROM tasks WHERE map_id = ? AND agent_id = ? AND status <> 'done' AND id IS NOT ? ORDER BY number LIMIT 10",
        )
        .bind(mid)
        .bind(r.0)
        .bind(r.12)
        .fetch_all(&st.db)
        .await?;
        out.push(json!({
            "id": r.0, "name": r.1, "kind": r.2, "owner": r.3, "scope": r.4, "last_used": r.5, "calls": r.6,
            "task": r.7.map(|n| json!({ "number": n, "title": r.8, "status": r.9, "since": r.10, "step": step })),
            "last_action": action.as_ref().map(|a| &a.0), "last_action_at": action.as_ref().map(|a| &a.1), "role": r.13, "orchestrator": Some(r.0) == orch, "last_tool": r.14, "forge": r.15, "fini": finis.contains(&r.0),
            "attribuees": attribuees.into_iter().map(|(n, ti)| json!({ "number": n, "title": ti })).collect::<Vec<_>>(),
        }));
    }
    Ok(Json(json!(out)))
}

/// Événement d'agent dans l'historique de la tâche (« IA ») et rafraîchissement du kanban du site (#298).
pub(crate) async fn evenement(
    st: &AppState,
    agent: i64,
    task_id: i64,
    quoi: &str,
) -> Result<(), AppError> {
    let r: Option<(i64, String, i64)> = sqlx::query_as(
        "SELECT a.user_id, a.name, t.map_id FROM api_tokens a, tasks t WHERE a.id = ? AND t.id = ?",
    )
    .bind(agent)
    .bind(task_id)
    .fetch_optional(&st.db)
    .await?;
    if let Some((uid, nom, mid)) = r {
        sqlx::query("INSERT INTO task_events (task_id, user_id, what, via) VALUES (?, ?, ?, 'IA')")
            .bind(task_id)
            .bind(uid)
            .bind(format!("{quoi} (agent « {nom} »)"))
            .execute(&st.db)
            .await?;
        crate::access::notify(st, mid, json!({ "t": "refresh", "what": "tasks" }));
    }
    Ok(())
}

/// Note un appel d'outil MCP d'un agent sur sa map de travail (#298) : fil en direct de Forge (WebSocket de la map),
/// étape de la tâche, et notifications (tâche bloquée, compilation en échec) au compte de l'agent, sur le site comme
/// dans Forge. `cible` : la tâche visée par comment_task ou set_task_status (sinon la tâche réservée).
pub async fn noter_appel(
    st: &AppState,
    agent: i64,
    mid: i64,
    tool: &str,
    a: &Value,
    res: Result<&Value, ()>,
) {
    let ok = res.is_ok();
    let erreurs = res
        .ok()
        .and_then(|r| r["diagnostics"].as_array())
        .map(|d| d.iter().filter(|x| x["severity"] == "error").count())
        .unwrap_or(0);
    let r: Result<(), AppError> = async {
        let (uid, nom, reservee): (i64, String, Option<i64>) =
            sqlx::query_as("SELECT user_id, name, task_id FROM api_tokens WHERE id = ?")
                .bind(agent)
                .fetch_one(&st.db)
                .await?;
        let cible: Option<i64> = match a["number"].as_i64() {
            Some(n) if matches!(tool, "comment_task" | "set_task_status") => {
                sqlx::query_scalar("SELECT id FROM tasks WHERE map_id = ? AND number = ?")
                    .bind(mid)
                    .bind(n)
                    .fetch_optional(&st.db)
                    .await?
            }
            _ => reservee,
        };
        // Compilation qui passe en échec : on prévient une fois, pas à chaque essai.
        let avant: Option<bool> = sqlx::query_scalar("SELECT ok FROM agent_calls WHERE agent_id = ? AND tool = 'compile_verse' ORDER BY id DESC LIMIT 1")
            .bind(agent)
            .fetch_optional(&st.db)
            .await?;
        let ok_appel = ok && erreurs == 0;
        let id: i64 = sqlx::query_scalar("INSERT INTO agent_calls (agent_id, map_id, task_id, tool, ok, detail) VALUES (?, ?, ?, ?, ?, ?) RETURNING id")
            .bind(agent)
            .bind(mid)
            .bind(cible)
            .bind(tool)
            .bind(ok_appel)
            .bind(crate::resume::detail(tool, a, erreurs))
            .fetch_one(&st.db)
            .await?;
        sqlx::query("DELETE FROM agent_calls WHERE map_id = ? AND at < datetime('now', '-7 days')")
            .bind(mid)
            .execute(&st.db)
            .await?;
        crate::access::notify(st, mid, json!({ "t": "agent", "id": id, "agent": agent, "tool": tool, "ok": ok_appel }));
        if tool == "compile_verse" && ok && erreurs > 0 && avant != Some(false) {
            let texte = format!("Compilation en échec ({erreurs} erreur(s)) pour l'agent « {nom} »");
            crate::account::notify_user(st, uid, mid, &texte, &format!("/map/{mid}")).await;
        }
        if tool == "set_task_status" && ok && a["status"] == "blocked" {
            if let (Some(_), Some(n)) = (cible, a["number"].as_i64()) {
                let texte = format!("Tâche #{n} bloquée par l'agent « {nom} »");
                crate::account::notify_user(st, uid, mid, &texte, &format!("/map/{mid}/taches?q=%23{n}")).await;
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = r {
        tracing::warn!("fil d'activité de l'agent {agent} : {e}");
    }
}

/// Étape de la tâche réservée d'un agent, d'après ses appels depuis qu'il l'a prise : écrit, compilé, testé, relu.
pub(crate) async fn etape(
    st: &AppState,
    agent: i64,
    task_id: i64,
) -> Result<Option<&'static str>, AppError> {
    let outils: Vec<(String, bool)> = sqlx::query_as(
        "SELECT c.tool, c.ok FROM agent_calls c JOIN api_tokens a ON a.id = c.agent_id
         WHERE c.agent_id = ? AND c.task_id = ? AND c.at >= COALESCE(a.task_since, c.at)",
    )
    .bind(agent)
    .bind(task_id)
    .fetch_all(&st.db)
    .await?;
    let relu: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM agent_calls c JOIN api_tokens a ON a.id = c.agent_id WHERE c.task_id = ? AND c.tool = 'comment_task' AND c.ok AND a.role = 'relecteur'",
    )
    .bind(task_id)
    .fetch_one(&st.db)
    .await?;
    let a = |noms: &[&str]| {
        outils
            .iter()
            .any(|(t, ok)| *ok && noms.contains(&t.as_str()))
    };
    Ok(if relu > 0 {
        Some("relu")
    } else if a(&["start_session", "push_to_session", "session_output"]) && a(&["compile_verse"]) {
        Some("testé")
    } else if a(&["compile_verse"]) {
        Some("compilé")
    } else if a(&[
        "write_verse_file",
        "create_widget",
        "update_actors",
        "duplicate_actors",
        "place_device",
        "place_mesh",
        "build_modular",
        "dress_zone",
        "paint_terrain",
        "import_asset",
        "set_island_settings",
    ]) {
        Some("écrit")
    } else {
        None
    })
}

/// Fil d'activité des agents de la map (#298) : les 50 derniers appels, le plus récent d'abord. `?after=` pour la suite.
pub async fn activite(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, i64>>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    let rows: Vec<(i64, String, Option<String>, String, bool, String, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT c.id, a.name, a.role, c.tool, c.ok, c.at, t.number, c.detail FROM agent_calls c JOIN api_tokens a ON a.id = c.agent_id
         LEFT JOIN tasks t ON t.id = c.task_id WHERE c.map_id = ? AND a.user_id = ? AND c.id > ? AND (? = 0 OR c.agent_id = ?) ORDER BY c.id DESC LIMIT 50",
    )
    .bind(mid)
    .bind(u.id)
    .bind(q.get("after").copied().unwrap_or(0))
    .bind(q.get("agent").copied().unwrap_or(0))
    .bind(q.get("agent").copied().unwrap_or(0))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!(rows
        .into_iter()
        .map(|(id, nom, role, tool, ok, at, n, detail)| json!({ "id": id, "agent": nom, "role": role, "tool": tool, "ok": ok, "at": at, "task": n, "detail": detail }))
        .collect::<Vec<_>>())))
}

/// Délai sans aucun appel MCP au-delà duquel la réservation d'un agent se libère seule (#114).
pub const SILENCE: &str = "-2 hours";

/// Libère les tâches des agents silencieux depuis plus de 2 h, en laissant une note de reprise pour le suivant.
/// Appelée à la demande (claim_task, next_task, liste des agents) : pas de tâche de fond à surveiller.
/// Clé créée par Forge pour un outil lancé (« … · Forge », #95) qui ne s'est jamais connecté au bout de 10 minutes
/// (outil pas relié à POP, lancement raté) : révoquée, pour ne pas apparaître comme une IA connectée (#464).
pub async fn retirer_cles_jamais_connectees(st: &AppState, mid: i64) -> Result<u64, AppError> {
    Ok(sqlx::query(
        "DELETE FROM api_tokens WHERE map_id = ? AND last_used IS NULL AND name LIKE '% · Forge' AND created_at < datetime('now', '-10 minutes')",
    )
    .bind(mid)
    .execute(&st.db)
    .await?
    .rows_affected())
}

pub async fn liberer_silencieux(st: &AppState) -> Result<u64, AppError> {
    let mut tx = st.db.begin().await?;
    let r = sqlx::query(
        "INSERT INTO task_progress (task_id, agent_id, agent_name, todo, auto)
         SELECT task_id, id, name, 'Réservation libérée par POP : agent « ' || name || ' » sans activité depuis ' || COALESCE(last_used, task_since) || ' (UTC). Relisez la note précédente et le journal avant de reprendre.', 1
         FROM api_tokens WHERE task_id IS NOT NULL AND COALESCE(last_used, task_since) < datetime('now', ?)",
    )
    .bind(SILENCE)
    .execute(&mut *tx)
    .await?;
    let tenues: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT task_id, user_id, name FROM api_tokens WHERE task_id IS NOT NULL AND COALESCE(last_used, task_since) < datetime('now', ?)",
    )
    .bind(SILENCE)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("UPDATE api_tokens SET task_id = NULL, task_since = NULL WHERE task_id IS NOT NULL AND COALESCE(last_used, task_since) < datetime('now', ?)")
        .bind(SILENCE)
        .execute(&mut *tx)
        .await?;
    let mut maps = vec![];
    for (tid, uid, nom) in tenues {
        maps.extend(
            remettre_a_faire(
                &mut tx,
                tid,
                Some(uid),
                &format!("agent « {nom} » sans activité depuis 2 h"),
            )
            .await?,
        );
    }
    tx.commit().await?;
    for mid in maps {
        crate::access::notify(st, mid, json!({ "t": "refresh", "what": "tasks" }));
    }
    Ok(r.rows_affected())
}

/// Une tâche « En cours » que plus personne ne tient (ni humain assigné, ni agent qui l'a réservée) repasse « À faire »
/// (#717), avec un événement dans son historique : sinon elle reste « En cours » sans personne et `next_task` ne la
/// propose plus. Une tâche bloquée, faite ou encore tenue ne change pas. Rend la map de la tâche si elle a changé.
pub(crate) async fn remettre_a_faire(
    c: &mut sqlx::SqliteConnection,
    tid: i64,
    uid: Option<i64>,
    pourquoi: &str,
) -> Result<Option<i64>, AppError> {
    // Libre : en cours, sans humain assigné, sans agent qui la tient.
    let r = sqlx::query(
        "INSERT INTO task_events (task_id, user_id, what, via) SELECT id, ?, ?, 'Automatique' FROM tasks WHERE id = ? AND status = 'doing' AND assignee_id IS NULL AND NOT EXISTS (SELECT 1 FROM api_tokens a WHERE a.task_id = tasks.id)",
    )
    .bind(uid)
    .bind(format!("En cours → À faire : plus personne dessus ({pourquoi})"))
    .bind(tid)
    .execute(&mut *c)
    .await?;
    if r.rows_affected() == 0 {
        return Ok(None);
    }
    sqlx::query("UPDATE tasks SET status = 'todo' WHERE id = ? AND status = 'doing' AND assignee_id IS NULL AND NOT EXISTS (SELECT 1 FROM api_tokens a WHERE a.task_id = tasks.id)")
        .bind(tid)
        .execute(&mut *c)
        .await?;
    Ok(sqlx::query_scalar("SELECT map_id FROM tasks WHERE id = ?")
        .bind(tid)
        .fetch_optional(&mut *c)
        .await?)
}

/// `remettre_a_faire` hors transaction, avec rafraîchissement du kanban.
pub(crate) async fn remettre_a_faire_st(
    st: &AppState,
    tid: i64,
    uid: Option<i64>,
    pourquoi: &str,
) -> Result<(), AppError> {
    let mut c = st.db.acquire().await?;
    if let Some(mid) = remettre_a_faire(&mut c, tid, uid, pourquoi).await? {
        crate::access::notify(st, mid, json!({ "t": "refresh", "what": "tasks" }));
    }
    Ok(())
}

/// La note de reprise la plus récente d'une tâche, s'il y en a une, avec la précédente note d'un agent quand la
/// dernière vient de POP (libération automatique).
pub async fn reprise(st: &AppState, task_id: i64) -> Result<Value, AppError> {
    let rows: Vec<(String, String, String, String, bool, String)> = sqlx::query_as(
        "SELECT agent_name, done, todo, files, auto, created_at FROM task_progress WHERE task_id = ? ORDER BY id DESC LIMIT 2",
    )
    .bind(task_id)
    .fetch_all(&st.db)
    .await?;
    let note = |r: &(String, String, String, String, bool, String)| json!({ "par": r.0, "fait": r.1, "reste": r.2, "fichiers": serde_json::from_str::<Value>(&r.3).unwrap_or(json!([])), "automatique": r.4, "le": r.5 });
    Ok(match rows.as_slice() {
        [] => Value::Null,
        [d, p, ..] if d.4 && !p.4 => json!({ "derniere": note(d), "precedente": note(p) }),
        [d, ..] => json!({ "derniere": note(d) }),
    })
}

/// Refus d'un outil qui exige une tâche réservée (#852) : il dit comment en avoir une.
pub const AUCUNE_TACHE: &str = "Aucune tâche réservée : réservez-en une (claim_task) ou, si votre humain vous a donné un travail qui n'en a pas, créez-la avec create_task claim: true.";

/// `save_progress` : l'agent note où il en est sur sa tâche réservée (fait, reste, fichiers).
pub async fn save_progress(st: &AppState, agent: i64, a: &Value) -> Result<Value, AppError> {
    let t: Option<(Option<i64>, String)> =
        sqlx::query_as("SELECT task_id, name FROM api_tokens WHERE id = ?")
            .bind(agent)
            .fetch_optional(&st.db)
            .await?;
    let (Some(tid), nom) = t.unwrap_or((None, String::new())) else {
        return Err(bad(AUCUNE_TACHE));
    };
    let texte = |k: &str| -> Result<String, AppError> {
        let v = a[k].as_str().unwrap_or("").trim().to_string();
        if v.chars().count() > 2000 {
            return Err(bad(format!("{k} : 2 000 caractères au plus.")));
        }
        Ok(v)
    };
    let (fait, reste) = (texte("done")?, texte("todo")?);
    if fait.is_empty() && reste.is_empty() {
        return Err(bad(
            "Écrivez au moins ce qui est fait (done) ou ce qui reste (todo).",
        ));
    }
    let fichiers: Vec<String> = a["files"]
        .as_array()
        .map(|f| {
            f.iter()
                .filter_map(|x| x.as_str())
                .take(50)
                .map(|x| x.chars().take(300).collect())
                .collect()
        })
        .unwrap_or_default();
    sqlx::query("INSERT INTO task_progress (task_id, agent_id, agent_name, done, todo, files) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(tid)
        .bind(agent)
        .bind(&nom)
        .bind(&fait)
        .bind(&reste)
        .bind(json!(fichiers).to_string())
        .execute(&st.db)
        .await?;
    Ok(
        json!({ "message": "Progression enregistrée : un agent qui reprend cette tâche la recevra." }),
    )
}

/// La tâche réservée par l'agent sur cette map, avec sa note de reprise ; et les tâches libres interrompues (avec
/// une note), à reprendre de préférence. Pour next_task.
pub async fn pour_next_task(st: &AppState, agent: i64, mid: i64) -> Result<Value, AppError> {
    liberer_silencieux(st).await?;
    let mienne: Option<(i64, i64, String)> = sqlx::query_as(
        "SELECT t.id, t.number, t.title FROM api_tokens a JOIN tasks t ON t.id = a.task_id WHERE a.id = ? AND t.map_id = ?",
    )
    .bind(agent)
    .bind(mid)
    .fetch_optional(&st.db)
    .await?;
    let mienne = match mienne {
        Some((id, n, titre)) => {
            let mut v = json!({ "number": n, "title": titre, "reprise": reprise(st, id).await? });
            // #731 : sa tâche s'est retrouvée en attente (ordre changé) : la mettre en pause.
            if let Some(att) = crate::ordre::attente(st, id).await? {
                v["en_attente"] = json!(format!(
                    "{} Notez où vous en êtes (save_progress) et passez à la tâche à faire avant.",
                    att.phrase(n)
                ));
            }
            v
        }
        None => Value::Null,
    };
    // Sûr : seule la constante PRENABLE_PAR_AGENT est insérée, les valeurs passent par bind.
    let libres: Vec<(i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.id, t.number, t.title FROM tasks t WHERE t.map_id = ?2 AND t.status <> 'done'
           AND EXISTS (SELECT 1 FROM task_progress p WHERE p.task_id = t.id)
           AND NOT EXISTS (SELECT 1 FROM api_tokens a WHERE a.task_id = t.id)
           AND {PRENABLE_PAR_AGENT}
         ORDER BY t.number LIMIT 10",
    )))
    .bind(agent)
    .bind(mid)
    .fetch_all(&st.db)
    .await?;
    let mut a_reprendre = vec![];
    for (id, n, titre) in libres {
        a_reprendre.push(json!({ "number": n, "title": titre, "reprise": reprise(st, id).await? }));
    }
    // #112 : tâches que l'Orchestrateur a attribuées à cet agent, pas encore faites, avec ce qu'elles attendent.
    let a_moi: Vec<(i64, i64, String, String, Option<String>)> = sqlx::query_as(
        "SELECT t.id, t.number, t.title, t.status, t.description FROM tasks t WHERE t.map_id = ? AND t.agent_id = ? AND t.status <> 'done' ORDER BY t.number LIMIT 20",
    )
    .bind(mid)
    .bind(agent)
    .fetch_all(&st.db)
    .await?;
    // #735 : rangées comme les suggestions de Léo (chemin critique, retours, phases) ; celles qui attendent à la fin.
    let rangs = crate::guide::rangs(st, mid).await?;
    let mut attribuees: Vec<(i64, Value)> = vec![];
    for (id, n, titre, statut, consigne) in a_moi {
        let attend: Vec<i64> = sqlx::query_scalar(
            "SELECT o.number FROM task_deps d JOIN tasks o ON o.id = d.depends_on WHERE d.task_id = ? AND o.status <> 'done' ORDER BY o.number",
        )
        .bind(id)
        .fetch_all(&st.db)
        .await?;
        let mut v = json!({ "number": n, "title": titre, "status": statut, "waiting_on": attend, "description": consigne });
        // #731 : pas encore faisable : dire laquelle prendre d'abord, pas la proposer comme à faire.
        let mut rang = rangs.get(&n).copied().unwrap_or(0);
        if let Some(att) = crate::ordre::attente(st, id).await? {
            v["pas_encore"] = json!(att.phrase(n));
            v["a_faire_avant"] = json!(att.avant);
            rang = i64::MIN;
        }
        attribuees.push((rang, v));
    }
    attribuees.sort_by_key(|a| std::cmp::Reverse(a.0));
    let attribuees: Vec<Value> = attribuees.into_iter().map(|a| a.1).collect();
    Ok(json!({ "ta_tache": mienne, "a_reprendre": a_reprendre, "attribuees": attribuees }))
}

/// #967 : condition SQL « l'agent `?1` peut prendre seul la tâche `t` ». Le texte d'une tâche d'un membre ne fait
/// pas travailler l'IA d'un autre membre sans son accord : un agent prend seul une tâche attribuée à lui (par son
/// humain, #94) ou à son humain, ou une tâche libre (ni humain ni agent attribué) créée par son humain. Une tâche
/// libre sans créateur connu (compte supprimé, tâche insérée hors de POP) n'expose personne : elle reste prenable par
/// l'agent d'un membre qui peut modifier la map (pas un lecteur).
pub const PRENABLE_PAR_AGENT: &str = "EXISTS (SELECT 1 FROM api_tokens a WHERE a.id = ?1 AND (
    t.agent_id = a.id
    OR t.assignee_id = a.user_id
    OR (t.agent_id IS NULL AND t.assignee_id IS NULL AND COALESCE(
          (SELECT e.user_id FROM task_events e WHERE e.task_id = t.id AND e.what = 'Tâche créée' ORDER BY e.id LIMIT 1),
          CASE WHEN EXISTS (SELECT 1 FROM maps m JOIN memberships ms ON ms.studio_id = m.studio_id
                            WHERE m.id = t.map_id AND ms.user_id = a.user_id AND ms.role <> 'viewer')
               THEN a.user_id END) = a.user_id)))";

/// #967 : message quand aucune tâche n'est prenable par l'agent.
pub const RIEN_A_PRENDRE: &str = "Aucune tâche à prendre : les tâches des autres membres ne sont prises que si votre humain vous les attribue.";

/// #967 : numéros des tâches ouvertes de la map que l'agent peut prendre seul.
pub async fn prenables(
    st: &AppState,
    agent: i64,
    mid: i64,
) -> Result<std::collections::HashSet<i64>, AppError> {
    let q = format!(
        "SELECT t.number FROM tasks t WHERE t.map_id = ?2 AND t.status <> 'done' AND {PRENABLE_PAR_AGENT}"
    );
    let v: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(q))
        .bind(agent)
        .bind(mid)
        .fetch_all(&st.db)
        .await?;
    Ok(v.into_iter().collect())
}

/// `claim_task` : l'agent réserve la tâche n° `number` de la map (et libère sa tâche précédente).
pub async fn claim(st: &AppState, agent: i64, mid: i64, number: i64) -> Result<Value, AppError> {
    liberer_silencieux(st).await?;
    let t: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, title, status FROM tasks WHERE map_id = ? AND number = ?")
            .bind(mid)
            .bind(number)
            .fetch_optional(&st.db)
            .await?;
    let (tid, title, status) =
        t.ok_or_else(|| bad(format!("Tâche #{number} introuvable dans cette map.")))?;
    if status == "done" {
        return Err(bad(format!("La tâche #{number} est déjà faite.")));
    }
    // #731 : une tâche qui attend encore une autre tâche ne se réserve pas : elle ne pourrait pas être finie.
    if let Some(att) = crate::ordre::attente(st, tid).await? {
        return Err(AppError::Conflict(att.phrase(number)));
    }
    // #112 : une tâche attribuée par l'Orchestrateur ne se réserve que par son agent.
    let attribuee: Option<(i64, String)> = sqlx::query_as(
        "SELECT a.id, a.name FROM tasks t JOIN api_tokens a ON a.id = t.agent_id WHERE t.id = ? AND a.id <> ?",
    )
    .bind(tid)
    .bind(agent)
    .fetch_optional(&st.db)
    .await?;
    if let Some((_, nom)) = attribuee {
        return Err(AppError::Conflict(format!(
            "La tâche #{number} est attribuée à l'agent « {nom} » par l'Orchestrateur. Prenez une de vos tâches (next_task)."
        )));
    }
    // #967 : la tâche d'un autre membre ne se prend que si son humain l'attribue à l'agent.
    let a_lui: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT t.id FROM tasks t WHERE t.id = ?2 AND {PRENABLE_PAR_AGENT}"
    )))
    .bind(agent)
    .bind(tid)
    .fetch_optional(&st.db)
    .await?;
    if a_lui.is_none() {
        return Err(AppError::Conflict(format!(
            "La tâche #{number} est celle d'un autre membre : un agent ne la prend que si son humain la lui attribue (POP Forge → Agents). Prenez une de vos tâches (next_task)."
        )));
    }
    let autre: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT a.id, a.name, u.name FROM api_tokens a JOIN users u ON u.id = a.user_id WHERE a.task_id = ? AND a.id <> ?",
    )
    .bind(tid)
    .bind(agent)
    .fetch_optional(&st.db)
    .await?;
    if let Some((_, nom, humain)) = autre {
        return Err(AppError::Conflict(format!(
            "La tâche #{number} est déjà prise par l'agent « {nom} » ({humain}). Choisissez-en une autre (next_task)."
        )));
    }
    let avant: Option<(Option<i64>, i64, String)> =
        sqlx::query_as("SELECT task_id, user_id, name FROM api_tokens WHERE id = ?")
            .bind(agent)
            .fetch_optional(&st.db)
            .await?;
    // L'index unique sur task_id tranche une course entre deux agents : le second reçoit une erreur.
    sqlx::query("UPDATE api_tokens SET task_id = ?, task_since = datetime('now') WHERE id = ?")
        .bind(tid)
        .bind(agent)
        .execute(&st.db)
        .await
        .map_err(|_| {
            AppError::Conflict(format!(
                "La tâche #{number} vient d'être prise par un autre agent."
            ))
        })?;
    evenement(st, agent, tid, "Prise").await?;
    // La tâche précédente, lâchée pour celle-ci (#717).
    if let Some((Some(prec), uid, nom)) = avant.filter(|a| a.0 != Some(tid)) {
        remettre_a_faire_st(
            st,
            prec,
            Some(uid),
            &format!("l'agent « {nom} » a pris #{number}"),
        )
        .await?;
    }
    let reprise = reprise(st, tid).await?;
    let message = if reprise.is_null() {
        format!("Tâche #{number} réservée pour cet agent.")
    } else {
        format!("Tâche #{number} réservée pour cet agent. Elle a été commencée : lisez la note de reprise avant de travailler.")
    };
    Ok(json!({ "number": number, "title": title, "message": message, "reprise": reprise }))
}

/// `release_task` : l'agent libère sa tâche.
pub async fn release(st: &AppState, agent: i64) -> Result<Value, AppError> {
    let t: Option<i64> = sqlx::query_scalar("SELECT task_id FROM api_tokens WHERE id = ?")
        .bind(agent)
        .fetch_optional(&st.db)
        .await?
        .flatten();
    if let Some(tid) = t {
        evenement(st, agent, tid, "Libérée").await?;
    }
    // Libérer sa tâche, c'est s'arrêter (#649) : l'agent sort du studio jusqu'à son prochain appel.
    sqlx::query("UPDATE api_tokens SET task_id = NULL, task_since = NULL, fini_at = datetime('now') WHERE id = ?")
        .bind(agent)
        .execute(&st.db)
        .await?;
    if let Some(tid) = t {
        let qui: Option<(i64, String)> =
            sqlx::query_as("SELECT user_id, name FROM api_tokens WHERE id = ?")
                .bind(agent)
                .fetch_optional(&st.db)
                .await?;
        let (uid, nom) = qui.unzip();
        remettre_a_faire_st(
            st,
            tid,
            uid,
            &format!("agent « {} » arrêté", nom.unwrap_or_default()),
        )
        .await?;
    }
    notifier_fin(st, agent).await?;
    Ok(json!({ "message": "Tâche libérée." }))
}

/// Un humain libère la tâche d'un de ses agents (#670) : agent parti sans `release_task` (Forge fermé, IA quittée),
/// terminal fermé ou clé retirée. Note de reprise comme la libération automatique. Vrai si une tâche était tenue.
pub async fn liberer_par_humain(st: &AppState, agent: i64, qui: &str) -> Result<bool, AppError> {
    let r = sqlx::query(
        "INSERT INTO task_progress (task_id, agent_id, agent_name, todo, auto)
         SELECT task_id, id, name, 'Réservation libérée par ' || ? || ' : l''agent « ' || name || ' » s''est arrêté sans libérer sa tâche. Relisez la note précédente et le journal avant de reprendre.', 1
         FROM api_tokens a WHERE id = ? AND EXISTS (SELECT 1 FROM tasks t WHERE t.id = a.task_id AND t.status <> 'done')",
    )
    .bind(qui)
    .bind(agent)
    .execute(&st.db)
    .await?;
    if r.rows_affected() == 0 {
        // Tâche déjà faite (ou aucune) : la réservation restante n'a plus de sens, on l'efface sans note.
        sqlx::query("UPDATE api_tokens SET task_id = NULL, task_since = NULL WHERE id = ?")
            .bind(agent)
            .execute(&st.db)
            .await?;
        return Ok(false);
    }
    release(st, agent).await?;
    Ok(true)
}

#[derive(serde::Deserialize)]
pub struct LibererIn {
    #[serde(default)]
    couper: bool,
    /// « Retirer de la salle » (#693) : comme `end_session`, il revient à son prochain appel d'outil.
    #[serde(default)]
    retirer: bool,
}

/// `POST /api/maps/{mid}/agents/{aid}/release` (#670) : l'humain libère la tâche d'un de ses agents qui ne répond plus ;
/// `couper` le coupe aussi. Seulement ses propres agents.
pub async fn route_liberer(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid)): Path<(i64, i64)>,
    Json(b): Json<LibererIn>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    let (_, nom) = agent_de(&st, mid, aid, u.id).await?;
    let libere = liberer_par_humain(&st, aid, &u.name).await?;
    if b.couper {
        sqlx::query("UPDATE api_tokens SET scope = 'off' WHERE id = ?")
            .bind(aid)
            .execute(&st.db)
            .await?;
    }
    // Retiré ou coupé depuis la salle (#693) : il sort du studio tout de suite, comme après `end_session`.
    if b.retirer || b.couper {
        sqlx::query("UPDATE api_tokens SET fini_at = datetime('now') WHERE id = ?")
            .bind(aid)
            .execute(&st.db)
            .await?;
        notifier_fin(&st, aid).await?;
    }
    let quoi = match (libere, b.couper, b.retirer) {
        (true, true, _) => "tâche libérée, agent coupé",
        (false, true, _) => "coupé",
        (true, false, true) => "tâche libérée, retiré de la salle",
        (false, false, true) => "retiré de la salle",
        (true, false, false) => "tâche libérée",
        (false, false, false) => "aucune tâche à libérer",
    };
    crate::access::log_activity(
        &st,
        mid,
        Some(u.id),
        "agent",
        &format!("Agent « {nom} » : {quoi}"),
        "",
    )
    .await?;
    crate::access::notify(&st, mid, json!({ "t": "refresh", "what": "ai" }));
    Ok(Json(json!({ "ok": true, "released": libere })))
}

/// `end_session` (#649) : l'agent a fini (son humain a validé) et s'arrête. Sa tâche réservée non faite est libérée ;
/// POP et Forge le retirent du studio tout de suite. Tout appel MCP suivant efface la fin.
pub async fn terminer(st: &AppState, agent: i64, _mid: Option<i64>) -> Result<Value, AppError> {
    // #699 : une tâche UEFN réservée ne se termine que par son check-in Lore ; partir sans, c'est la laisser
    // « En cours » sans personne alors que le travail est annoncé fini.
    let uefn: Option<i64> = sqlx::query_scalar(
        "SELECT t.number FROM api_tokens a JOIN tasks t ON t.id = a.task_id WHERE a.id = ? AND t.status IN ('todo', 'doing') AND t.uefn = 1",
    )
    .bind(agent)
    .fetch_optional(&st.db)
    .await?;
    if let Some(n) = uefn {
        return Err(AppError::Conflict(format!(
            "Session non terminée : votre tâche UEFN #{n} n’est pas faite. Si son travail est fini, archivez-le avec lore_checkin « #{n} ce qui a été fait » : la tâche passe seule à « Faite ». Sinon, notez où vous en êtes (save_progress) et rendez-la avec release_task. Puis rappelez end_session."
        )));
    }
    let ouverte: Option<i64> = sqlx::query_scalar(
        "SELECT t.id FROM api_tokens a JOIN tasks t ON t.id = a.task_id WHERE a.id = ? AND t.status <> 'done'",
    )
    .bind(agent)
    .fetch_optional(&st.db)
    .await?;
    if ouverte.is_some() {
        release(st, agent).await?;
    }
    sqlx::query("UPDATE api_tokens SET fini_at = datetime('now') WHERE id = ?")
        .bind(agent)
        .execute(&st.db)
        .await?;
    notifier_fin(st, agent).await?;
    Ok(json!({ "message": if ouverte.is_some() {
        "Session terminée : votre tâche non faite a été libérée, vous êtes retiré du studio jusqu'à votre prochain appel."
    } else {
        "Session terminée : vous êtes retiré du studio jusqu'à votre prochain appel."
    } }))
}

/// L'agent passe à « fait » la tâche qu'il avait réservée : il a fini (#649).
pub async fn fin_si_sa_tache(st: &AppState, agent: i64, tid: i64) -> Result<(), AppError> {
    let r =
        sqlx::query("UPDATE api_tokens SET fini_at = datetime('now') WHERE id = ? AND task_id = ?")
            .bind(agent)
            .bind(tid)
            .execute(&st.db)
            .await?;
    if r.rows_affected() > 0 {
        notifier_fin(st, agent).await?;
    }
    Ok(())
}

/// Forge et le site relisent les agents de la map en direct.
async fn notifier_fin(st: &AppState, agent: i64) -> Result<(), AppError> {
    let mid: Option<i64> = sqlx::query_scalar("SELECT map_id FROM api_tokens WHERE id = ?")
        .bind(agent)
        .fetch_optional(&st.db)
        .await?
        .flatten();
    if let Some(mid) = mid {
        crate::access::notify(st, mid, json!({ "t": "refresh", "what": "ai" }));
    }
    Ok(())
}

/// Refuse l'écriture d'un fichier Verse qu'un autre agent a écrit depuis qu'il a réservé sa tâche en cours.
pub async fn check_file(st: &AppState, agent: i64, mid: i64, path: &str) -> Result<(), AppError> {
    let autre: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT a.name, u.name, t.number FROM uefn_actions x
         JOIN api_tokens a ON a.id = x.agent_id JOIN users u ON u.id = a.user_id JOIN tasks t ON t.id = a.task_id
         WHERE x.map_id = ? AND x.action = 'write_file' AND x.agent_id <> ? AND json_extract(x.args, '$.path') = ?
           AND x.at >= a.task_since AND x.status <> 'undone'
         ORDER BY x.id DESC LIMIT 1",
    )
    .bind(mid)
    .bind(agent)
    .bind(path)
    .fetch_optional(&st.db)
    .await?;
    match autre {
        Some((nom, humain, n)) => Err(AppError::Conflict(format!(
            "{path} est en cours de modification par l'agent « {nom} » ({humain}) pour la tâche #{n}."
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Monde {
        st: AppState,
        mid: i64,
        humain: AuthUser,
        a: i64,
        b: i64,
    }

    async fn monde() -> Monde {
        let st = crate::test_state().await;
        let q = |s: &'static str| sqlx::query_scalar::<_, i64>(s);
        let sid = q("INSERT INTO studios (name) VALUES ('S') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mid = sqlx::query_scalar::<_, i64>(
            "INSERT INTO maps (studio_id, name) VALUES (?, 'M') RETURNING id",
        )
        .bind(sid)
        .fetch_one(&st.db)
        .await
        .unwrap();
        let uid = q("INSERT INTO users (email, name, password_hash) VALUES ('h@a.fr', 'Yanis', 'x') RETURNING id").fetch_one(&st.db).await.unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(sid)
            .bind(uid)
            .execute(&st.db)
            .await
            .unwrap();
        for n in 1..=2 {
            sqlx::query("INSERT INTO tasks (map_id, number, title) VALUES (?, ?, ?)")
                .bind(mid)
                .bind(n)
                .bind(format!("Tâche {n}"))
                .execute(&st.db)
                .await
                .unwrap();
        }
        let jeton = |nom: &'static str, kind: &'static str| {
            let st = st.clone();
            async move {
                sqlx::query_scalar::<_, i64>("INSERT INTO api_tokens (user_id, map_id, name, token_hash, kind) VALUES (?, ?, ?, ?, ?) RETURNING id")
                    .bind(uid).bind(mid).bind(nom).bind(format!("h-{nom}")).bind(kind).fetch_one(&st.db).await.unwrap()
            }
        };
        let a = jeton("Claude", "claude_code").await;
        let b = jeton("Codex", "codex").await;
        let humain = AuthUser {
            id: uid,
            email: "h@a.fr".into(),
            name: "Yanis".into(),
            sid: String::new(),
        };
        Monde {
            st,
            mid,
            humain,
            a,
            b,
        }
    }

    async fn statut(m: &Monde, n: i64) -> String {
        sqlx::query_scalar("SELECT status FROM tasks WHERE map_id = ? AND number = ?")
            .bind(m.mid)
            .bind(n)
            .fetch_one(&m.st.db)
            .await
            .unwrap()
    }

    async fn en_cours(m: &Monde, n: i64) {
        sqlx::query("UPDATE tasks SET status = 'doing' WHERE map_id = ? AND number = ?")
            .bind(m.mid)
            .bind(n)
            .execute(&m.st.db)
            .await
            .unwrap();
    }

    /// #717 : un agent qui libère sa tâche (release_task, libération par son humain) la remet « À faire » ; une tâche
    /// tenue aussi par un humain reste « En cours ».
    #[tokio::test]
    async fn liberer_remet_la_tache_a_faire() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        en_cours(&m, 1).await;
        release(&m.st, m.a).await.unwrap();
        assert_eq!(statut(&m, 1).await, "todo");
        let ev: Vec<String> = sqlx::query_scalar("SELECT e.what FROM task_events e JOIN tasks t ON t.id = e.task_id WHERE t.number = 1 ORDER BY e.id")
            .fetch_all(&m.st.db).await.unwrap();
        assert!(
            ev.last().unwrap().contains("agent « Claude » arrêté"),
            "{ev:?}"
        );
        // Libérée par l'humain (#670).
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        en_cours(&m, 1).await;
        assert!(liberer_par_humain(&m.st, m.a, "Yanis").await.unwrap());
        assert_eq!(statut(&m, 1).await, "todo");
        // Un humain est aussi dessus : elle reste en cours.
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        en_cours(&m, 1).await;
        sqlx::query("UPDATE tasks SET assignee_id = ? WHERE number = 1")
            .bind(m.humain.id)
            .execute(&m.st.db)
            .await
            .unwrap();
        release(&m.st, m.a).await.unwrap();
        assert_eq!(statut(&m, 1).await, "doing");
    }

    /// #717 : la libération automatique (2 h de silence) remet la tâche « À faire », sauf si elle est bloquée.
    #[tokio::test]
    async fn silence_remet_a_faire_sauf_bloquee() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        claim(&m.st, m.b, m.mid, 2).await.unwrap();
        en_cours(&m, 1).await;
        sqlx::query("UPDATE tasks SET status = 'blocked' WHERE number = 2")
            .execute(&m.st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now', '-3 hours'), task_since = datetime('now', '-3 hours')")
            .execute(&m.st.db).await.unwrap();
        assert_eq!(liberer_silencieux(&m.st).await.unwrap(), 2);
        assert_eq!(statut(&m, 1).await, "todo");
        assert_eq!(statut(&m, 2).await, "blocked");
    }

    /// #717 : un agent qui prend une autre tâche remet la précédente « À faire » s'il la laisse sans personne.
    #[tokio::test]
    async fn prendre_une_autre_tache_remet_la_precedente_a_faire() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        en_cours(&m, 1).await;
        claim(&m.st, m.a, m.mid, 2).await.unwrap();
        assert_eq!(statut(&m, 1).await, "todo");
    }

    /// #717 : la migration de rattrapage remet « À faire » une tâche orpheline (prise par un agent puis lâchée), mais
    /// pas une tâche tenue par un agent ni une tâche passée « En cours » à la main sans personne.
    #[tokio::test]
    async fn rattrapage_des_taches_orphelines() {
        let m = monde().await;
        sqlx::query(
            "INSERT INTO tasks (map_id, number, title, status) VALUES (?, 3, 'Tâche 3', 'doing')",
        )
        .bind(m.mid)
        .execute(&m.st.db)
        .await
        .unwrap();
        en_cours(&m, 1).await;
        en_cours(&m, 2).await;
        for n in [1, 2] {
            sqlx::query("INSERT INTO task_events (task_id, what, via) SELECT id, 'Prise (agent « Claude »)', 'IA' FROM tasks WHERE number = ?")
                .bind(n).execute(&m.st.db).await.unwrap();
        }
        // #2 tenue par Codex ; #1 orpheline ; #3 en cours à la main, jamais prise.
        sqlx::query(
            "UPDATE api_tokens SET task_id = (SELECT id FROM tasks WHERE number = 2) WHERE id = ?",
        )
        .bind(m.b)
        .execute(&m.st.db)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0077_taches_orphelines.sql"))
            .execute(&m.st.db)
            .await
            .unwrap();
        assert_eq!(statut(&m, 1).await, "todo");
        assert_eq!(statut(&m, 2).await, "doing");
        assert_eq!(statut(&m, 3).await, "doing");
    }

    /// #701 : la route des agents donne l'heure de la dernière action UEFN (null sans action) et refuse hors du studio.
    #[tokio::test]
    async fn derniere_action_datee() {
        let m = monde().await;
        sqlx::query("INSERT INTO uefn_actions (map_id, action, args, summary, agent_id, at) VALUES (?, 'place', '{}', 'Archivage Lore', ?, datetime('now', '-3 days'))")
            .bind(m.mid).bind(m.a).execute(&m.st.db).await.unwrap();
        let Json(l) = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap();
        let fiche = |id: i64| {
            l.as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == id)
                .cloned()
                .unwrap()
        };
        assert_eq!(fiche(m.a)["last_action"], "Archivage Lore");
        assert!(fiche(m.a)["last_action_at"].as_str().is_some());
        assert!(fiche(m.b)["last_action_at"].is_null());
        let dehors: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('x@a.fr', 'X', 'x') RETURNING id").fetch_one(&m.st.db).await.unwrap();
        let x = AuthUser {
            id: dehors,
            email: "x@a.fr".into(),
            name: "X".into(),
            sid: String::new(),
        };
        assert!(list(State(m.st.clone()), x, Path(m.mid)).await.is_err());
    }

    /// #693 : « Retirer de la salle » libère la tâche avec une note et sort l'agent du studio ; « Couper » le passe en
    /// off ; l'agent d'un autre utilisateur est refusé.
    #[tokio::test]
    async fn retirer_ou_couper_depuis_la_salle() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        let b = |retirer: bool, couper: bool| Json(LibererIn { retirer, couper });
        route_liberer(
            State(m.st.clone()),
            m.humain.clone(),
            Path((m.mid, m.a)),
            b(true, false),
        )
        .await
        .unwrap();
        let (tache, fini, scope): (Option<i64>, Option<String>, String) =
            sqlx::query_as("SELECT task_id, fini_at, scope FROM api_tokens WHERE id = ?")
                .bind(m.a)
                .fetch_one(&m.st.db)
                .await
                .unwrap();
        assert!(tache.is_none() && fini.is_some() && scope != "off");
        let notes: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM task_progress WHERE agent_id = ?")
                .bind(m.a)
                .fetch_one(&m.st.db)
                .await
                .unwrap();
        assert_eq!(notes, 1, "note de reprise");
        route_liberer(
            State(m.st.clone()),
            m.humain.clone(),
            Path((m.mid, m.b)),
            b(false, true),
        )
        .await
        .unwrap();
        let scope: String = sqlx::query_scalar("SELECT scope FROM api_tokens WHERE id = ?")
            .bind(m.b)
            .fetch_one(&m.st.db)
            .await
            .unwrap();
        assert_eq!(scope, "off");
        let autre: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('o@a.fr', 'O', 'x') RETURNING id").fetch_one(&m.st.db).await.unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) SELECT studio_id, ?, 'member' FROM maps WHERE id = ?").bind(autre).bind(m.mid).execute(&m.st.db).await.unwrap();
        let o = AuthUser {
            id: autre,
            email: "o@a.fr".into(),
            name: "O".into(),
            sid: String::new(),
        };
        assert!(
            route_liberer(State(m.st.clone()), o, Path((m.mid, m.a)), b(true, false))
                .await
                .is_err()
        );
    }

    /// #114 : note de reprise rendue à l'agent qui reprend ; réservation silencieuse libérée après 2 h, avec une note.
    #[tokio::test]
    async fn reprise_d_une_tache() {
        let m = monde().await;
        // Sans tâche réservée : refus clair.
        assert!(save_progress(&m.st, m.a, &json!({ "done": "x" }))
            .await
            .is_err());
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        assert!(save_progress(&m.st, m.a, &json!({})).await.is_err());
        save_progress(&m.st, m.a, &json!({ "done": "Minuteur écrit", "todo": "Brancher le HUD", "files": ["minuteur.verse"] })).await.unwrap();
        let n = pour_next_task(&m.st, m.a, m.mid).await.unwrap();
        assert_eq!(
            n["ta_tache"]["reprise"]["derniere"]["reste"],
            "Brancher le HUD"
        );
        release(&m.st, m.a).await.unwrap();

        // Un autre agent reprend la tâche : il reçoit la note, et next_task la lui proposait.
        let n = pour_next_task(&m.st, m.b, m.mid).await.unwrap();
        assert_eq!(n["a_reprendre"][0]["number"], 1);
        let r = claim(&m.st, m.b, m.mid, 1).await.unwrap();
        assert_eq!(r["reprise"]["derniere"]["fait"], "Minuteur écrit");
        assert_eq!(r["reprise"]["derniere"]["fichiers"][0], "minuteur.verse");
        assert!(r["message"].as_str().unwrap().contains("note de reprise"));

        // Silencieux depuis plus de 2 h : la tâche se libère seule, avec une note automatique et la note de l'agent.
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now', '-3 hours'), task_since = datetime('now', '-3 hours') WHERE id = ?")
            .bind(m.b).execute(&m.st.db).await.unwrap();
        save_progress(&m.st, m.b, &json!({ "todo": "Tester en session" }))
            .await
            .unwrap();
        // Actif il y a 1 h : rien ne bouge.
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now', '-1 hours') WHERE id = ?")
            .bind(m.b)
            .execute(&m.st.db)
            .await
            .unwrap();
        assert_eq!(liberer_silencieux(&m.st).await.unwrap(), 0);
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now', '-3 hours') WHERE id = ?")
            .bind(m.b)
            .execute(&m.st.db)
            .await
            .unwrap();
        let r = claim(&m.st, m.a, m.mid, 1).await.unwrap();
        assert_eq!(r["reprise"]["derniere"]["automatique"], true, "{r}");
        assert_eq!(r["reprise"]["precedente"]["reste"], "Tester en session");
        let libre: Option<i64> = sqlx::query_scalar("SELECT task_id FROM api_tokens WHERE id = ?")
            .bind(m.b)
            .fetch_one(&m.st.db)
            .await
            .unwrap();
        assert_eq!(libre, None);
    }

    /// #670 : l'humain libère la tâche d'un de ses agents parti sans release_task (note de reprise) et peut le couper ;
    /// l'agent d'un autre compte est refusé.
    #[tokio::test]
    async fn humain_libere_la_tache_d_un_agent() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        let autre = AuthUser {
            id: sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('b@a.fr', 'Lea', 'x') RETURNING id").fetch_one(&m.st.db).await.unwrap(),
            email: "b@a.fr".into(),
            name: "Lea".into(),
            sid: String::new(),
        };
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) SELECT studio_id, ?, 'member' FROM maps WHERE id = ?")
            .bind(autre.id).bind(m.mid).execute(&m.st.db).await.unwrap();
        let refus = route_liberer(
            State(m.st.clone()),
            autre,
            Path((m.mid, m.a)),
            Json(LibererIn {
                couper: true,
                retirer: false,
            }),
        )
        .await;
        assert!(matches!(refus, Err(AppError::NotFound)));
        let r = route_liberer(
            State(m.st.clone()),
            m.humain.clone(),
            Path((m.mid, m.a)),
            Json(LibererIn {
                couper: true,
                retirer: false,
            }),
        )
        .await
        .unwrap();
        assert_eq!(r.0["released"], true);
        let (tache, scope): (Option<i64>, String) =
            sqlx::query_as("SELECT task_id, scope FROM api_tokens WHERE id = ?")
                .bind(m.a)
                .fetch_one(&m.st.db)
                .await
                .unwrap();
        assert_eq!((tache, scope.as_str()), (None, "off"));
        let r = claim(&m.st, m.b, m.mid, 1).await.unwrap();
        assert_eq!(r["reprise"]["derniere"]["automatique"], true, "{r}");
        // Tâche déjà faite : la réservation restante s'efface sans note ni événement.
        sqlx::query("UPDATE tasks SET status = 'done' WHERE map_id = ? AND number = 1")
            .bind(m.mid)
            .execute(&m.st.db)
            .await
            .unwrap();
        assert!(!liberer_par_humain(&m.st, m.b, "Yanis").await.unwrap());
    }

    /// #298 : historique « IA » et kanban prévenus, fil d'activité, étape de la tâche, notifications.
    #[tokio::test]
    async fn fil_d_activite() {
        let m = monde().await;
        let mut rx = m.st.hub.subscribe(m.mid);
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        let hist: Vec<(String, String)> = sqlx::query_as("SELECT what, via FROM task_events e JOIN tasks t ON t.id = e.task_id WHERE t.number = 1")
            .fetch_all(&m.st.db).await.unwrap();
        assert!(
            hist.iter()
                .any(|(w, v)| w.starts_with("Prise") && w.contains("Claude") && v == "IA"),
            "{hist:?}"
        );
        let mut vu = false;
        while let Ok(msg) = rx.try_recv() {
            vu |= msg.contains("\"tasks\"");
        }
        assert!(vu, "le kanban du site doit être prévenu");

        // Écrit, puis compilé avec une erreur (notification une seule fois), puis compilé sans erreur, puis testé.
        let ok = json!({});
        noter_appel(&m.st, m.a, m.mid, "write_verse_file", &json!({}), Ok(&ok)).await;
        let l = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap()
            .0;
        assert_eq!(
            l.as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == m.a)
                .unwrap()["task"]["step"],
            "écrit"
        );
        let ko = json!({ "diagnostics": [{ "severity": "error" }] });
        noter_appel(&m.st, m.a, m.mid, "compile_verse", &json!({}), Ok(&ko)).await;
        noter_appel(&m.st, m.a, m.mid, "compile_verse", &json!({}), Ok(&ko)).await;
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM notifications WHERE text LIKE 'Compilation en échec%'",
        )
        .fetch_one(&m.st.db)
        .await
        .unwrap();
        assert_eq!(n, 1);
        noter_appel(&m.st, m.a, m.mid, "compile_verse", &json!({}), Ok(&ok)).await;
        let l = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap()
            .0;
        assert_eq!(
            l.as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == m.a)
                .unwrap()["task"]["step"],
            "compilé"
        );
        noter_appel(&m.st, m.a, m.mid, "start_session", &json!({}), Ok(&ok)).await;
        let l = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap()
            .0;
        assert_eq!(
            l.as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == m.a)
                .unwrap()["task"]["step"],
            "testé"
        );

        // Un relecteur commente la tâche : relu.
        sqlx::query("UPDATE api_tokens SET role = 'relecteur' WHERE id = ?")
            .bind(m.b)
            .execute(&m.st.db)
            .await
            .unwrap();
        noter_appel(
            &m.st,
            m.b,
            m.mid,
            "comment_task",
            &json!({ "number": 1 }),
            Ok(&ok),
        )
        .await;
        let l = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap()
            .0;
        assert_eq!(
            l.as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == m.a)
                .unwrap()["task"]["step"],
            "relu"
        );

        // Tâche bloquée par un agent : notification.
        noter_appel(
            &m.st,
            m.a,
            m.mid,
            "set_task_status",
            &json!({ "number": 1, "status": "blocked" }),
            Ok(&ok),
        )
        .await;
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notifications WHERE text = 'Tâche #1 bloquée par l''agent « Claude »'").fetch_one(&m.st.db).await.unwrap();
        assert_eq!(n, 1);

        // Le fil : le plus récent d'abord, avec l'agent et la tâche.
        let f = activite(
            State(m.st.clone()),
            m.humain.clone(),
            Path(m.mid),
            axum::extract::Query(Default::default()),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(f[0]["tool"], "set_task_status");
        assert_eq!(f.as_array().unwrap().len(), 7);
        assert!(f
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["tool"] == "compile_verse" && x["ok"] == false));
    }

    #[tokio::test]
    async fn une_tache_par_agent() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        // Le second agent est refusé sur la même tâche, avec le nom du premier.
        match claim(&m.st, m.b, m.mid, 1).await {
            Err(AppError::Conflict(msg)) => assert!(msg.contains("Claude"), "{msg}"),
            _ => panic!("la tâche #1 devait être refusée au second agent"),
        }
        claim(&m.st, m.b, m.mid, 2).await.unwrap();
        // Changer de tâche libère la précédente.
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        release(&m.st, m.b).await.unwrap();
        claim(&m.st, m.a, m.mid, 2).await.unwrap();
        claim(&m.st, m.b, m.mid, 1).await.unwrap();
        assert!(claim(&m.st, m.a, m.mid, 99).await.is_err());
    }

    #[tokio::test]
    async fn liste_journal_et_fichiers() {
        let m = monde().await;
        claim(&m.st, m.a, m.mid, 1).await.unwrap();
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now'), calls = 3 WHERE id = ?")
            .bind(m.a)
            .execute(&m.st.db)
            .await
            .unwrap();
        for (agent, path) in [(m.a, "Content/jeu.verse"), (m.b, "Content/hud.verse")] {
            sqlx::query("INSERT INTO uefn_actions (map_id, user_id, source, action, args, summary, status, agent_id, at) VALUES (?, ?, 'mcp', 'write_file', ?, ?, 'done', ?, datetime('now', '+1 second'))")
                .bind(m.mid).bind(m.humain.id).bind(json!({ "path": path }).to_string()).bind(format!("Écrit {path}")).bind(agent)
                .execute(&m.st.db).await.unwrap();
        }
        // Liste : tâche, dernier appel, dernière action.
        let Json(l) = list(State(m.st.clone()), m.humain.clone(), Path(m.mid))
            .await
            .unwrap();
        let claude = l
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == m.a)
            .unwrap();
        assert_eq!(claude["task"]["number"], 1);
        assert_eq!(claude["calls"], 3);
        assert_eq!(claude["last_action"], "Écrit Content/jeu.verse");
        // Journal filtré par agent.
        let q = axum::extract::Query(serde_json::from_value(json!({ "agent": m.b })).unwrap());
        let Json(j) = crate::uefn::journal(State(m.st.clone()), m.humain.clone(), Path(m.mid), q)
            .await
            .unwrap();
        assert_eq!(j.as_array().unwrap().len(), 1);
        assert_eq!(j[0]["agent_name"], "Codex");
        // Fichier écrit par Claude pour sa tâche : Codex ne peut pas l'écrire ; Claude oui.
        assert!(matches!(
            check_file(&m.st, m.b, m.mid, "Content/jeu.verse").await,
            Err(AppError::Conflict(_))
        ));
        check_file(&m.st, m.a, m.mid, "Content/jeu.verse")
            .await
            .unwrap();
        // Codex n'a pas de tâche : son fichier ne bloque personne.
        check_file(&m.st, m.a, m.mid, "Content/hud.verse")
            .await
            .unwrap();
        // Claude libère sa tâche : le fichier est de nouveau libre.
        release(&m.st, m.a).await.unwrap();
        check_file(&m.st, m.b, m.mid, "Content/jeu.verse")
            .await
            .unwrap();
    }
}

/// Agent de la map `mid` : (propriétaire, nom). Introuvable s'il n'est pas sur cette map.
/// Seules les IA du compte connecté sont visibles et pilotables (#376) : celle d'un autre membre est introuvable.
async fn agent_de(st: &AppState, mid: i64, aid: i64, uid: i64) -> Result<(i64, String), AppError> {
    sqlx::query_as(
        "SELECT user_id, name FROM api_tokens WHERE id = ? AND map_id = ? AND user_id = ?",
    )
    .bind(aid)
    .bind(mid)
    .bind(uid)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)
}

#[derive(serde::Deserialize)]
pub struct ModeIn {
    mode: String,
}

/// `POST /api/maps/{mid}/agents/{aid}/mode` (écran Agents de Forge, #94) : `write` (agit), `read` (lecture seule)
/// ou `off` (coupé : plus aucun outil). Par le propriétaire de l'agent ou un admin du studio.
pub async fn route_mode(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid)): Path<(i64, i64)>,
    Json(b): Json<ModeIn>,
) -> ApiResult<Value> {
    crate::billing::require_forge(&st, u.id).await?;
    let ctx = map_ctx(&st, &u, mid).await?;
    let (_, nom) = agent_de(&st, mid, aid, u.id).await?;
    let _ = &ctx;
    let (scope, quoi) = match b.mode.as_str() {
        "write" => ("write", "peut de nouveau modifier"),
        "read" => ("read", "passé en lecture seule"),
        "off" => ("off", "coupé"),
        _ => return Err(crate::error::bad("Mode inconnu : write, read ou off.")),
    };
    sqlx::query("UPDATE api_tokens SET scope = ? WHERE id = ?")
        .bind(scope)
        .bind(aid)
        .execute(&st.db)
        .await?;
    crate::access::log_activity(
        &st,
        mid,
        Some(u.id),
        "agent",
        &format!("Agent « {nom} » {quoi}"),
        "",
    )
    .await?;
    crate::access::notify(&st, mid, json!({ "t": "refresh", "what": "ai" }));
    Ok(Json(json!({ "ok": true, "scope": scope })))
}

#[derive(serde::Deserialize)]
pub struct AttribuerIn {
    number: Option<i64>,
}

/// `POST /api/maps/{mid}/agents/{aid}/assign` (#94) : un humain attribue une tâche à un agent (lui seul pourra la
/// réserver, il la voit dans next_task) ; `number` absent = l'agent n'a plus de tâche attribuée.
pub async fn route_attribuer(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, aid)): Path<(i64, i64)>,
    Json(b): Json<AttribuerIn>,
) -> ApiResult<Value> {
    crate::billing::require_forge(&st, u.id).await?;
    let ctx = map_ctx(&st, &u, mid).await?;
    ctx.can_edit()?;
    let (_, nom) = agent_de(&st, mid, aid, u.id).await?;
    let Some(number) = b.number else {
        sqlx::query("UPDATE tasks SET agent_id = NULL WHERE agent_id = ? AND map_id = ? AND status <> 'done'")
            .bind(aid)
            .bind(mid)
            .execute(&st.db)
            .await?;
        crate::access::notify(&st, mid, json!({ "t": "refresh", "what": "tasks" }));
        return Ok(Json(json!({ "ok": true })));
    };
    let (tid, status): (i64, String) =
        sqlx::query_as("SELECT id, status FROM tasks WHERE map_id = ? AND number = ?")
            .bind(mid)
            .bind(number)
            .fetch_optional(&st.db)
            .await?
            .ok_or_else(|| crate::error::bad(format!("Tâche #{number} introuvable.")))?;
    if status == "done" {
        return Err(crate::error::bad(format!(
            "La tâche #{number} est déjà faite."
        )));
    }
    // Une tâche réservée par un autre agent reste à lui : on n'arrache pas le travail en cours.
    let pris: Option<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM api_tokens WHERE task_id = ?")
            .bind(tid)
            .fetch_optional(&st.db)
            .await?;
    if let Some((pid, pnom)) = pris.filter(|p| p.0 != aid) {
        let _ = pid;
        return Err(AppError::Conflict(format!(
            "La tâche #{number} est en cours chez l'agent « {pnom} ». Attendez qu'il la finisse ou la libère."
        )));
    }
    sqlx::query("UPDATE tasks SET agent_id = ? WHERE id = ?")
        .bind(aid)
        .bind(tid)
        .execute(&st.db)
        .await?;
    sqlx::query("INSERT INTO task_events (task_id, user_id, what, via) VALUES (?, ?, ?, 'Forge')")
        .bind(tid)
        .bind(u.id)
        .bind(format!("Attribuée à l'agent « {nom} »"))
        .execute(&st.db)
        .await?;
    crate::access::notify(&st, mid, json!({ "t": "refresh", "what": "tasks" }));
    Ok(Json(
        json!({ "ok": true, "message": format!("Tâche #{number} attribuée à « {nom} ».") }),
    ))
}
