//! Roblox Open Cloud (#4) : clé API dans le trousseau du système, permissions minimales, client partagé et journal.
//!
//! Pour les autres issues : ouvrir le client avec [`OpenCloud::ouvrir`], lire avec [`OpenCloud::lire`], modifier
//! avec [`OpenCloud::modifier`] (toujours journalisé, avec une [`Annulation`]), suivre une opération longue avec
//! [`OpenCloud::attendre_operation`], et trouver l'expérience d'une map avec [`lien_map`].
pub mod assets;
pub mod coffre;
pub mod opencloud;
pub mod permissions;
pub mod routes;

#[allow(unused_imports)]
pub use opencloud::{
    preciser_annulation, Annulation, AppelInverse, Corps, ErreurRoblox, Fait, Modification,
    OpenCloud, Partie, BASE_ROBLOX,
};

use crate::{error::AppError, AppState};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Réglages Roblox du serveur : où est la clé, et l'adresse d'Open Cloud.
pub struct Roblox {
    pub coffre: Arc<dyn coffre::Coffre>,
    /// `https://apis.roblox.com`, ou un faux serveur local dans les tests.
    pub base: String,
}

impl Roblox {
    /// Réglages de l'application : trousseau du système, vrai Open Cloud.
    pub fn systeme() -> Self {
        Self {
            coffre: coffre::du_systeme(),
            base: BASE_ROBLOX.to_string(),
        }
    }

    /// Clé en mémoire, Open Cloud à l'adresse donnée (tests).
    #[allow(dead_code)]
    pub fn memoire(base: &str) -> Self {
        Self {
            coffre: Arc::new(coffre::Memoire::default()),
            base: base.to_string(),
        }
    }
}

/// Place Roblox liée à une map.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlaceLiee {
    pub id: i64,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub principale: bool,
}

/// Expérience (universe) et places liées à une map.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LienMap {
    pub universe_id: i64,
    pub universe_nom: Option<String>,
    pub places: Vec<PlaceLiee>,
}

/// Expérience et places liées à la map, s'il y en a.
pub async fn lien_map(st: &AppState, map_id: i64) -> Result<Option<LienMap>, AppError> {
    let r: Option<(i64, Option<String>, String)> = sqlx::query_as(
        "SELECT universe_id, universe_nom, places FROM roblox_liens WHERE map_id = ?",
    )
    .bind(map_id)
    .fetch_optional(&st.db)
    .await?;
    Ok(r.map(|(universe_id, universe_nom, places)| LienMap {
        universe_id,
        universe_nom,
        places: serde_json::from_str(&places).unwrap_or_default(),
    }))
}
