//! Permissions (scopes) Open Cloud demandées par chaque fonction de POP Roblox, et comparaison avec celles d'une clé
//! lues par l'introspection (`POST /api-keys/v1/introspect`).
//!
//! Sources (doc officielle create.roblox.com, vérifiée le 05/12/2026) : Places, Universes, Luau execution, Game passes,
//! Developer products, guide Assets, guide Data stores, guide Messaging, page « Manage API keys ».
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Serialize, Clone, Copy)]
pub struct Fonction {
    pub id: &'static str,
    pub nom: &'static str,
    pub explication: &'static str,
    /// Issue du dépôt qui l'utilise.
    pub issue: u32,
    pub permissions: &'static [&'static str],
}

/// Liste exacte des permissions à cocher sur le Creator Hub, par fonction.
pub const FONCTIONS: &[Fonction] = &[
    Fonction {
        id: "publication",
        nom: "Publier une place",
        explication: "Envoyer une nouvelle version d'une place (enregistrée ou publiée).",
        issue: 5,
        permissions: &["universe-places:write"],
    },
    Fonction {
        id: "places",
        nom: "Réglages des places et de l'expérience",
        explication: "Lire l'historique des versions, modifier une place ou l'expérience, redémarrer les serveurs.",
        issue: 7,
        permissions: &["universe.place:read", "universe.place:write", "universe:write"],
    },
    Fonction {
        id: "assets",
        nom: "Assets (modèles, images, sons)",
        explication: "Envoyer et mettre à jour des assets, suivre leur traitement.",
        issue: 6,
        permissions: &["asset:read", "asset:write"],
    },
    Fonction {
        id: "passes",
        nom: "Passes de jeu",
        explication: "Lister, créer et modifier les passes (un prix attend toujours votre validation).",
        issue: 8,
        permissions: &["game-pass:read", "game-pass:write"],
    },
    Fonction {
        id: "produits",
        nom: "Produits du développeur",
        explication: "Lister, créer et modifier les produits (un prix attend toujours votre validation).",
        issue: 8,
        permissions: &["developer-product:read", "developer-product:write"],
    },
    Fonction {
        id: "luau",
        nom: "Exécution de Luau (Open Cloud)",
        explication: "Lancer un script Luau sur une place publiée, lire son résultat et ses journaux.",
        issue: 9,
        permissions: &["universe.place.luau-execution-session:write"],
    },
    Fonction {
        id: "datastores",
        nom: "Lire les DataStores",
        explication: "Lister les DataStores et lire leurs entrées.",
        issue: 10,
        permissions: &[
            "universe-datastores.control:list",
            "universe-datastores.objects:list",
            "universe-datastores.objects:read",
        ],
    },
    Fonction {
        id: "datastores_ecriture",
        nom: "Modifier les DataStores",
        explication: "Modifier une entrée existante (l'ancienne valeur est gardée dans le journal).",
        issue: 10,
        permissions: &["universe-datastores.objects:update"],
    },
    Fonction {
        id: "messages",
        nom: "Messages aux serveurs",
        explication: "Envoyer un message aux serveurs en ligne (MessagingService).",
        issue: 10,
        permissions: &["universe-messaging-service:publish"],
    },
];

pub fn fonction(id: &str) -> Option<&'static Fonction> {
    FONCTIONS.iter().find(|f| f.id == id)
}

/// Permissions demandées par les fonctions activées (sans doublon, triées).
pub fn requises(fonctions: &[String]) -> BTreeSet<String> {
    fonctions
        .iter()
        .filter_map(|f| fonction(f))
        .flat_map(|f| f.permissions.iter().map(|p| p.to_string()))
        .collect()
}

/// Expériences couvertes par une permission de la clé.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", content = "ids", rename_all = "snake_case")]
pub enum Portee {
    /// La permission ne se limite pas à des expériences (ex. `asset:write`, limitée au propriétaire).
    SansExperience,
    /// Toutes les expériences (« * » sur le Creator Hub).
    Toutes,
    Experiences(Vec<i64>),
}

#[derive(Serialize, Clone, Debug)]
pub struct PermissionCle {
    /// `nom:opération`, ex. `universe-places:write`.
    pub permission: String,
    pub portee: Portee,
}

/// Résumé d'une réponse d'introspection (sans la clé, qui n'y figure pas).
#[derive(Serialize, Clone, Debug, Default)]
pub struct InfosCle {
    pub nom: String,
    pub proprietaire: Option<i64>,
    pub active: bool,
    pub expiree: bool,
    pub expiration: Option<String>,
    pub permissions: Vec<PermissionCle>,
}

fn ids(v: &Value) -> Option<Portee> {
    let a = v.as_array()?;
    if a.iter().any(|x| x.as_str() == Some("*")) {
        return Some(Portee::Toutes);
    }
    Some(Portee::Experiences(
        a.iter()
            .filter_map(|x| {
                x.as_i64()
                    .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                    .or_else(|| {
                        x.get("universeId").and_then(|u| {
                            u.as_i64()
                                .or_else(|| u.as_str().and_then(|s| s.parse().ok()))
                        })
                    })
            })
            .collect(),
    ))
}

/// Lit la réponse de `POST /api-keys/v1/introspect`.
pub fn lire_introspection(v: &Value) -> InfosCle {
    let mut permissions = vec![];
    for s in v["scopes"].as_array().into_iter().flatten() {
        let Some(nom) = s["name"].as_str() else {
            continue;
        };
        let portee = ids(&s["universeIds"])
            .or_else(|| {
                // « universeDatastores » : [{ universeId, datastoreName }] ; « * » pour toutes.
                ids(&s["universeDatastores"])
            })
            .unwrap_or(Portee::SansExperience);
        for op in s["operations"].as_array().into_iter().flatten() {
            if let Some(op) = op.as_str() {
                permissions.push(PermissionCle {
                    permission: format!("{nom}:{op}"),
                    portee: portee.clone(),
                });
            }
        }
    }
    permissions.sort_by(|a, b| a.permission.cmp(&b.permission));
    InfosCle {
        nom: v["name"].as_str().unwrap_or("").to_string(),
        proprietaire: v["authorizedUserId"]
            .as_i64()
            .or_else(|| v["authorizedUserId"].as_str().and_then(|s| s.parse().ok())),
        active: v["enabled"].as_bool().unwrap_or(false),
        expiree: v["expired"].as_bool().unwrap_or(false),
        expiration: v["expirationTimeUtc"].as_str().map(str::to_string),
        permissions,
    }
}

/// Comparaison des permissions demandées et de celles de la clé.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Bilan {
    /// Demandées par une fonction activée, absentes de la clé.
    pub manquantes: Vec<String>,
    /// Présentes sur la clé, demandées par aucune fonction activée : à retirer.
    pub en_trop: Vec<String>,
    /// Présentes, mais qui ne couvrent pas une expérience liée : (permission, expérience).
    pub hors_experience: Vec<(String, i64)>,
    /// Présentes sur toutes les expériences (« * ») alors qu'une liste suffirait.
    pub toutes_experiences: Vec<String>,
    /// Vrai si rien ne manque et rien n'est en trop.
    pub ok: bool,
}

pub fn comparer(requises: &BTreeSet<String>, cle: &[PermissionCle], experiences: &[i64]) -> Bilan {
    let presentes: BTreeSet<&str> = cle.iter().map(|p| p.permission.as_str()).collect();
    let manquantes: Vec<String> = requises
        .iter()
        .filter(|p| !presentes.contains(p.as_str()))
        .cloned()
        .collect();
    let en_trop: Vec<String> = presentes
        .iter()
        .filter(|p| !requises.contains(**p))
        .map(|p| p.to_string())
        .collect();
    let mut hors_experience = vec![];
    let mut toutes_experiences = vec![];
    for p in cle.iter().filter(|p| requises.contains(&p.permission)) {
        match &p.portee {
            Portee::SansExperience => {}
            Portee::Toutes => toutes_experiences.push(p.permission.clone()),
            Portee::Experiences(l) => {
                for u in experiences {
                    if !l.contains(u) {
                        hors_experience.push((p.permission.clone(), *u));
                    }
                }
            }
        }
    }
    toutes_experiences.dedup();
    let ok = manquantes.is_empty() && en_trop.is_empty() && hors_experience.is_empty();
    Bilan {
        manquantes,
        en_trop,
        hors_experience,
        toutes_experiences,
        ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn introspection_lue_et_permission_en_trop_signalee() {
        let v = json!({
            "name": "pop-roblox", "authorizedUserId": 42, "enabled": true, "expired": false,
            "expirationTimeUtc": "2027-06-01T00:00:00.000Z",
            "scopes": [
                { "name": "universe-places", "operations": ["write"], "universeIds": ["111"] },
                { "name": "asset", "operations": ["read", "write"] },
                { "name": "universe-datastores.objects", "operations": ["read", "list"],
                  "universeDatastores": [{ "universeId": "111", "datastoreName": "inventaire" }] }
            ]
        });
        let i = lire_introspection(&v);
        assert_eq!(i.nom, "pop-roblox");
        assert_eq!(i.proprietaire, Some(42));
        assert!(i.active && !i.expiree);
        assert_eq!(i.permissions.len(), 5);
        let r = requises(&["publication".into(), "luau".into()]);
        let b = comparer(&r, &i.permissions, &[111, 222]);
        assert_eq!(
            b.manquantes,
            vec!["universe.place.luau-execution-session:write"]
        );
        assert_eq!(
            b.en_trop,
            vec![
                "asset:read",
                "asset:write",
                "universe-datastores.objects:list",
                "universe-datastores.objects:read"
            ]
        );
        assert_eq!(
            b.hors_experience,
            vec![("universe-places:write".to_string(), 222)]
        );
        assert!(!b.ok);
    }

    #[test]
    fn cle_juste_ce_qu_il_faut() {
        let v = json!({ "name": "k", "enabled": true, "scopes": [
            { "name": "universe-places", "operations": ["write"], "universeIds": ["*"] }
        ]});
        let i = lire_introspection(&v);
        let b = comparer(&requises(&["publication".into()]), &i.permissions, &[5]);
        assert!(b.ok);
        assert_eq!(b.toutes_experiences, vec!["universe-places:write"]);
    }

    #[test]
    fn chaque_fonction_a_un_identifiant_unique() {
        let ids: BTreeSet<_> = FONCTIONS.iter().map(|f| f.id).collect();
        assert_eq!(ids.len(), FONCTIONS.len());
        for f in FONCTIONS {
            assert!(!f.permissions.is_empty());
            for p in f.permissions {
                assert!(p.contains(':'), "{p}");
            }
        }
    }
}
