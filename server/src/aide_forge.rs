//! États et dépannage de POP Roblox (#300) : diagnostic de la map (Roblox Studio fermé, serveur MCP de Studio
//! arrêté, relais à mettre à jour, agent qui ne répond plus), chaque cas avec son action, et les pages d'aide que les
//! agents lisent avec l'outil MCP `forge_help`. Faits Roblox vérifiés dans create.roblox.com/docs/studio/mcp (05/12/2026).
use crate::{access::map_ctx, auth::AuthUser, error::ApiResult, error::AppError, AppState};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

/// Pages d'aide de POP Roblox : (identifiant, titre, texte).
pub const PAGES: &[(&str, &str, &str)] = &[
    ("studio-ferme", "Roblox Studio n'est pas ouvert", "POP Roblox passe par le serveur MCP intégré à Roblox Studio. Ouvrez la place dans Roblox Studio (à jour), avec le serveur MCP activé (voir « Serveur MCP de Roblox Studio arrêté »). Si Studio est ouvert mais que les outils ne répondent pas, redémarrez Studio puis le client MCP."),
    ("mcp-arrete", "Serveur MCP de Roblox Studio arrêté", "Dans Roblox Studio : ouvrez Assistant, puis … → Manage MCP Servers, et activez « Enable Studio as MCP server ». Sous ce réglage, un voyant vert confirme qu'un client est connecté. Le serveur tourne en local, en stdio : c'est le client qui le lance. Si les outils n'apparaissent pas : redémarrez Roblox Studio et le client MCP, vérifiez que le chemin de la commande existe et que la configuration JSON n'a pas d'erreur (virgule ou accolade manquante)."),
    ("relais-a-mettre-a-jour", "Relais à mettre à jour", "Le relais de POP Roblox est plus ancien que le serveur POP : certaines actions sont refusées avec « Relais périmé ». Dans POP Roblox : Réglages → Mises à jour → « Vérifier les mises à jour », puis relancez-le."),
    ("erreurs-luau", "Erreurs dans les scripts Luau", "Les erreurs de Luau s'affichent dans la fenêtre Output de Roblox Studio, avec le script et la ligne. Une IA les lit avec l'outil get_console_output du serveur MCP de Studio, après un test de jeu ou une exécution de code : elle corrige, relance le test et relit la sortie. Une erreur « Relais périmé » ou « Studio non connecté » n'est pas une erreur de code : voir ces pages."),
    ("agent-muet", "Un agent ne répond plus", "L'agent tient une tâche mais n'a rien appelé depuis longtemps : son IA est peut-être fermée, en attente d'une réponse ou hors connexion. Rouvrez-la, ou écrivez-lui depuis POP Roblox → Agents → Écrire. Si elle ne revient pas, « Libérer la tâche » (sur l'alerte ou dans POP Roblox → Agents) la rend libre avec une note de reprise ; « Couper » arrête aussi l'agent. Sans action, POP la libère seul après 2 h de silence."),
    ("liaison", "Relier une map à sa place Roblox", "Côté Roblox Studio : ouvrez la place de la map (une place de test pour les essais) et activez le serveur MCP (voir « Serveur MCP de Roblox Studio arrêté »). Le serveur MCP de Studio liste les Studio ouverts avec list_roblox_studios (identifiant et PlaceId de chacun) ; avec plusieurs Studio ouverts, set_active_studio choisit celui que les outils visent."),
    ("blender", "Modéliser avec Blender (3D Studio)", "Votre IA modélise un objet 3D avec Blender 5.2 LTS, installé par POP Roblox → Outils → Blender et isolé (ni Internet ni vos fichiers). Elle lit la compétence studio3d, cherche d'abord dans la bibliothèque (search_library), part d'un exemple vérifié (get_skill « blender:caisse », « blender:barriere », « blender:rocher », « blender:arbre », « blender:mur_modulaire »), puis envoie son script avec blender_build. POP Roblox rend le FBX, ses dimensions, triangles, matériaux, avertissements et une image de 4 vues que l'IA regarde pour corriger. L'échelle et l'import dans Roblox arrivent à l'étape 4 : rien n'est importé sans votre accord. Une erreur du script indique sa ligne (« script.py, ligne N »)."),
];

/// Outil MCP `forge_help` : les pages qui contiennent la recherche (toutes si vide).
pub fn chercher(q: &str) -> Value {
    let q = crate::account::fold_str(q.trim());
    let mots: Vec<&str> = q.split_whitespace().filter(|m| m.len() > 2).collect();
    let mut p: Vec<(usize, Value)> = PAGES
        .iter()
        .map(|(id, t, x)| {
            let f = crate::account::fold_str(&format!("{t} {x}"));
            (
                mots.iter().filter(|m| f.contains(*m)).count(),
                json!({ "id": id, "title": t, "text": x }),
            )
        })
        .filter(|(n, _)| mots.is_empty() || *n > 0)
        .collect();
    p.sort_by(|a, b| b.0.cmp(&a.0));
    json!({ "pages": p.into_iter().map(|x| x.1).collect::<Vec<_>>() })
}

/// Problèmes de la map vus par POP Roblox, chacun avec la page d'aide et l'action proposée.
pub async fn diagnostic(st: &AppState, mid: i64, uid: i64) -> Result<Value, AppError> {
    let mut pb = vec![];
    let mut ajoute = |code: &str, titre: String, action: &str, label: &str| {
        let page = PAGES
            .iter()
            .find(|p| p.0 == code)
            .map(|p| p.2)
            .unwrap_or("");
        pb.push(
            json!({ "code": code, "title": titre, "help": page, "action": action, "label": label }),
        );
    };
    match st.relays.status(mid, uid) {
        "offline" => ajoute(
            "liaison",
            "Cette map n'est pas reliée à Roblox Studio".into(),
            "accueil",
            "Relier",
        ),
        "closed" => ajoute(
            "mcp-arrete",
            "Roblox Studio est fermé ou son serveur MCP est arrêté".into(),
            "reessayer",
            "Réessayer",
        ),
        _ => {}
    }
    if st.relays.stale(mid, uid) {
        ajoute(
            "relais-a-mettre-a-jour",
            "Relais à mettre à jour".into(),
            "telecharger",
            "Mettre à jour",
        );
    }
    // Réservations de plus de 2 h libérées d'abord (#670) : l'alerte ne survit pas à la libération automatique.
    crate::agents::liberer_silencieux(st).await?;
    // Seulement une tâche pas encore faite ; nommé comme la scène du studio, « <humain> Agent #id » (#656, #670).
    let muets: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT a.id, u.name, t.number FROM api_tokens a JOIN users u ON u.id = a.user_id JOIN tasks t ON t.id = a.task_id
         WHERE a.map_id = ? AND a.user_id = ? AND t.status <> 'done' AND a.scope <> 'off' AND (a.last_used IS NULL OR a.last_used < datetime('now', '-30 minutes'))",
    )
    .bind(mid)
    .bind(uid)
    .fetch_all(&st.db)
    .await?;
    for (id, owner, _) in &muets {
        ajoute(
            "agent-muet",
            format!("{owner} Agent #{id} ne répond plus depuis plus de 30 min"),
            "agents",
            "Voir l'agent",
        );
    }
    // L'agent en cause, pour « Libérer la tâche » dans POP Roblox.
    let debut = pb.len() - muets.len();
    for (p, (id, owner, number)) in pb[debut..].iter_mut().zip(&muets) {
        p["agent"] = json!({ "id": id, "owner": owner, "task": number });
    }
    Ok(json!({ "problems": pb }))
}

/// `GET /api/maps/{mid}/diagnostic`
pub async fn route(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(diagnostic(&st, mid, u.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aide_trouvee_par_les_agents() {
        let r = chercher("pourquoi Forge dit relais à mettre à jour ?");
        assert_eq!(r["pages"][0]["id"], "relais-a-mettre-a-jour", "{r}");
        assert_eq!(chercher("")["pages"].as_array().unwrap().len(), PAGES.len());
        // Roblox (étape 3) : plus de page UEFN ; le MCP de Studio et les erreurs Luau se trouvent.
        assert!(PAGES.iter().all(|p| !p.0.contains("terrain")));
        for (_, t, x) in PAGES {
            for mot in ["UEFN", "Verse", "Fortnite", "Landscape", "pop-link"] {
                assert!(!t.contains(mot) && !x.contains(mot), "{t} : {mot}");
            }
        }
        let r = chercher("serveur MCP arrêté, Manage MCP Servers");
        assert_eq!(r["pages"][0]["id"], "mcp-arrete", "{r}");
        assert!(r["pages"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Enable Studio as MCP server"));
        let r = chercher("erreur luau dans la sortie");
        assert_eq!(r["pages"][0]["id"], "erreurs-luau", "{r}");
    }

    #[test]
    fn aide_blender() {
        // #958, #959 : un agent qui cherche comment modéliser trouve la page Blender, avec la compétence et les exemples.
        for q in ["blender", "modéliser un objet 3D"] {
            let r = chercher(q);
            assert_eq!(r["pages"][0]["id"], "blender", "{q} : {r}");
        }
        let t = chercher("blender")["pages"][0]["text"].to_string();
        assert!(t.contains("studio3d") && t.contains("blender:caisse") && t.contains("4 vues"));
        assert!(t.contains("étape 4") && !t.contains("UEFN"), "{t}");
    }

    #[tokio::test]
    async fn cas_detectes() {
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
        let uid: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('a@a.fr', 'A', 'x') RETURNING id").fetch_one(&st.db).await.unwrap();
        let codes = |v: Value| {
            v["problems"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["code"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(codes(diagnostic(&st, mid, uid).await.unwrap()), ["liaison"]);
        let tid: i64 = sqlx::query_scalar(
            "INSERT INTO tasks (map_id, number, title) VALUES (?, 1, 'T') RETURNING id",
        )
        .bind(mid)
        .fetch_one(&st.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, map_id, name, token_hash, task_id, last_used) VALUES (?, ?, 'Claude', 'h', ?, datetime('now', '-1 hours'))").bind(uid).bind(mid).bind(tid).execute(&st.db).await.unwrap();
        let d = diagnostic(&st, mid, uid).await.unwrap();
        let c = codes(d.clone());
        assert!(
            !c.contains(&"compilation-echec".to_string()) && c.contains(&"agent-muet".to_string()),
            "{c:?}"
        );
        // Nommé comme la scène du studio, avec l'agent et sa tâche pour « Libérer la tâche » (#670).
        let muet = d["problems"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["code"] == "agent-muet")
            .unwrap()
            .clone();
        assert!(
            muet["title"].as_str().unwrap().starts_with("A Agent #"),
            "{muet}"
        );
        assert_eq!(muet["agent"]["task"], 1);
        // Tâche faite : plus d'alerte.
        sqlx::query("UPDATE tasks SET status = 'done' WHERE id = ?")
            .bind(tid)
            .execute(&st.db)
            .await
            .unwrap();
        assert!(!codes(diagnostic(&st, mid, uid).await.unwrap()).contains(&"agent-muet".into()));
        // Silencieux depuis plus de 2 h : la réservation est libérée, l'alerte ne revient pas.
        sqlx::query("UPDATE tasks SET status = 'doing' WHERE id = ?")
            .bind(tid)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("UPDATE api_tokens SET last_used = datetime('now', '-3 hours')")
            .execute(&st.db)
            .await
            .unwrap();
        assert!(!codes(diagnostic(&st, mid, uid).await.unwrap()).contains(&"agent-muet".into()));
    }
}
