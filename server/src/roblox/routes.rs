//! Routes « Compte Roblox » (Paramètres) : fonctions activées, clé Open Cloud (enregistrer, vérifier, remplacer,
//! supprimer), expérience et places liées à une map, journal des actions Roblox et annulation.
//!
//! Toutes ces routes demandent la session de l'application (cookie) : un agent IA (jeton MCP) n'y a pas accès et ne
//! voit jamais la clé. Aucune route ne renvoie la clé.
use super::{
    coffre,
    opencloud::{Annulation, AppelInverse, Corps, Modification, OpenCloud},
    permissions::{self, comparer, lire_introspection, InfosCle},
    LienMap, PlaceLiee,
};
use crate::{
    access::map_ctx,
    auth::AuthUser,
    error::{bad, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

/// Ligne de `roblox_compte` (créée au besoin).
async fn ligne(st: &AppState) -> Result<(), AppError> {
    sqlx::query("INSERT OR IGNORE INTO roblox_compte (id) VALUES (1)")
        .execute(&st.db)
        .await?;
    Ok(())
}

/// Fonctions Roblox activées par Kl1600 (pour les issues suivantes : refuser une action d'une fonction coupée).
#[allow(dead_code)]
pub async fn fonctions_actives(st: &AppState) -> Result<Vec<String>, AppError> {
    ligne(st).await?;
    let f: String = sqlx::query_scalar("SELECT fonctions FROM roblox_compte WHERE id = 1")
        .fetch_one(&st.db)
        .await?;
    Ok(serde_json::from_str(&f).unwrap_or_default())
}

/// Expériences liées aux maps (pour vérifier que la clé les couvre).
async fn experiences(st: &AppState) -> Result<Vec<Value>, AppError> {
    let rows: Vec<(i64, String, i64, Option<String>, String)> = sqlx::query_as(
        "SELECT l.map_id, m.name, l.universe_id, l.universe_nom, l.places FROM roblox_liens l JOIN maps m ON m.id = l.map_id ORDER BY m.name",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(mid, nom, u, un, p)| {
            json!({ "map_id": mid, "map_nom": nom, "universe_id": u, "universe_nom": un,
                    "places": serde_json::from_str::<Value>(&p).unwrap_or(json!([])) })
        })
        .collect())
}

/// État de l'écran « Compte Roblox ». Ne lit pas le trousseau (pas d'invite du système à chaque affichage).
pub async fn etat(st: &AppState) -> Result<Value, AppError> {
    ligne(st).await?;
    let (fonctions, nom, proprietaire, scopes, expiration, active, expiree, verifiee, enregistree): (
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<bool>,
        Option<bool>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as("SELECT fonctions, cle_nom, proprietaire, scopes, expiration, active, expiree, verifiee_at, enregistree_at FROM roblox_compte WHERE id = 1")
        .fetch_one(&st.db)
        .await?;
    let actives: Vec<String> = serde_json::from_str(&fonctions).unwrap_or_default();
    let requises = permissions::requises(&actives);
    let exps = experiences(st).await?;
    let universes: Vec<i64> = {
        let mut u: Vec<i64> = exps
            .iter()
            .filter_map(|e| e["universe_id"].as_i64())
            .collect();
        u.sort();
        u.dedup();
        u
    };
    let cle = match enregistree {
        Some(enr) => {
            let perms: Vec<permissions::PermissionCle> = scopes
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .map(|v| lire_introspection(&json!({ "scopes": v })).permissions)
                .unwrap_or_default();
            let bilan = comparer(&requises, &perms, &universes);
            Some(json!({
                "nom": nom, "proprietaire": proprietaire, "expiration": expiration,
                "active": active, "expiree": expiree, "verifiee_at": verifiee, "enregistree_at": enr,
                "permissions": perms, "bilan": bilan,
            }))
        }
        None => None,
    };
    Ok(json!({
        "coffre": st.roblox.coffre.nom(),
        "catalogue": permissions::FONCTIONS,
        "fonctions": actives,
        "requises": requises,
        "cle": cle,
        "experiences": exps,
    }))
}

pub async fn compte(State(st): State<AppState>, _u: AuthUser) -> ApiResult<Value> {
    Ok(Json(etat(&st).await?))
}

#[derive(Deserialize)]
pub struct FonctionsIn {
    fonctions: Vec<String>,
}

pub async fn changer_fonctions(
    State(st): State<AppState>,
    _u: AuthUser,
    Json(b): Json<FonctionsIn>,
) -> ApiResult<Value> {
    let mut f: Vec<String> = vec![];
    for id in b.fonctions {
        if permissions::fonction(&id).is_none() {
            return Err(bad("Fonction Roblox inconnue."));
        }
        if !f.contains(&id) {
            f.push(id);
        }
    }
    ligne(&st).await?;
    sqlx::query("UPDATE roblox_compte SET fonctions = ? WHERE id = 1")
        .bind(serde_json::to_string(&f)?)
        .execute(&st.db)
        .await?;
    Ok(Json(etat(&st).await?))
}

/// Interroge Roblox sur la clé et garde le résultat (jamais la clé).
async fn verifier_et_noter(st: &AppState, cle: Zeroizing<String>) -> Result<InfosCle, AppError> {
    let oc = OpenCloud::avec_cle(st.http.clone(), &st.roblox.base, cle);
    let v = oc.introspecter().await?;
    let infos = lire_introspection(&v);
    ligne(st).await?;
    sqlx::query("UPDATE roblox_compte SET cle_nom = ?, proprietaire = ?, scopes = ?, expiration = ?, active = ?, expiree = ?, verifiee_at = datetime('now') WHERE id = 1")
        .bind(&infos.nom)
        .bind(infos.proprietaire)
        .bind(v["scopes"].to_string())
        .bind(&infos.expiration)
        .bind(infos.active)
        .bind(infos.expiree)
        .execute(&st.db)
        .await?;
    Ok(infos)
}

#[derive(Deserialize)]
pub struct CleIn {
    cle: String,
}

/// Enregistre (ou remplace) la clé : vérifiée par Roblox d'abord, puis rangée dans le trousseau.
pub async fn enregistrer_cle(
    State(st): State<AppState>,
    _u: AuthUser,
    Json(b): Json<CleIn>,
) -> ApiResult<Value> {
    let cle = Zeroizing::new(b.cle.trim().to_string());
    drop(Zeroizing::new(b.cle));
    let n = cle.chars().count();
    if !(16..=4096).contains(&n) || !cle.chars().all(|c| c.is_ascii_graphic()) {
        return Err(bad(
            "Ce n'est pas une clé Open Cloud : copiez-la entière depuis le Creator Hub (Open Cloud → Clés API).",
        ));
    }
    let oc = OpenCloud::avec_cle(st.http.clone(), &st.roblox.base, cle.clone());
    let v = oc.introspecter().await?;
    let infos = lire_introspection(&v);
    if !infos.active {
        return Err(bad(
            "Cette clé est désactivée sur le Creator Hub : activez-la, puis recollez-la.",
        ));
    }
    if infos.expiree {
        return Err(bad(
            "Cette clé a expiré : créez-en une nouvelle sur le Creator Hub.",
        ));
    }
    coffre::ecrire(&st.roblox.coffre, cle.clone())
        .await
        .map_err(|e| {
            bad(format!(
                "Impossible de ranger la clé dans le trousseau du système : {e}"
            ))
        })?;
    ligne(&st).await?;
    sqlx::query("UPDATE roblox_compte SET enregistree_at = datetime('now') WHERE id = 1")
        .execute(&st.db)
        .await?;
    verifier_et_noter(&st, cle).await?;
    Ok(Json(etat(&st).await?))
}

/// Vérifie de nouveau la clé enregistrée (permissions, expiration).
pub async fn verifier_cle(State(st): State<AppState>, _u: AuthUser) -> ApiResult<Value> {
    let cle = coffre::lire(&st.roblox.coffre)
        .await
        .map_err(super::ErreurRoblox::Trousseau)?
        .ok_or(super::ErreurRoblox::CleAbsente)?;
    verifier_et_noter(&st, cle).await?;
    Ok(Json(etat(&st).await?))
}

/// Supprime la clé du trousseau et ce que POP en savait (les fonctions activées restent).
pub async fn supprimer_cle(State(st): State<AppState>, _u: AuthUser) -> ApiResult<Value> {
    coffre::effacer(&st.roblox.coffre).await.map_err(|e| {
        bad(format!(
            "Impossible de retirer la clé du trousseau du système : {e}"
        ))
    })?;
    ligne(&st).await?;
    sqlx::query("UPDATE roblox_compte SET cle_nom = NULL, proprietaire = NULL, scopes = NULL, expiration = NULL, active = NULL, expiree = NULL, verifiee_at = NULL, enregistree_at = NULL WHERE id = 1")
        .execute(&st.db)
        .await?;
    Ok(Json(etat(&st).await?))
}

// ---------------------------------------------------------------------------------------------------------------
// Expérience et places liées à une map.

pub async fn lien(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(json!({ "lien": super::lien_map(&st, mid).await? })))
}

#[derive(Deserialize)]
pub struct PlaceIn {
    id: i64,
    #[serde(default)]
    principale: bool,
}

#[derive(Deserialize)]
pub struct LienIn {
    universe_id: i64,
    #[serde(default)]
    places: Vec<PlaceIn>,
}

/// Lie l'expérience et ses places à la map. Si une clé est enregistrée, leurs noms sont lus sur Roblox ; un échec
/// de lecture n'empêche pas d'enregistrer (il est rendu dans `avertissements`).
pub async fn changer_lien(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Json(b): Json<LienIn>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?.can_edit()?;
    if b.universe_id <= 0 {
        return Err(bad(
            "Identifiant d'expérience invalide (le nombre affiché dans l'adresse de l'expérience sur le Creator Hub).",
        ));
    }
    if b.places.len() > 50 || b.places.iter().any(|p| p.id <= 0) {
        return Err(bad("Identifiants de places invalides."));
    }
    let mut places: Vec<PlaceLiee> = vec![];
    for p in &b.places {
        if !places.iter().any(|x| x.id == p.id) {
            places.push(PlaceLiee {
                id: p.id,
                nom: None,
                principale: p.principale,
            });
        }
    }
    if places.iter().filter(|p| p.principale).count() > 1 {
        return Err(bad("Une seule place principale."));
    }
    if !places.is_empty() && !places.iter().any(|p| p.principale) {
        places[0].principale = true;
    }
    let mut lien = LienMap {
        universe_id: b.universe_id,
        universe_nom: None,
        places,
    };
    let mut avertissements: Vec<String> = vec![];
    match OpenCloud::ouvrir(&st).await {
        Ok(oc) => {
            match oc
                .lire(&format!("/cloud/v2/universes/{}", lien.universe_id), "")
                .await
            {
                Ok(v) => lien.universe_nom = v["displayName"].as_str().map(str::to_string),
                Err(e) => avertissements.push(e.to_string()),
            }
            for p in lien.places.iter_mut() {
                match oc
                    .lire(
                        &format!("/cloud/v2/universes/{}/places/{}", lien.universe_id, p.id),
                        "",
                    )
                    .await
                {
                    Ok(v) => p.nom = v["displayName"].as_str().map(str::to_string),
                    Err(e) => avertissements.push(e.to_string()),
                }
            }
        }
        Err(e) => avertissements.push(e.to_string()),
    }
    sqlx::query("INSERT INTO roblox_liens (map_id, universe_id, universe_nom, places) VALUES (?, ?, ?, ?) ON CONFLICT(map_id) DO UPDATE SET universe_id = excluded.universe_id, universe_nom = excluded.universe_nom, places = excluded.places, at = datetime('now')")
        .bind(mid)
        .bind(lien.universe_id)
        .bind(&lien.universe_nom)
        .bind(serde_json::to_string(&lien.places)?)
        .execute(&st.db)
        .await?;
    Ok(Json(
        json!({ "lien": lien, "avertissements": avertissements }),
    ))
}

pub async fn retirer_lien(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?.can_edit()?;
    sqlx::query("DELETE FROM roblox_liens WHERE map_id = ?")
        .bind(mid)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "lien": null })))
}

// ---------------------------------------------------------------------------------------------------------------
// Journal des actions Roblox.

#[derive(Deserialize)]
pub struct JournalQ {
    map_id: Option<i64>,
    avant: Option<i64>,
}

pub async fn journal(
    State(st): State<AppState>,
    u: AuthUser,
    Query(q): Query<JournalQ>,
) -> ApiResult<Value> {
    if let Some(mid) = q.map_id {
        map_ctx(&st, &u, mid).await?;
    }
    #[allow(clippy::type_complexity)]
    let rows: Vec<(i64, Option<i64>, String, String, String, String, String, Option<String>, String, Option<String>, Option<String>, String, Option<i64>, Option<String>, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, map_id, source, action, resume, methode, chemin, corps, permission, annulation, compense, statut, http, erreur, annule_par, at FROM roblox_actions WHERE (? IS NULL OR map_id = ?) AND (? IS NULL OR id < ?) ORDER BY id DESC LIMIT 100",
    )
    .bind(q.map_id)
    .bind(q.map_id)
    .bind(q.avant)
    .bind(q.avant)
    .fetch_all(&st.db)
    .await?;
    let lignes: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            let inverse: Option<Value> = r.9.as_deref().and_then(|s| serde_json::from_str(s).ok());
            json!({
                "id": r.0, "map_id": r.1, "source": r.2, "action": r.3, "resume": r.4, "methode": r.5,
                "chemin": r.6, "corps": r.7, "permission": r.8,
                "annulation": inverse.as_ref().map(|a| a["resume"].clone()),
                "annulable": inverse.is_some() && r.11 == "faite" && r.14.is_none(),
                "compense": r.10, "statut": r.11, "http": r.12, "erreur": r.13, "annule_par": r.14, "at": r.15,
            })
        })
        .collect();
    Ok(Json(json!({ "lignes": lignes })))
}

/// Annule une action Roblox par son appel inverse. Toujours demandé par Kl1600 dans l'application (session), jamais
/// par une IA.
pub async fn annuler(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let r: Option<(
        Option<i64>,
        String,
        Option<String>,
        Option<String>,
        Option<i64>,
    )> = sqlx::query_as(
        "SELECT map_id, statut, annulation, compense, annule_par FROM roblox_actions WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&st.db)
    .await?;
    let (map_id, statut, inverse, compense, annule_par) = r.ok_or(AppError::NotFound)?;
    if let Some(mid) = map_id {
        map_ctx(&st, &u, mid).await?.can_edit()?;
    }
    if annule_par.is_some() || statut == "annulee" {
        return Err(AppError::Conflict("Cette action est déjà annulée.".into()));
    }
    if statut != "faite" {
        return Err(AppError::Conflict(
            "Seule une action réussie peut être annulée.".into(),
        ));
    }
    let Some(inverse) = inverse.and_then(|s| serde_json::from_str::<AppelInverse>(&s).ok()) else {
        return Err(bad(format!(
            "Roblox ne permet pas de défaire cette action. Pour la compenser : {}",
            compense.unwrap_or_else(|| "rien n'est prévu.".into())
        )));
    };
    let methode = Method::from_bytes(inverse.methode.as_bytes())
        .map_err(|_| bad("Annulation illisible dans le journal."))?;
    let oc = OpenCloud::ouvrir(&st).await?;
    let fait = oc
        .modifier(
            &st,
            Modification {
                methode,
                chemin: inverse.chemin.clone(),
                corps: inverse
                    .corps
                    .clone()
                    .map(Corps::Json)
                    .unwrap_or(Corps::Aucun),
                permission: inverse.permission.clone().into(),
                action: "annulation",
                resume: inverse.resume.clone(),
                map_id,
                user_id: Some(u.id),
                source: "annulation",
                annulation: Annulation::Compense(format!("Refaire l'action n° {id} du journal.")),
                corps_sensible: false,
            },
        )
        .await?;
    sqlx::query("UPDATE roblox_actions SET statut = 'annulee', annule_par = ? WHERE id = ?")
        .bind(fait.journal)
        .bind(id)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "ok": true, "journal": fait.journal })))
}

#[cfg(test)]
mod tests {
    //! Faux serveur Open Cloud local : introspection, 403, 429 puis succès, opération longue, appel inverse.
    use super::*;
    use crate::roblox::{Roblox, BASE_ROBLOX};
    use axum::{
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, patch, post},
        Router,
    };
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const CLE: &str = "CLE-DE-TEST-0123456789abcdefghijklmnopqrstuvwxyz";

    #[derive(Default)]
    struct Faux {
        /// (méthode, chemin, x-api-key reçu, corps)
        recus: Mutex<Vec<(String, String, Option<String>, String)>>,
        essais_429: Mutex<u32>,
        lectures_op: Mutex<u32>,
    }

    async fn faux_serveur() -> (String, Arc<Faux>) {
        let f = Arc::new(Faux::default());
        let note = |f: &Arc<Faux>, m: &str, p: &str, h: &HeaderMap, b: &str| {
            f.recus.lock().unwrap().push((
                m.into(),
                p.into(),
                h.get("x-api-key").map(|v| v.to_str().unwrap().to_string()),
                b.into(),
            ));
        };
        let app = Router::new()
            .route(
                "/api-keys/v1/introspect",
                post({
                    let f = f.clone();
                    move |h: HeaderMap, b: String| async move {
                        note(&f, "POST", "/api-keys/v1/introspect", &h, &b);
                        let v: Value = serde_json::from_str(&b).unwrap_or(Value::Null);
                        if v["apiKey"] != CLE {
                            return (StatusCode::UNAUTHORIZED, Json(json!({ "code": "UNAUTHENTICATED", "message": "Invalid API Key" }))).into_response();
                        }
                        Json(json!({
                            "name": "pop-roblox", "authorizedUserId": 77, "enabled": true, "expired": false,
                            "expirationTimeUtc": null,
                            "scopes": [
                                { "name": "universe-places", "operations": ["write"], "universeIds": ["111"] },
                                { "name": "asset", "operations": ["read", "write"] }
                            ]
                        })).into_response()
                    }
                }),
            )
            .route(
                "/cloud/v2/universes/111",
                get({
                    let f = f.clone();
                    move |h: HeaderMap| async move {
                        note(&f, "GET", "/cloud/v2/universes/111", &h, "");
                        Json(json!({ "path": "universes/111", "displayName": "Mon expérience" }))
                    }
                }),
            )
            .route(
                "/interdit",
                patch(|| async {
                    (StatusCode::FORBIDDEN, Json(json!({ "code": "PERMISSION_DENIED", "message": "Insufficient scope" })))
                }),
            )
            .route(
                "/limite",
                patch({
                    let f = f.clone();
                    move |h: HeaderMap, b: String| async move {
                        note(&f, "PATCH", "/limite", &h, &b);
                        let mut n = f.essais_429.lock().unwrap();
                        *n += 1;
                        if *n <= 2 {
                            return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "0")], "").into_response();
                        }
                        Json(json!({ "valeur": "nouvelle" })).into_response()
                    }
                }),
            )
            .route(
                "/inverse",
                patch({
                    let f = f.clone();
                    move |h: HeaderMap, b: String| async move {
                        note(&f, "PATCH", "/inverse", &h, &b);
                        Json(json!({ "valeur": "ancienne" }))
                    }
                }),
            )
            .route(
                "/assets/v1/operations/op1",
                get({
                    let f = f.clone();
                    move || async move {
                        let mut n = f.lectures_op.lock().unwrap();
                        *n += 1;
                        if *n < 3 {
                            Json(json!({ "path": "operations/op1", "done": false }))
                        } else {
                            Json(json!({ "path": "operations/op1", "done": true, "response": { "assetId": "555" } }))
                        }
                    }
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (format!("http://{a}"), f)
    }

    async fn etat_de_test(base: &str, db: Option<sqlx::SqlitePool>) -> (AppState, AuthUser, i64) {
        let mut st = crate::test_state().await;
        if let Some(db) = db {
            st.db = db;
        }
        st.roblox = Arc::new(Roblox::memoire(base));
        let uid = crate::local::compte(&st).await.unwrap();
        let sid: i64 = sqlx::query_scalar("SELECT studio_id FROM memberships WHERE user_id = ?")
            .bind(uid)
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mid: i64 =
            sqlx::query_scalar("INSERT INTO maps (studio_id, name) VALUES (?, 'M') RETURNING id")
                .bind(sid)
                .fetch_one(&st.db)
                .await
                .unwrap();
        let u = AuthUser {
            id: uid,
            email: "local".into(),
            name: "Kl1600".into(),
            sid: String::new(),
        };
        (st, u, mid)
    }

    fn cle_in(c: &str) -> Json<CleIn> {
        Json(CleIn { cle: c.into() })
    }

    #[test]
    fn la_vraie_base_est_open_cloud() {
        assert_eq!(BASE_ROBLOX, "https://apis.roblox.com");
    }

    #[tokio::test]
    async fn cle_verifiee_rangee_et_permission_en_trop_signalee() {
        let (base, faux) = faux_serveur().await;
        let (st, u, mid) = etat_de_test(&base, None).await;
        // Fonction « publication » seulement : asset:read et asset:write sont en trop.
        let _ = changer_fonctions(
            State(st.clone()),
            u.clone(),
            Json(FonctionsIn {
                fonctions: vec!["publication".into(), "luau".into()],
            }),
        )
        .await
        .unwrap();
        // Une clé refusée par Roblox n'est pas rangée.
        let e = enregistrer_cle(
            State(st.clone()),
            u.clone(),
            cle_in("MAUVAISE-CLE-0123456789"),
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("refuse la clé"), "{e}");
        assert!(st.roblox.coffre.lire().unwrap().is_none());

        let Json(v) = enregistrer_cle(State(st.clone()), u.clone(), cle_in(&format!("  {CLE}\n")))
            .await
            .unwrap();
        assert_eq!(st.roblox.coffre.lire().unwrap().unwrap().as_str(), CLE);
        let b = &v["cle"]["bilan"];
        assert_eq!(b["en_trop"], json!(["asset:read", "asset:write"]));
        assert_eq!(
            b["manquantes"],
            json!(["universe.place.luau-execution-session:write"])
        );
        assert_eq!(b["ok"], json!(false));
        assert_eq!(v["cle"]["proprietaire"], json!(77));
        assert!(!v.to_string().contains(CLE), "la clé ne revient jamais");
        // L'introspection reçoit la clé dans le corps, pas en en-tête.
        let r = faux.recus.lock().unwrap().clone();
        assert!(r.iter().all(|x| x.2.is_none()));

        // Liaison de l'expérience 111 : couverte par universe-places:write.
        let _ = changer_lien(
            State(st.clone()),
            u.clone(),
            Path(mid),
            Json(LienIn {
                universe_id: 111,
                places: vec![],
            }),
        )
        .await
        .unwrap();
        let Json(l) = lien(State(st.clone()), u.clone(), Path(mid)).await.unwrap();
        assert_eq!(l["lien"]["universe_nom"], json!("Mon expérience"));
        // Cette lecture a porté la clé en en-tête.
        assert!(faux
            .recus
            .lock()
            .unwrap()
            .iter()
            .any(|x| x.1 == "/cloud/v2/universes/111" && x.2.as_deref() == Some(CLE)));
        let Json(v) = compte(State(st.clone()), u.clone()).await.unwrap();
        assert_eq!(v["cle"]["bilan"]["hors_experience"], json!([]));
        // Expérience 222 : la permission ne la couvre pas, c'est signalé.
        let Json(r) = changer_lien(
            State(st.clone()),
            u.clone(),
            Path(mid),
            Json(LienIn {
                universe_id: 222,
                places: vec![PlaceIn {
                    id: 9,
                    principale: false,
                }],
            }),
        )
        .await
        .unwrap();
        assert_eq!(r["lien"]["places"][0]["principale"], json!(true));
        assert!(!r["avertissements"].as_array().unwrap().is_empty());
        let Json(v) = compte(State(st.clone()), u.clone()).await.unwrap();
        assert_eq!(
            v["cle"]["bilan"]["hors_experience"],
            json!([["universe-places:write", 222]])
        );

        // Suppression : trousseau vidé, plus rien de la clé.
        let Json(v) = supprimer_cle(State(st.clone()), u.clone()).await.unwrap();
        assert!(v["cle"].is_null());
        assert!(st.roblox.coffre.lire().unwrap().is_none());
        let e = OpenCloud::ouvrir(&st).await.unwrap_err();
        assert_eq!(e, crate::roblox::ErreurRoblox::CleAbsente);
    }

    #[tokio::test]
    async fn permission_manquante_nommee_limite_reessayee_et_annulation() {
        let (base, faux) = faux_serveur().await;
        let (st, u, mid) = etat_de_test(&base, None).await;
        st.roblox.coffre.ecrire(CLE).unwrap();
        let oc = OpenCloud::ouvrir(&st).await.unwrap();
        assert!(!format!("{oc:?}").contains(CLE));

        // 403 : la permission est nommée, l'échec est journalisé.
        let e = oc
            .modifier(
                &st,
                Modification {
                    methode: Method::PATCH,
                    chemin: "/interdit".into(),
                    corps: Corps::Json(json!({ "a": 1 })),
                    permission: "universe.place:write".into(),
                    action: "test.interdit",
                    resume: "Essai interdit".into(),
                    map_id: Some(mid),
                    user_id: Some(u.id),
                    source: "web",
                    annulation: Annulation::Compense("Rien à faire.".into()),
                    corps_sensible: false,
                },
            )
            .await
            .unwrap_err();
        assert!(
            matches!(e, crate::roblox::ErreurRoblox::PermissionManquante { ref permission, .. } if permission == "universe.place:write")
        );
        assert!(e.to_string().contains("« universe.place:write »"));

        // 429 deux fois, puis succès : un seul appel au journal, fait.
        let fait = oc
            .modifier(
                &st,
                Modification {
                    methode: Method::PATCH,
                    chemin: "/limite".into(),
                    corps: Corps::Json(json!({ "valeur": "nouvelle" })),
                    permission: "universe-datastores.objects:update".into(),
                    action: "datastore.modifier",
                    resume: "Entrée « joueur_1 » modifiée".into(),
                    map_id: Some(mid),
                    user_id: Some(u.id),
                    source: "web",
                    annulation: Annulation::Appel(AppelInverse {
                        methode: "PATCH".into(),
                        chemin: "/inverse".into(),
                        corps: Some(json!({ "valeur": "ancienne" })),
                        permission: "universe-datastores.objects:update".into(),
                        resume: "Entrée « joueur_1 » remise à l'ancienne valeur".into(),
                    }),
                    corps_sensible: false,
                },
            )
            .await
            .unwrap();
        assert_eq!(fait.valeur["valeur"], json!("nouvelle"));
        assert_eq!(*faux.essais_429.lock().unwrap(), 3);
        let Json(j) = journal(
            State(st.clone()),
            u.clone(),
            Query(JournalQ {
                map_id: Some(mid),
                avant: None,
            }),
        )
        .await
        .unwrap();
        let l = j["lignes"].as_array().unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0]["statut"], json!("faite"));
        assert_eq!(l[0]["annulable"], json!(true));
        assert_eq!(l[1]["statut"], json!("echouee"));
        assert_eq!(l[1]["http"], json!(403));
        assert_eq!(l[1]["compense"], json!("Rien à faire."));

        // Annulation : l'appel inverse part avec la clé, l'action d'origine est marquée annulée.
        let _ = annuler(State(st.clone()), u.clone(), Path(fait.journal))
            .await
            .unwrap();
        assert!(faux
            .recus
            .lock()
            .unwrap()
            .iter()
            .any(|x| x.1 == "/inverse" && x.2.as_deref() == Some(CLE) && x.3.contains("ancienne")));
        let e = annuler(State(st.clone()), u.clone(), Path(fait.journal))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("déjà annulée"));
        // Une action sans appel inverse dit ce qui la compense.
        let id_echec = l[1]["id"].as_i64().unwrap();
        sqlx::query("UPDATE roblox_actions SET statut = 'faite' WHERE id = ?")
            .bind(id_echec)
            .execute(&st.db)
            .await
            .unwrap();
        let e = annuler(State(st.clone()), u.clone(), Path(id_echec))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("Rien à faire."));
    }

    #[tokio::test]
    async fn operation_longue_suivie() {
        let (base, _faux) = faux_serveur().await;
        let (st, _u, _mid) = etat_de_test(&base, None).await;
        st.roblox.coffre.ecrire(CLE).unwrap();
        let oc = OpenCloud::ouvrir(&st).await.unwrap();
        let ch = OpenCloud::chemin_operation("/assets/v1", "operations/op1");
        assert_eq!(ch, "/assets/v1/operations/op1");
        assert_eq!(
            OpenCloud::chemin_operation(
                "/assets/v1",
                "universes/1/places/2/instances/3/operations/x"
            ),
            "/cloud/v2/universes/1/places/2/instances/3/operations/x"
        );
        let r = oc
            .attendre_operation(&ch, "asset:read", Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(r["assetId"], json!("555"));
    }

    /// Critère de #4 : la clé n'apparaît dans aucun fichier du dossier de données ni dans le journal.
    #[tokio::test]
    async fn la_cle_n_est_dans_aucun_fichier_du_dossier_de_donnees() {
        let (base, _faux) = faux_serveur().await;
        let dossier =
            std::env::temp_dir().join(format!("pop-roblox-test-{}", crate::auth::random_token()));
        std::fs::create_dir_all(&dossier).unwrap();
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(dossier.join("pop.db"))
                    .create_if_missing(true)
                    .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
                    .foreign_keys(true),
            )
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let (st, u, mid) = etat_de_test(&base, Some(db.clone())).await;
        let _ = enregistrer_cle(State(st.clone()), u.clone(), cle_in(CLE))
            .await
            .unwrap();
        let _ = verifier_cle(State(st.clone()), u.clone()).await.unwrap();
        let oc = OpenCloud::ouvrir(&st).await.unwrap();
        // Même si un appelant glissait la clé dans un corps, le journal la masque.
        oc.modifier(
            &st,
            Modification {
                methode: Method::PATCH,
                chemin: "/inverse".into(),
                corps: Corps::Json(json!({ "x": CLE })),
                permission: "universe:write".into(),
                action: "test",
                resume: "Essai".into(),
                map_id: Some(mid),
                user_id: Some(u.id),
                source: "web",
                annulation: Annulation::Compense("Rien.".into()),
                corps_sensible: false,
            },
        )
        .await
        .unwrap();
        db.close().await;
        let mut vus = 0;
        for e in std::fs::read_dir(&dossier).unwrap().flatten() {
            let octets = std::fs::read(e.path()).unwrap();
            vus += 1;
            assert!(
                !octets.windows(CLE.len()).any(|w| w == CLE.as_bytes()),
                "clé trouvée dans {:?}",
                e.path()
            );
        }
        assert!(vus >= 1);
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
