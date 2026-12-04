//! Appels par lot (#742) : un agent qui modifie ou supprime les acteurs un par un (un appel par id) rend le travail
//! très lent dans UEFN. Le serveur fait l'action quand même, mais joint un conseil au résultat dès le 3e appel à un
//! seul id en moins de 30 s, pour que l'agent passe ensuite tous les ids en un seul appel.

use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Outils qui prennent une liste `ids`.
const OUTILS: [&str; 3] = ["update_actors", "delete_actors", "duplicate_actors"];
const FENETRE: Duration = Duration::from_secs(30);
const SEUIL: usize = 3;

pub const CONSEIL: &str = "Vous enchaînez les appels à un seul acteur : c'est très lent dans UEFN. Passez tous les ids \
en un seul appel (ids: [\"…\", \"…\"]) ; pour supprimer, un seul delete_actors avec toute la liste (une seule \
validation humaine). list_actors donne les ids.";

/// Appels récents à un seul id, par (agent, map).
static RECENTS: Mutex<Option<HashMap<(i64, i64), VecDeque<Instant>>>> = Mutex::new(None);

/// Note l'appel de l'agent `qui` sur la map `mid` et rend le conseil s'il le faut.
pub fn noter(qui: i64, mid: i64, outil: &str, args: &Value) -> Option<&'static str> {
    noter_a(qui, mid, outil, args, Instant::now())
}

fn noter_a(
    qui: i64,
    mid: i64,
    outil: &str,
    args: &Value,
    maintenant: Instant,
) -> Option<&'static str> {
    if !OUTILS.contains(&outil) {
        return None;
    }
    let mut g = RECENTS.lock().unwrap_or_else(|e| e.into_inner());
    let carte = g.get_or_insert_with(HashMap::new);
    let file = carte.entry((qui, mid)).or_default();
    if args["ids"].as_array().map(|v| v.len()) != Some(1) {
        // Un vrai lot : on repart de zéro.
        file.clear();
        return None;
    }
    while file
        .front()
        .is_some_and(|t| maintenant.duration_since(*t) > FENETRE)
    {
        file.pop_front();
    }
    file.push_back(maintenant);
    (file.len() >= SEUIL).then_some(CONSEIL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn conseil_au_troisieme_appel_a_un_seul_id() {
        let t0 = Instant::now();
        let un = json!({ "ids": ["L.Herbe1"] });
        assert_eq!(noter_a(1, 10, "delete_actors", &un, t0), None);
        assert_eq!(
            noter_a(1, 10, "delete_actors", &un, t0 + Duration::from_secs(5)),
            None
        );
        assert_eq!(
            noter_a(1, 10, "update_actors", &un, t0 + Duration::from_secs(10)),
            Some(CONSEIL)
        );
        // Un appel avec plusieurs ids : pas de conseil, et le compte repart de zéro.
        let lot = json!({ "ids": ["L.Herbe1", "L.Herbe2"] });
        assert_eq!(
            noter_a(1, 10, "delete_actors", &lot, t0 + Duration::from_secs(11)),
            None
        );
        assert_eq!(
            noter_a(1, 10, "delete_actors", &un, t0 + Duration::from_secs(12)),
            None
        );
    }

    #[test]
    fn appels_espaces_ou_autres_outils_sans_conseil() {
        let t0 = Instant::now();
        let un = json!({ "ids": ["L.A"] });
        // Plus de 30 s entre les appels : jamais 3 dans la fenêtre.
        for i in 0..5 {
            assert_eq!(
                noter_a(
                    2,
                    10,
                    "delete_actors",
                    &un,
                    t0 + Duration::from_secs(31 * i)
                ),
                None
            );
        }
        // Autre outil : ignoré.
        for _ in 0..5 {
            assert_eq!(
                noter_a(3, 10, "get_actor", &json!({ "id": "L.A" }), t0),
                None
            );
        }
        // Agents et maps séparés.
        assert_eq!(noter_a(4, 10, "delete_actors", &un, t0), None);
        assert_eq!(noter_a(5, 10, "delete_actors", &un, t0), None);
        assert_eq!(noter_a(4, 11, "delete_actors", &un, t0), None);
    }
}
