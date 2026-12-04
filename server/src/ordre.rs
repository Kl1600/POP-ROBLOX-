//! Ordre des tâches (#731) : ce qu'une tâche attend, même indirectement, et la première tâche prenable de sa chaîne.
//! Sert à ne proposer ni donner à un agent une tâche qu'il ne peut pas finir, et à changer l'ordre en temps réel
//! (`set_task_deps`, blocage « à cause de #N ») en prévenant l'agent dont la tâche se retrouve en attente.
use crate::{access::MapCtx, error::bad, error::AppError, AppState};
use serde_json::{json, Value};

/// Ce qu'attend une tâche pas encore prenable.
#[derive(Debug, Default, PartialEq)]
pub struct Attente {
    /// Dépendances directes pas faites.
    pub attend: Vec<i64>,
    /// Tâches de la chaîne qu'on peut faire tout de suite (rien ne les attend en amont, pas bloquées).
    pub avant: Vec<i64>,
    /// Têtes de chaîne bloquées sans tâche à faire avant : il faut l'humain.
    pub bloquees: Vec<i64>,
}

fn liste(n: &[i64]) -> String {
    n.iter()
        .map(|x| format!("#{x}"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Attente {
    /// Phrase pour l'IA : ce que la tâche attend et ce qu'il faut faire d'abord.
    pub fn phrase(&self, number: i64) -> String {
        let mut s = format!("#{number} attend {}.", liste(&self.attend));
        if !self.avant.is_empty() {
            s.push_str(&format!(" Faites d'abord {}.", liste(&self.avant)));
        }
        if !self.bloquees.is_empty() {
            s.push_str(&format!(
                " {} est bloquée sans tâche à faire avant : demandez à votre humain (ask_user).",
                liste(&self.bloquees)
            ));
        }
        s
    }
}

/// `None` si toutes les dépendances de la tâche, même indirectes, sont faites.
pub async fn attente(st: &AppState, tid: i64) -> Result<Option<Attente>, AppError> {
    let attend: Vec<i64> = sqlx::query_scalar(
        "SELECT o.number FROM task_deps d JOIN tasks o ON o.id = d.depends_on WHERE d.task_id = ? AND o.status <> 'done' ORDER BY o.number",
    )
    .bind(tid)
    .fetch_all(&st.db)
    .await?;
    if attend.is_empty() {
        return Ok(None);
    }
    // Toute la chaîne en amont encore ouverte, avec pour chacune : attend-elle encore quelque chose ?
    let amont: Vec<(i64, String, i64)> = sqlx::query_as(
        "WITH RECURSIVE up(id) AS (
             SELECT d.depends_on FROM task_deps d JOIN tasks o ON o.id = d.depends_on WHERE d.task_id = ? AND o.status <> 'done'
             UNION SELECT d.depends_on FROM task_deps d JOIN up ON d.task_id = up.id JOIN tasks o ON o.id = d.depends_on WHERE o.status <> 'done')
         SELECT t.number, t.status, EXISTS (SELECT 1 FROM task_deps y JOIN tasks z ON z.id = y.depends_on WHERE y.task_id = t.id AND z.status <> 'done')
         FROM tasks t WHERE t.id IN (SELECT id FROM up) ORDER BY t.number",
    )
    .bind(tid)
    .fetch_all(&st.db)
    .await?;
    let mut a = Attente {
        attend,
        ..Default::default()
    };
    for (n, s, attend) in amont {
        if attend == 0 {
            if s == "blocked" {
                a.bloquees.push(n)
            } else {
                a.avant.push(n)
            }
        }
    }
    Ok(Some(a))
}

/// Numéros `#N` cités dans un texte (motif d'un blocage), sans doublon.
pub fn numeros_cites(texte: &str) -> Vec<i64> {
    let mut v = vec![];
    for (i, _) in texte.match_indices('#') {
        let n: String = texte[i + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = n.parse::<i64>() {
            if !v.contains(&n) {
                v.push(n)
            }
        }
    }
    v
}

/// Un retour à traiter avant la finition : bug, régression, retour de test (scénario raté).
pub fn est_retour(titre: &str, origin: Option<&str>) -> bool {
    let t = titre.trim_start().to_lowercase();
    origin == Some("scenario")
        || ["bug", "régression", "regression", "retour", "feedback"]
            .iter()
            .any(|p| t.starts_with(p))
}

/// #974 : un agent ne réorganise que le travail de son humain. Il change les dépendances d'une tâche attribuée à lui,
/// à un autre agent de son humain ou à son humain, ou d'une tâche libre créée par son humain (sans créateur connu :
/// prenable comme pour #967). Jamais celles d'une tâche tenue par l'agent d'un autre membre ou attribuée à un autre
/// membre, même s'il l'a créée.
pub async fn verifier_agent(
    st: &AppState,
    ctx: &MapCtx,
    agent: i64,
    number: i64,
) -> Result<(), AppError> {
    let r: Option<bool> = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM api_tokens a WHERE a.id = ?1 AND
            (t.agent_id IS NULL OR EXISTS (SELECT 1 FROM api_tokens o WHERE o.id = t.agent_id AND o.user_id = a.user_id))
            AND (t.assignee_id IS NULL OR t.assignee_id = a.user_id)
            AND (t.agent_id IS NOT NULL OR t.assignee_id IS NOT NULL OR COALESCE(
                  (SELECT e.user_id FROM task_events e WHERE e.task_id = t.id AND e.what = 'Tâche créée' ORDER BY e.id LIMIT 1),
                  a.user_id) = a.user_id))
         FROM tasks t WHERE t.map_id = ?2 AND t.number = ?3",
    )
    .bind(agent)
    .bind(ctx.map_id)
    .bind(number)
    .fetch_optional(&st.db)
    .await?;
    match r {
        None => Err(bad(format!("Tâche #{number} introuvable dans cette map."))),
        Some(false) => Err(bad(format!(
            "La tâche #{number} est celle d'un autre membre : un agent ne change que les dépendances des tâches de son humain ou des siennes."
        ))),
        Some(true) => Ok(()),
    }
}

/// Ajoute et retire des dépendances d'une tâche existante (#731), le note dans son historique, puis prévient
/// l'agent dont la tâche se retrouve en attente. `agent` : l'agent qui fait le changement (pas prévenu lui-même).
pub async fn changer(
    st: &AppState,
    ctx: &MapCtx,
    uid: i64,
    agent: Option<i64>,
    number: i64,
    ajout: &[i64],
    retrait: &[i64],
) -> Result<Value, AppError> {
    ctx.can_edit()?;
    let tid: i64 = sqlx::query_scalar("SELECT id FROM tasks WHERE map_id = ? AND number = ?")
        .bind(ctx.map_id)
        .bind(number)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| bad(format!("Tâche #{number} introuvable dans cette map.")))?;
    let avant: Vec<i64> = sqlx::query_scalar(
        "SELECT d.number FROM task_deps x JOIN tasks d ON d.id = x.depends_on WHERE x.task_id = ? ORDER BY d.number",
    )
    .bind(tid)
    .fetch_all(&st.db)
    .await?;
    let mut apres: Vec<i64> = avant
        .iter()
        .copied()
        .filter(|n| !retrait.contains(n))
        .collect();
    for n in ajout {
        if !apres.contains(n) {
            apres.push(*n)
        }
    }
    // Mêmes vérifications que la création (tâche inconnue, elle-même, boucle), tout ou rien.
    crate::tasks::set_deps(st, ctx.map_id, tid, &apres).await?;
    let plus: Vec<i64> = apres
        .iter()
        .copied()
        .filter(|n| !avant.contains(n))
        .collect();
    let moins: Vec<i64> = avant
        .iter()
        .copied()
        .filter(|n| !apres.contains(n))
        .collect();
    let mut quoi = vec![];
    if !plus.is_empty() {
        quoi.push(format!("attend maintenant {}", liste(&plus)))
    }
    if !moins.is_empty() {
        quoi.push(format!("n'attend plus {}", liste(&moins)))
    }
    if !quoi.is_empty() {
        sqlx::query("INSERT INTO task_events (task_id, user_id, what, via) VALUES (?, ?, ?, 'IA')")
            .bind(tid)
            .bind(uid)
            .bind(format!("Dépendances : {}", quoi.join(", ")))
            .execute(&st.db)
            .await?;
    }
    let att = attente(st, tid).await?;
    if !plus.is_empty() {
        if let Some(a) = &att {
            prevenir(st, ctx.map_id, uid, agent, tid, number, a).await?;
        }
    }
    crate::access::notify(st, ctx.map_id, json!({ "t": "refresh", "what": "tasks" }));
    let message = match (&att, quoi.is_empty()) {
        (_, true) => format!("#{number} : dépendances inchangées."),
        (Some(a), _) => format!("#{number} {}. {}", quoi.join(", "), a.phrase(number)),
        (None, _) => format!("#{number} {} : elle peut être faite.", quoi.join(", ")),
    };
    Ok(json!({ "number": number, "depends_on": apres, "message": message }))
}

/// La tâche `tid` attend maintenant d'autres tâches : l'agent qui la tient (réservée) ou à qui elle est attribuée,
/// s'il est autre que `auteur`, reçoit un message dans son fil (lu avec read_messages, signalé par next_task).
async fn prevenir(
    st: &AppState,
    mid: i64,
    uid: i64,
    auteur: Option<i64>,
    tid: i64,
    number: i64,
    a: &Attente,
) -> Result<(), AppError> {
    let agents: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM api_tokens WHERE map_id = ? AND (task_id = ? OR id = (SELECT agent_id FROM tasks WHERE id = ?))",
    )
    .bind(mid)
    .bind(tid)
    .bind(tid)
    .fetch_all(&st.db)
    .await?;
    let ensuite = if a.avant.is_empty() {
        "prenez une autre tâche avec next_task".to_string()
    } else {
        format!("prenez {} (next_task)", liste(&a.avant))
    };
    let corps = format!(
        "Priorité changée : #{number} attend maintenant {}. Mettez #{number} en pause (save_progress), puis {ensuite}.",
        liste(&a.attend)
    );
    for ag in agents.into_iter().filter(|g| Some(*g) != auteur) {
        sqlx::query(
            "INSERT INTO agent_messages (map_id, agent_id, user_id, body) VALUES (?, ?, ?, ?)",
        )
        .bind(mid)
        .bind(ag)
        .bind(uid)
        .bind(&corps)
        .execute(&st.db)
        .await?;
    }
    crate::access::notify(st, mid, json!({ "t": "refresh", "what": "messages" }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros_et_retours() {
        assert_eq!(
            numeros_cites("en attente de #44 et #43, pas #44"),
            vec![44, 43]
        );
        assert_eq!(numeros_cites("rien # ici"), Vec::<i64>::new());
        assert!(est_retour("Bug: players can no longer cut grass", None));
        assert!(est_retour("Régression de l'herbe", None));
        assert!(est_retour("Étape 2 ratée", Some("scenario")));
        assert!(!est_retour("Level design : décor du Parc", Some("ia")));
    }

    #[test]
    fn phrase_donne_la_tache_a_faire_avant() {
        let a = Attente {
            attend: vec![34],
            avant: vec![44],
            bloquees: vec![],
        };
        assert_eq!(a.phrase(35), "#35 attend #34. Faites d'abord #44.");
        let b = Attente {
            attend: vec![34],
            avant: vec![],
            bloquees: vec![34],
        };
        assert!(b.phrase(35).contains("#34 est bloquée"));
    }
}
