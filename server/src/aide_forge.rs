//! États et dépannage de Forge (#300) : diagnostic de la map (UEFN fermé, serveur MCP arrêté, relais à mettre à jour,
//! compilation en échec, agent qui ne répond plus), chaque cas avec son action, et les pages d'aide de Forge que les
//! agents lisent avec l'outil MCP `forge_help`.
use crate::{access::map_ctx, auth::AuthUser, error::ApiResult, error::AppError, AppState};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

/// Pages d'aide de Forge : (identifiant, titre, texte).
pub const PAGES: &[(&str, &str, &str)] = &[
    ("uefn-ferme", "UEFN n'est pas ouvert", "Forge pilote UEFN par son serveur MCP local. Ouvrez le projet relié dans UEFN : Forge se reconnecte tout seul en quelques secondes. Si UEFN est ouvert mais que Forge dit encore « UEFN fermé », le serveur MCP d'UEFN est arrêté (voir « serveur MCP arrêté »)."),
    ("mcp-arrete", "Serveur MCP d'UEFN arrêté", "Dans UEFN : menu Outils → MCP → Start Server. Pour ne plus avoir à le faire, activez « Auto Start Server » dans les réglages du projet (Project Settings → UEFN MCP). Il faut aussi les extensions Python Editor Scripting et UEFN MCP Toolsets. Ensuite, Forge se reconnecte tout seul."),
    ("relais-a-mettre-a-jour", "Relais à mettre à jour", "Le relais de Forge (ou un ancien pop-link.exe) est plus ancien que le serveur POP : certaines actions sont refusées avec « Relais périmé ». Avec Forge : Réglages → Mises à jour → « Vérifier les mises à jour », puis relancez-le. Un ancien pop-link.exe n'est plus mis à jour : remplacez-le par POP Forge."),
    ("compilation-echec", "Compilation en échec", "Lancer et suivre → Vérification, dans Forge, liste chaque erreur de la dernière compilation avec son fichier et sa ligne. Ouvrez le fichier dans l'éditeur Verse de POP Forge ou demandez à une IA de corriger : elle lit les erreurs avec compile_verse. Une erreur « Relais périmé » ou « UEFN non connecté » n'est pas une erreur de code : voir ces pages."),
    ("agent-muet", "Un agent ne répond plus", "L'agent tient une tâche mais n'a rien appelé depuis longtemps : son IA est peut-être fermée, en attente d'une réponse ou hors connexion. Rouvrez-la, ou écrivez-lui depuis Forge → Agents → Écrire. Si elle ne revient pas, « Libérer la tâche » (sur l'alerte ou dans Forge → Agents) la rend libre avec une note de reprise ; « Couper » arrête aussi l'agent. Sans action, POP la libère seul après 2 h de silence."),
    ("liaison", "Relier une map à son projet UEFN", "Forge → Accueil : chaque map de votre compte a son bouton « Relier ». Forge propose le projet ouvert dans UEFN et ceux trouvés dans Documents ; « Parcourir… » pour un autre dossier. Une map n'est reliée qu'à un projet à la fois."),
    ("terrain", "Créer un terrain (Landscape) dans UEFN", "Un terrain donne un vrai sol (herbe, terre, gravier, goudron) que votre IA peint d'après le plan avec paint_terrain, en une action annulable. UEFN ne sait pas le créer par script : c'est à vous, une fois par projet (environ 5 minutes). 1. Dans UEFN, passez en mode Landscape (menu des modes en haut à gauche de la vue, ou Maj+2), onglet Manage → New → Create New. 2. Material : MI_Creative_Landscape_Apollo_Standard (il a 6 couches : 1 terre battue, 2 terre brune, 3 sable clair, 4 goudron, 5 herbe et terre, 6 gravier ; sans peinture, de l'herbe). 3. Taille : celle de la zone à couvrir, au centre de l'île, à la hauteur du sol (Location Z = 0). Celui testé sur GrassCutter fait 504 × 504 m : Scale 100, Number of Components 8 × 8, composants de 63 × 63 quads (Section Size 63 × 63 Quads avec 1 × 1 section par composant) ; Overall Resolution affiche alors 505 × 505. Cliquez Create. 4. Onglet Paint : sur chacune des couches Layer1 à Layer6, cliquez « + » → Weight-Blended Layer (normal) → enregistrez la fiche dans le dossier proposé. Sans ces fiches, rien n'est peignable. 5. File → Save All (sinon UEFN signale « hard references an unsaved package »). Dites ensuite à votre IA que c'est fait : uefn_status lui montre le terrain et ses couches."),
    ("blender", "Modéliser avec Blender (3D Studio)", "Votre IA modélise un objet 3D avec Blender 5.2 LTS, installé par Forge → Outils → Blender et isolé (ni Internet ni vos fichiers). Elle lit la compétence studio3d (échelle UEFN : 1 unité = 1 cm, joueur de 192 cm, grille de 512 cm ; méthode référence → blockout → détail → UV → matériaux → export ; budgets de triangles ; collisions UCX_), cherche d'abord dans la bibliothèque (search_library), part d'un exemple vérifié (get_skill « blender:caisse », « blender:barriere », « blender:rocher », « blender:arbre », « blender:mur_modulaire »), puis envoie son script avec blender_build. Forge rend le FBX, ses dimensions en cm, triangles, matériaux, avertissements et une image de 4 vues (3/4, face avec un joueur de 192 cm, côté, dessus) que l'IA regarde pour corriger. Le modèle apparaît dans Outils → 3D Studio : rien n'est importé dans UEFN sans votre accord (import_asset ou « Accepter », journalisé et annulable). Une erreur du script indique sa ligne (« script.py, ligne N »)."),
    ("abonnement", "Forge et l'abonnement", "POP Forge est gratuit pour une map, avec tous ses écrans (Agents, Plan 2D, Bibliothèque, Outils…). L'abonnement Forge Pro (24,99 €/mois) donne les maps illimitées et l'analyse du marché : Mon abonnement, dans le menu du profil de Forge (s'ouvre sur le site). Les comptes bêta gardent leur accès."),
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

/// Problèmes de la map vus par Forge, chacun avec la page d'aide et l'action proposée.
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
            "Cette map n'est pas reliée à UEFN".into(),
            "accueil",
            "Relier",
        ),
        "closed" => ajoute(
            "mcp-arrete",
            "UEFN est fermé ou son serveur MCP est arrêté".into(),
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
    let compile: Option<(String, Option<String>)> = sqlx::query_as("SELECT status, after FROM uefn_actions WHERE map_id = ? AND action = 'compile' ORDER BY id DESC LIMIT 1")
        .bind(mid)
        .fetch_optional(&st.db)
        .await?;
    if let Some((s, after)) = compile {
        let n = after
            .as_deref()
            .and_then(|a| serde_json::from_str::<Value>(a).ok())
            .and_then(|v| {
                v["diagnostics"]
                    .as_array()
                    .map(|d| d.iter().filter(|x| x["severity"] == "error").count())
            })
            .unwrap_or(0);
        if s == "failed" || n > 0 {
            ajoute(
                "compilation-echec",
                if n > 0 {
                    format!("Compilation en échec : {n} erreur(s)")
                } else {
                    "Compilation en échec".into()
                },
                "verifier",
                "Voir les erreurs",
            );
        }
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
    // L'agent en cause, pour « Libérer la tâche » dans Forge.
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
        // Terrain (#855) : l'agent trouve la page avec « terrain » ou « landscape ».
        for q in ["terrain", "créer un landscape"] {
            let r = chercher(q);
            assert_eq!(r["pages"][0]["id"], "terrain", "{q} : {r}");
            assert!(r["pages"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Weight-Blended Layer"));
        }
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
        sqlx::query("INSERT INTO uefn_actions (map_id, user_id, source, action, summary, args, status, after) VALUES (?, ?, 'mcp', 'compile', '', '{}', 'done', ?)")
            .bind(mid).bind(uid).bind(r#"{"diagnostics":[{"severity":"error","path":"a.verse","line":3,"message":"x"}]}"#).execute(&st.db).await.unwrap();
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
            c.contains(&"compilation-echec".to_string()) && c.contains(&"agent-muet".to_string()),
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
