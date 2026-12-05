//! Assets API d'Open Cloud : envoi d'un fichier (modèle `.fbx` en type `Model`, texture `.png` en type `Image`), suivi
//! de l'opération, état de modération.
//!
//! Doc vérifiée le 05/12/2026 (create.roblox.com, « Usage guide for assets » et référence Assets v1) :
//! - `POST /assets/v1/assets`, `multipart/form-data` : `request` (JSON : `assetType`, `displayName`, `description`,
//!   `creationContext.creator.userId`) et `fileContent` (le fichier avec son type : `model/fbx`, `image/png`) ;
//!   20 Mo au plus par appel ; permission `asset:write`.
//! - Réponse : une opération `operations/{id}`, lue par `GET /assets/v1/operations/{id}` (`asset:read`) jusqu'à
//!   `done` ; `response.assetId` et `response.moderationResult.moderationState`.
//! - Un modèle FBX devient un `Model` qui contient des `MeshPart`.
//! - Un asset envoyé ne se supprime pas : il s'archive (`POST /assets/v1/assets/{id}:archive`, `asset:write`), ce qui
//!   sert d'annulation dans le journal.
use super::opencloud::{
    preciser_annulation, Annulation, AppelInverse, Corps, ErreurRoblox, Modification, OpenCloud,
    Partie,
};
use crate::AppState;
use reqwest::Method;
use serde_json::{json, Value};
use std::time::Duration;

/// Taille maximale d'un fichier envoyé à l'Assets API (un appel = un asset de 20 Mo au plus).
pub const MAX_OCTETS: usize = 20 * 1024 * 1024;
/// Attente maximale du traitement d'un asset par Roblox.
const DELAI_OPERATION: Duration = Duration::from_secs(300);

/// Un fichier à envoyer comme asset.
pub struct Envoi<'a> {
    /// `Model` (fbx, gltf, glb, rbxm) ou `Image` (png, jpeg, bmp, tga).
    pub type_asset: &'static str,
    pub nom: &'a str,
    pub description: &'a str,
    pub fichier: &'a str,
    /// `model/fbx`, `image/png`…
    pub type_contenu: &'static str,
    pub donnees: Vec<u8>,
    /// Compte Roblox créateur (propriétaire de la clé).
    pub createur: i64,
    pub map_id: Option<i64>,
    pub user_id: Option<i64>,
    /// `web` ou `mcp`.
    pub source: &'static str,
}

/// Un asset créé.
#[derive(Debug, Clone, PartialEq)]
pub struct Cree {
    pub asset_id: i64,
    /// `moderationResult.moderationState` (ex. `Approved`, `Reviewing`, `Rejected`), vide si Roblox ne le dit pas.
    pub moderation: String,
    pub journal: i64,
}

/// Identifiant rendu par Roblox (texte ou nombre).
fn id_de(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|i| *i > 0)
}

/// Phrase française d'un état de modération de Roblox.
pub fn moderation_fr(etat: &str) -> String {
    match etat {
        "Approved" | "MODERATION_STATE_APPROVED" => "acceptée par la modération".into(),
        "Reviewing" | "MODERATION_STATE_REVIEWING" => "en cours d'examen par la modération".into(),
        "Rejected" | "MODERATION_STATE_REJECTED" => "refusée par la modération".into(),
        "" => "état de modération inconnu".into(),
        e => format!("modération : {e}"),
    }
}

/// Envoie un fichier à l'Assets API, attend la fin du traitement et rend l'asset créé. L'appel est journalisé ;
/// son annulation (archiver l'asset) est notée dès que l'identifiant est connu.
pub async fn creer(oc: &OpenCloud, st: &AppState, e: Envoi<'_>) -> Result<Cree, ErreurRoblox> {
    if e.donnees.len() > MAX_OCTETS {
        return Err(ErreurRoblox::Refus {
            http: 413,
            message: format!(
                "{} fait {} Mo : l'Assets API accepte 20 Mo au plus par fichier.",
                e.fichier,
                e.donnees.len().div_ceil(1024 * 1024)
            ),
        });
    }
    let request = json!({
        "assetType": e.type_asset,
        "displayName": e.nom.chars().take(50).collect::<String>(),
        "description": e.description.chars().take(1000).collect::<String>(),
        "creationContext": { "creator": { "userId": e.createur.to_string() } },
    });
    let quoi = if e.type_asset == "Image" {
        "texture"
    } else {
        "modèle"
    };
    let fait = oc
        .modifier(
            st,
            Modification {
                methode: Method::POST,
                chemin: "/assets/v1/assets".into(),
                corps: Corps::Multipart(vec![
                    Partie::texte("request", request.to_string()),
                    Partie::fichier("fileContent", e.fichier, e.type_contenu, e.donnees),
                ]),
                permission: "asset:write".into(),
                action: "asset.creer",
                resume: format!("Envoi du {quoi} « {} » ({}) sur Roblox", e.nom, e.fichier),
                map_id: e.map_id,
                user_id: e.user_id,
                source: e.source,
                annulation: Annulation::Compense(
                    "Archiver l'asset sur le Creator Hub (Roblox ne supprime pas un asset envoyé)."
                        .into(),
                ),
                corps_sensible: false,
            },
        )
        .await?;
    let v = &fait.valeur;
    let reponse = if v["done"].as_bool() == Some(true) && v["response"].is_object() {
        v["response"].clone()
    } else if let Some(p) = v["path"].as_str().or(v["operationId"].as_str()) {
        let p = if p.starts_with("operations/") {
            p.to_string()
        } else {
            format!("operations/{p}")
        };
        oc.attendre_operation(
            &OpenCloud::chemin_operation("/assets/v1", &p),
            "asset:read",
            DELAI_OPERATION,
        )
        .await?
    } else {
        return Err(ErreurRoblox::Operation(format!(
            "réponse inattendue de l'Assets API : {}",
            v.to_string().chars().take(300).collect::<String>()
        )));
    };
    let asset_id = id_de(&reponse["assetId"]).ok_or_else(|| {
        ErreurRoblox::Operation(format!(
            "Roblox n'a pas rendu d'identifiant d'asset : {}",
            reponse.to_string().chars().take(300).collect::<String>()
        ))
    })?;
    let _ = preciser_annulation(
        st,
        fait.journal,
        &Annulation::Appel(AppelInverse {
            methode: "POST".into(),
            chemin: format!("/assets/v1/assets/{asset_id}:archive"),
            corps: None,
            permission: "asset:write".into(),
            resume: format!("Asset {asset_id} (« {} ») archivé sur Roblox", e.nom),
        }),
    )
    .await;
    let _ = sqlx::query("UPDATE roblox_actions SET resume = resume || ? WHERE id = ?")
        .bind(format!(" : asset {asset_id}"))
        .bind(fait.journal)
        .execute(&st.db)
        .await;
    Ok(Cree {
        asset_id,
        moderation: reponse["moderationResult"]["moderationState"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        journal: fait.journal,
    })
}

/// État de modération actuel d'un asset (`GET /assets/v1/assets/{id}`).
pub async fn moderation(oc: &OpenCloud, asset_id: i64) -> Result<String, ErreurRoblox> {
    let v = oc
        .lire(
            &format!("/assets/v1/assets/{asset_id}?readMask=moderationResult"),
            "asset:read",
        )
        .await?;
    Ok(v["moderationResult"]["moderationState"]
        .as_str()
        .unwrap_or("")
        .to_string())
}
