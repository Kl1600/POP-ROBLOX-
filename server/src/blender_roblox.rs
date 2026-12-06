//! Blender → Roblox : un modèle de la galerie Blender (sur le PC, lu par le relais) est contrôlé, envoyé sur Roblox par
//! l'Assets API (modèle FBX en type `Model`, textures en type `Image`), puis inséré dans la place ouverte dans Roblox
//! Studio (action `asset_insert` du relais, journalisée et annulable : l'annulation supprime l'instance insérée).
//!
//! Limites vérifiées dans la doc de Roblox (05/12/2026) : 20 000 triangles au plus par maillage (« General
//! specifications ») ; 20 Mo par fichier envoyé (Assets API) ; textures jusqu'à 4096 × 4096 px (« Texture
//! specifications ») ; 1 stud = 28 cm (« Roblox units »). Taille d'une pièce : 2048 studs au plus par côté.
use crate::{
    access::{map_ctx, MapCtx},
    auth::AuthUser,
    error::{bad, ApiResult, AppError},
    roblox::{
        assets::{self, Envoi},
        OpenCloud,
    },
    uefn::{exec, Origin},
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Triangles au plus par maillage (MeshPart).
pub const MAX_TRIANGLES: u64 = 20_000;
/// 1 stud = 28 cm.
pub const CM_PAR_STUD: f64 = 28.0;
/// Côté maximal d'une pièce, en studs.
pub const MAX_STUDS: f64 = 2048.0;
/// Côté maximal d'une texture, en pixels.
pub const MAX_TEXTURE_PX: u64 = 4096;

/// Taille en studs dans les axes de Roblox (X, Y vers le haut, Z) d'une taille Blender en cm (X, Y, Z vers le haut).
pub fn studs(cm: &Value) -> Option<[f64; 3]> {
    let v: Vec<f64> = cm.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
    if v.len() != 3 {
        return None;
    }
    let r = |x: f64| (x / CM_PAR_STUD * 100.0).round() / 100.0;
    Some([r(v[0]), r(v[2]), r(v[1])])
}

/// Contrôle avant l'envoi. `infos` : infos de la galerie (avec `mesures`, ce que Blender a mesuré) ; rend la liste des
/// raisons du refus (vide si le modèle peut partir).
pub fn controler(
    infos: &Value,
    taille_fbx: usize,
    tailles_textures: &[(String, usize)],
) -> Vec<String> {
    let mut refus = vec![];
    if infos["fbx"].as_str().unwrap_or("").is_empty() {
        refus.push(
            "Ce modèle n'a pas de FBX : refaites-le avec blender_build (POP l'exporte).".into(),
        );
        return refus;
    }
    if taille_fbx > assets::MAX_OCTETS {
        refus.push(format!(
            "Le FBX fait {} Mo : Roblox accepte 20 Mo au plus par fichier. Simplifiez le modèle ou réduisez les textures embarquées.",
            taille_fbx.div_ceil(1 << 20)
        ));
    }
    let m = &infos["mesures"];
    match m["maillages"].as_array() {
        Some(l) if !l.is_empty() => {
            for x in l {
                let t = x["triangles"].as_u64().unwrap_or(0);
                if t > MAX_TRIANGLES {
                    refus.push(format!(
                        "« {} » a {t} triangles : Roblox refuse plus de {MAX_TRIANGLES} triangles par maillage (MeshPart). Simplifiez-le (modificateur Decimate) ou coupez-le en plusieurs objets.",
                        x["nom"].as_str().unwrap_or("?")
                    ));
                }
            }
        }
        _ => {
            let t = infos["triangles"].as_u64().unwrap_or(0);
            if t > MAX_TRIANGLES {
                refus.push(format!(
                    "{t} triangles et pas de mesure par objet (modèle fait avant POP Roblox) : refaites-le avec blender_build pour que POP vérifie la limite de {MAX_TRIANGLES} triangles par maillage."
                ));
            }
        }
    }
    if let Some(s) = studs(&m["dimensions_cm"]) {
        let plus = s.iter().cloned().fold(0.0, f64::max);
        if plus > MAX_STUDS {
            refus.push(format!(
                "Le modèle mesure {plus:.0} studs de long : une pièce Roblox fait {MAX_STUDS:.0} studs au plus par côté (1 stud = 28 cm). Réduisez-le dans Blender."
            ));
        } else if plus <= 0.0 {
            refus.push("Le modèle n'a aucune taille (aucun sommet).".into());
        }
    }
    for t in m["textures"].as_array().into_iter().flatten() {
        let px = t["taille"]
            .as_array()
            .map(|v| v.iter().filter_map(|x| x.as_u64()).max().unwrap_or(0))
            .unwrap_or(0);
        if px > MAX_TEXTURE_PX {
            refus.push(format!(
                "Texture {} : {px} px de côté, Roblox en accepte {MAX_TEXTURE_PX} au plus.",
                t["fichier"].as_str().unwrap_or("?")
            ));
        }
    }
    for (n, o) in tailles_textures {
        if *o > assets::MAX_OCTETS {
            refus.push(format!(
                "Texture {n} : {} Mo, 20 Mo au plus.",
                o.div_ceil(1 << 20)
            ));
        }
    }
    refus
}

/// Texture de couleur (à poser en `TextureID`) parmi celles du modèle : la première qui n'est pas une carte de
/// normales, de rugosité, de métal, d'occlusion, d'émission ou de relief.
pub fn texture_couleur(noms: &[String]) -> Option<&String> {
    const AUTRES: &[&str] = &[
        "normal", "rough", "rugos", "metal", "_ao", "occlu", "emiss", "height", "disp", "bump",
    ];
    noms.iter().find(|n| {
        let b = n.to_lowercase();
        !AUTRES.iter().any(|a| b.contains(a))
    })
}

#[derive(Default)]
pub struct Demande {
    pub galerie_id: String,
    pub nom: Option<String>,
    pub description: Option<String>,
}

/// Compte Roblox créateur : le propriétaire de la clé Open Cloud (lu à sa vérification).
async fn createur(st: &AppState) -> Result<i64, AppError> {
    let actives = crate::roblox::routes::fonctions_actives(st).await?;
    if !actives.iter().any(|f| f == "assets") {
        return Err(bad("La fonction « Assets (modèles, images, sons) » n'est pas activée : activez-la dans Paramètres → Compte Roblox et ajoutez asset:read et asset:write à la clé Open Cloud."));
    }
    let p: Option<i64> = sqlx::query_scalar("SELECT proprietaire FROM roblox_compte WHERE id = 1")
        .fetch_optional(&st.db)
        .await?
        .flatten();
    p.filter(|p| *p > 0).ok_or_else(|| {
        bad("Propriétaire de la clé Open Cloud inconnu : vérifiez la clé dans Paramètres → Compte Roblox.")
    })
}

/// Envoie un modèle de la galerie sur Roblox (textures puis modèle) et attend la fin du traitement.
pub async fn envoyer(
    st: &AppState,
    ctx: &MapCtx,
    source: &'static str,
    d: Demande,
) -> Result<Value, AppError> {
    ctx.can_edit()?;
    let gid = d.galerie_id.trim().to_string();
    if gid.is_empty()
        || gid.len() > 80
        || !gid.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(bad(
            "gallery_id manquant ou invalide (rendu par blender_build).",
        ));
    }
    let createur = createur(st).await?;
    if st.relays.status(ctx.map_id, ctx.user.id) == "offline" {
        return Err(bad(
            "POP Roblox n'est pas ouvert sur le PC : la galerie Blender y est gardée.",
        ));
    }
    let (infos, fbx) = crate::blender_biblio::lire(st, ctx, &gid, "fbx").await?;
    let textures: Vec<String> = infos["textures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t.as_str().map(String::from))
        .collect();
    let mut fichiers_tex = vec![];
    for t in &textures {
        let (_, data) = crate::blender_biblio::lire(st, ctx, &gid, t).await?;
        fichiers_tex.push((t.clone(), data));
    }
    let tailles: Vec<(String, usize)> = fichiers_tex
        .iter()
        .map(|(n, d)| (n.clone(), d.len()))
        .collect();
    let refus = controler(&infos, fbx.len(), &tailles);
    if !refus.is_empty() {
        return Err(bad(format!(
            "Modèle refusé avant l'envoi (rien n'est parti sur Roblox) :\n- {}",
            refus.join("\n- ")
        )));
    }
    let nom: String = d
        .nom
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| infos["nom"].as_str().unwrap_or("Modèle").to_string())
        .trim()
        .chars()
        .take(50)
        .collect();
    let description = d
        .description
        .unwrap_or_else(|| format!("{} (créé avec Blender dans POP Roblox)", nom));
    let oc = OpenCloud::ouvrir(st).await?;
    let mut ids_tex = serde_json::Map::new();
    for (t, data) in fichiers_tex {
        let c = assets::creer(
            &oc,
            st,
            Envoi {
                type_asset: "Image",
                nom: &format!("{nom} {}", t.trim_end_matches(".png")),
                description: &description,
                fichier: &t,
                type_contenu: "image/png",
                donnees: data,
                createur,
                map_id: Some(ctx.map_id),
                user_id: Some(ctx.user.id),
                source,
            },
        )
        .await?;
        ids_tex.insert(t, json!(c.asset_id));
    }
    let fichier = infos["fbx"].as_str().unwrap_or("modele.fbx").to_string();
    let c = assets::creer(
        &oc,
        st,
        Envoi {
            type_asset: "Model",
            nom: &nom,
            description: &description,
            fichier: &fichier,
            type_contenu: "model/fbx",
            donnees: fbx,
            createur,
            map_id: Some(ctx.map_id),
            user_id: Some(ctx.user.id),
            source,
        },
    )
    .await?;
    let texture = texture_couleur(&textures)
        .and_then(|t| ids_tex.get(t))
        .and_then(|v| v.as_i64())
        .map(|i| format!("rbxassetid://{i}"));
    let attendu = studs(&infos["mesures"]["dimensions_cm"]);
    sqlx::query("INSERT INTO blender_roblox (galerie_id, map_id, nom, asset_id, moderation, textures, texture, attendu, journal) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(map_id, galerie_id) DO UPDATE SET nom = excluded.nom, asset_id = excluded.asset_id, moderation = excluded.moderation, textures = excluded.textures, texture = excluded.texture, attendu = excluded.attendu, journal = excluded.journal, at = datetime('now')")
        .bind(&gid)
        .bind(ctx.map_id)
        .bind(&nom)
        .bind(c.asset_id)
        .bind(&c.moderation)
        .bind(Value::Object(ids_tex.clone()).to_string())
        .bind(&texture)
        .bind(attendu.map(|a| json!(a).to_string()))
        .bind(c.journal)
        .execute(&st.db)
        .await?;
    crate::access::notify(
        st,
        ctx.map_id,
        json!({ "t": "refresh", "what": "blender_roblox" }),
    );
    Ok(json!({
        "asset_id": c.asset_id,
        "moderation": c.moderation,
        "moderation_fr": assets::moderation_fr(&c.moderation),
        "textures": ids_tex,
        "attendu_studs": attendu,
        "journal": c.journal,
        "message": format!("Modèle envoyé sur Roblox : asset {} ({}). Mettez-le dans la place ouverte avec inserer_asset (asset_id). L'envoi est noté dans le journal Roblox ; l'annuler archive l'asset.", c.asset_id, assets::moderation_fr(&c.moderation)),
    }))
}

/// Ligne d'un modèle envoyé : (galerie_id, nom, asset_id, moderation, textures, texture, attendu, at).
type Ligne = (
    String,
    String,
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
);

fn ligne_json(l: &Ligne) -> Value {
    json!({
        "galerie_id": l.0, "nom": l.1, "asset_id": l.2, "moderation": l.3,
        "moderation_fr": assets::moderation_fr(&l.3),
        "textures": serde_json::from_str::<Value>(&l.4).unwrap_or(json!({})),
        "texture": l.5, "attendu_studs": l.6.as_deref().and_then(|a| serde_json::from_str::<Value>(a).ok()),
        "at": l.7,
    })
}

/// Colonnes de [`Ligne`].
macro_rules! colonnes {
    () => {
        "SELECT galerie_id, nom, asset_id, moderation, textures, texture, attendu, at FROM blender_roblox"
    };
}

/// Insère un asset envoyé (ou tout asset Roblox de Kl1600) dans la place ouverte dans Studio.
pub async fn inserer(st: &AppState, o: Origin<'_>, a: &Value) -> Result<Value, AppError> {
    o.ctx.can_edit()?;
    let asset_id = a["asset_id"]
        .as_i64()
        .or_else(|| a["asset_id"].as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|i| *i > 0);
    let ligne: Option<Ligne> = match (asset_id, a["gallery_id"].as_str()) {
        (Some(id), _) => {
            sqlx::query_as(concat!(
                colonnes!(),
                " WHERE map_id = ? AND asset_id = ? ORDER BY at DESC LIMIT 1"
            ))
            .bind(o.ctx.map_id)
            .bind(id)
            .fetch_optional(&st.db)
            .await?
        }
        (None, Some(g)) => {
            sqlx::query_as(concat!(colonnes!(), " WHERE map_id = ? AND galerie_id = ?"))
                .bind(o.ctx.map_id)
                .bind(g)
                .fetch_optional(&st.db)
                .await?
        }
        _ => None,
    };
    let asset_id = asset_id
        .or(ligne.as_ref().map(|l| l.2))
        .ok_or_else(|| bad("asset_id manquant (rendu par blender_vers_roblox)."))?;
    if let Some(l) = &ligne {
        if matches!(l.3.as_str(), "Rejected" | "MODERATION_STATE_REJECTED") {
            return Err(bad(format!("L'asset {asset_id} a été refusé par la modération de Roblox : il ne peut pas être inséré.")));
        }
    }
    let mut args = json!({ "asset_id": asset_id });
    for k in ["name", "folder", "location"] {
        if !a[k].is_null() {
            args[k] = a[k].clone();
        }
    }
    if let Some(l) = &ligne {
        if args["name"].is_null() {
            args["name"] = json!(l.1);
        }
        if let Some(t) = &l.5 {
            args["texture"] = json!(t);
        }
        if let Some(at) =
            l.6.as_deref()
                .and_then(|x| serde_json::from_str::<Value>(x).ok())
        {
            args["attendu"] = at;
        }
    }
    let mut r = exec(st, o, "asset_insert", args).await?;
    if r.get("message").is_none() {
        r["message"] = json!("Asset inséré dans la place (journalisé ; undo_action le retire, avec la validation d'un humain si une IA le demande). Vérifiez la taille (taille_studs) et l'aspect avec une capture (screenshot).");
    }
    // Scripts de l'instance insérée (un modèle du Creator Store peut en cacher) : à relire avant tout test.
    match r["scripts"].as_array().map(|a| a.len()) {
        Some(0) => r["scripts_message"] = json!("Aucun script dans l'instance insérée."),
        Some(n) => {
            r["scripts_message"] = json!(format!("L'instance insérée contient {n} script(s) : lisez-les (read_script avec leur path) avant de lancer un test. Un script inconnu qui appelle require(<nombre>), getfenv, loadstring ou des services réseau est suspect : prévenez votre humain et proposez de le supprimer (delete_instances)."))
        }
        None => {
            r["scripts_message"] = json!("Scripts contenus : inconnus (POP Roblox trop ancien) ; vérifiez avec list_scripts.")
        }
    }
    Ok(r)
}

/// État d'un modèle envoyé, modération relue sur Roblox si elle n'est pas finie.
pub async fn etat_de(st: &AppState, mid: i64, gid: &str) -> Result<Value, AppError> {
    let l: Option<Ligne> =
        sqlx::query_as(concat!(colonnes!(), " WHERE map_id = ? AND galerie_id = ?"))
            .bind(mid)
            .bind(gid)
            .fetch_optional(&st.db)
            .await?;
    let Some(mut l) = l else {
        return Ok(json!({ "envoye": false }));
    };
    if !matches!(
        l.3.as_str(),
        "Approved" | "Rejected" | "MODERATION_STATE_APPROVED" | "MODERATION_STATE_REJECTED"
    ) {
        if let Ok(oc) = OpenCloud::ouvrir(st).await {
            if let Ok(m) = assets::moderation(&oc, l.2).await {
                if !m.is_empty() && m != l.3 {
                    sqlx::query("UPDATE blender_roblox SET moderation = ? WHERE map_id = ? AND galerie_id = ?")
                        .bind(&m)
                        .bind(mid)
                        .bind(gid)
                        .execute(&st.db)
                        .await?;
                    l.3 = m;
                }
            }
        }
    }
    let mut v = ligne_json(&l);
    v["envoye"] = json!(true);
    Ok(v)
}

// ---------- Routes de l'écran Outils → Blender ----------

/// `GET /api/maps/{mid}/blender/roblox/{gid}` : modèle envoyé ? asset, modération.
pub async fn etat(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, gid)): Path<(i64, String)>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(etat_de(&st, mid, &gid).await?))
}

#[derive(Deserialize, Default)]
pub struct EnvoiIn {
    #[serde(default)]
    nom: Option<String>,
}

/// `POST /api/maps/{mid}/blender/roblox/{gid}` : « Envoyer sur Roblox ».
pub async fn envoyer_route(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, gid)): Path<(i64, String)>,
    Json(b): Json<EnvoiIn>,
) -> ApiResult<Value> {
    let ctx = map_ctx(&st, &u, mid).await?;
    Ok(Json(
        envoyer(
            &st,
            &ctx,
            "web",
            Demande {
                galerie_id: gid,
                nom: b.nom,
                description: None,
            },
        )
        .await?,
    ))
}

/// `POST /api/maps/{mid}/blender/roblox/{gid}/inserer` : « Mettre dans Studio ».
pub async fn inserer_route(
    State(st): State<AppState>,
    u: AuthUser,
    Path((mid, gid)): Path<(i64, String)>,
) -> ApiResult<Value> {
    let ctx = map_ctx(&st, &u, mid).await?;
    let r = inserer(
        &st,
        Origin {
            ctx: &ctx,
            source: "web",
            agent: None,
            task: None,
        },
        &json!({ "gallery_id": gid }),
    )
    .await?;
    Ok(Json(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limites_controlees() {
        let ok = json!({ "fbx": "A.fbx", "triangles": 1200, "mesures": {
            "dimensions_cm": [280.0, 140.0, 560.0],
            "maillages": [{ "nom": "A", "triangles": 1200 }],
            "textures": [{ "fichier": "T_A.png", "taille": [1024, 1024] }] } });
        assert!(controler(&ok, 1000, &[("T_A.png".into(), 10)]).is_empty());
        // Axes de Roblox (Y en haut), 1 stud = 28 cm.
        assert_eq!(
            studs(&ok["mesures"]["dimensions_cm"]),
            Some([10.0, 20.0, 5.0])
        );

        let lourd = json!({ "fbx": "A.fbx", "mesures": {
            "dimensions_cm": [100000.0, 100.0, 100.0],
            "maillages": [{ "nom": "Tronc", "triangles": 25000 }, { "nom": "Feuilles", "triangles": 3000 }],
            "textures": [{ "fichier": "T_X.png", "taille": [8192, 8192] }] } });
        let r = controler(&lourd, 21 << 20, &[("T_X.png".into(), 21 << 20)]);
        assert_eq!(r.len(), 5, "{r:?}");
        assert!(r.iter().any(|x| x.contains("« Tronc » a 25000 triangles")));
        assert!(!r.iter().any(|x| x.contains("Feuilles")));
        assert!(r.iter().any(|x| x.contains("20 Mo")));
        assert!(r.iter().any(|x| x.contains("2048 studs")));
        assert!(r.iter().any(|x| x.contains("4096")));

        // Sans FBX, ou ancien modèle sans mesures par objet et trop lourd.
        assert!(controler(&json!({ "fbx": "" }), 0, &[])[0].contains("pas de FBX"));
        let ancien = json!({ "fbx": "A.fbx", "triangles": 30000 });
        assert!(controler(&ancien, 10, &[])[0].contains("mesure par objet"));
        assert!(controler(&json!({ "fbx": "A.fbx", "triangles": 300 }), 10, &[]).is_empty());
    }

    #[test]
    fn texture_de_couleur() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            texture_couleur(&n(&["T_Bois_Normal.png", "T_Bois.png"])).map(|s| s.as_str()),
            Some("T_Bois.png")
        );
        assert_eq!(texture_couleur(&n(&["T_Roughness.png"])), None);
    }

    use axum::{
        body::Bytes,
        extract::Path as P,
        http::HeaderMap,
        routing::{get, post},
        Router,
    };
    use std::sync::{Arc, Mutex};

    /// Faux Open Cloud : création d'asset en multipart, opérations, modération, archivage.
    #[derive(Default)]
    struct Faux {
        /// (type du contenu, corps) de chaque création.
        creations: Mutex<Vec<(String, Vec<u8>)>>,
        archives: Mutex<Vec<String>>,
    }

    async fn faux_open_cloud() -> (String, Arc<Faux>) {
        let f = Arc::new(Faux::default());
        let app = Router::new()
            .route(
                "/assets/v1/assets",
                post({
                    let f = f.clone();
                    move |h: HeaderMap, b: Bytes| async move {
                        assert_eq!(h.get("x-api-key").unwrap(), "cle-de-test");
                        let ct = h.get("content-type").unwrap().to_str().unwrap().to_string();
                        let mut c = f.creations.lock().unwrap();
                        c.push((ct, b.to_vec()));
                        Json(json!({ "path": format!("operations/op{}", c.len()), "done": false }))
                    }
                }),
            )
            .route(
                "/assets/v1/operations/{op}",
                get({
                    let f = f.clone();
                    move |P(op): P<String>| async move {
                        let n: usize = op.trim_start_matches("op").parse().unwrap();
                        let image = String::from_utf8_lossy(&f.creations.lock().unwrap()[n - 1].1)
                            .contains("\"assetType\":\"Image\"");
                        let id = if image { 900 + n } else { 555 };
                        Json(json!({ "path": format!("operations/{op}"), "done": true,
                            "response": { "assetId": id.to_string(), "moderationResult": { "moderationState": "Reviewing" } } }))
                    }
                }),
            )
            .route(
                "/assets/v1/assets/{x}",
                get(|| async { Json(json!({ "assetId": "555", "moderationResult": { "moderationState": "Approved" } })) })
                    .post({
                        let f = f.clone();
                        move |P(x): P<String>| async move {
                            f.archives.lock().unwrap().push(x);
                            Json(json!({ "assetId": "555", "state": "Archived" }))
                        }
                    }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (format!("http://{a}"), f)
    }

    /// Un agent envoie un modèle de la galerie sur Roblox (requêtes multipart vers un faux Open Cloud, relais simulé
    /// qui lit la galerie), puis l'insère dans la place (relais simulé) ; l'annulation de l'insertion attend un humain ;
    /// l'annulation de l'envoi archive l'asset. Un modèle hors limites est refusé avant tout envoi.
    #[tokio::test]
    async fn envoyer_puis_inserer() {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        let (base, faux) = faux_open_cloud().await;
        let mut st = crate::test_state().await;
        st.roblox = Arc::new(crate::roblox::Roblox::memoire(&base));
        let ex = |q: &'static str| {
            let st = st.clone();
            async move { sqlx::query(q).execute(&st.db).await.unwrap() }
        };
        ex("INSERT INTO users (id, email, name, password_hash, email_verified_at) VALUES (1, 'a@a.fr', 'Kl', 'x', datetime('now'))").await;
        ex("INSERT INTO studios (id, name) VALUES (1, 'S')").await;
        ex("INSERT INTO memberships (studio_id, user_id, role) VALUES (1, 1, 'owner')").await;
        ex("INSERT INTO maps (id, studio_id, name) VALUES (7, 1, 'M')").await;
        ex("INSERT INTO uefn_state (map_id, actors) VALUES (7, '[]')").await;
        let u = AuthUser {
            id: 1,
            email: "a@a.fr".into(),
            name: "Kl".into(),
            sid: String::new(),
        };
        // Sans clé ni fonction « Assets » : message clair, rien n'est envoyé.
        let e = crate::mcp::call(
            &st,
            &u,
            7,
            "blender_vers_roblox",
            json!({ "gallery_id": "Caisse_1_ab" }),
        )
        .await
        .unwrap_err();
        assert!(format!("{e:?}").contains("Assets"), "{e:?}");
        ex("UPDATE roblox_compte SET fonctions = '[\"assets\"]', proprietaire = 77 WHERE id = 1")
            .await;
        st.roblox.coffre.ecrire("cle-de-test").unwrap();

        let mesures = |tri: u64| {
            json!({ "dimensions_cm": [56.0, 56.0, 112.0],
            "maillages": [{ "nom": "Caisse", "triangles": tri }],
            "textures": [{ "fichier": "T_Bois.png", "taille": [512, 512] }] })
        };
        let recues = crate::uefn::relais_de_test(&st, 7, 1, move |action, a| match action {
            "blender_galerie_lire" => {
                let id = a["id"].as_str().unwrap();
                let tri = if id == "Lourd_1_ab" { 30_000 } else { 400 };
                let data: &[u8] = if a["quoi"] == "fbx" {
                    b"FBX-BINAIRE"
                } else {
                    b"PNG-TEX"
                };
                Ok(
                    json!({ "infos": { "id": id, "nom": "Caisse", "fbx": "Caisse_1.fbx", "triangles": tri,
                    "textures": ["T_Bois.png"], "mesures": mesures(tri) },
                    "total": data.len(), "data": base64::engine::general_purpose::STANDARD.encode(data) }),
                )
            }
            "asset_insert" => Ok(
                json!({ "created_ids": ["pop:caisse"], "changed": [{ "id": "pop:caisse", "name": "Caisse", "type": "model", "class": "Model", "folder": "Workspace" }],
                "removed": [], "echelle": 0.28, "textures_posees": 1, "taille_studs": [2.0, 4.0, 2.0] }),
            ),
            autre => Err(format!("inattendu : {autre}")),
        });
        let _ = b64;

        // Hors limites : refusé avec la raison, rien n'est parti.
        let e = crate::mcp::call(
            &st,
            &u,
            7,
            "blender_vers_roblox",
            json!({ "gallery_id": "Lourd_1_ab" }),
        )
        .await
        .unwrap_err();
        assert!(format!("{e:?}").contains("30000 triangles"), "{e:?}");
        assert!(faux.creations.lock().unwrap().is_empty());

        // Envoi : texture (Image) puis modèle (Model), en multipart.
        let r = crate::mcp::call(
            &st,
            &u,
            7,
            "blender_vers_roblox",
            json!({ "gallery_id": "Caisse_1_ab" }),
        )
        .await
        .unwrap();
        assert_eq!(r["asset_id"], 555, "{r}");
        assert_eq!(r["moderation"], "Reviewing");
        assert_eq!(r["textures"]["T_Bois.png"], 901);
        assert_eq!(r["attendu_studs"], json!([2.0, 4.0, 2.0]));
        {
            let c = faux.creations.lock().unwrap();
            assert_eq!(c.len(), 2);
            for (ct, _) in c.iter() {
                assert!(ct.starts_with("multipart/form-data; boundary="), "{ct}");
            }
            let image = String::from_utf8_lossy(&c[0].1).to_string();
            assert!(image.contains("name=\"fileContent\"; filename=\"T_Bois.png\"\r\nContent-Type: image/png\r\n\r\nPNG-TEX\r\n"), "{image}");
            let modele = String::from_utf8_lossy(&c[1].1).to_string();
            assert!(
                modele.contains("Content-Disposition: form-data; name=\"request\"\r\n\r\n{"),
                "{modele}"
            );
            assert!(
                modele.contains("\"assetType\":\"Model\"") && modele.contains("\"userId\":\"77\"")
            );
            assert!(modele.contains(
                "filename=\"Caisse_1.fbx\"\r\nContent-Type: model/fbx\r\n\r\nFBX-BINAIRE\r\n"
            ));
            let frontiere = c[1].0.split("boundary=").nth(1).unwrap();
            assert!(modele.ends_with(&format!("--{frontiere}--\r\n")));
        }
        // Journal Roblox : l'envoi est noté, sans le contenu du fichier, avec son annulation (archiver).
        let (corps, annulation): (String, String) = sqlx::query_as(
            "SELECT corps, annulation FROM roblox_actions WHERE action = 'asset.creer' ORDER BY id DESC LIMIT 1",
        )
        .fetch_one(&st.db)
        .await
        .unwrap();
        assert!(
            corps.contains("fileContent = fichier Caisse_1.fbx (11 octets, model/fbx)"),
            "{corps}"
        );
        assert!(!corps.contains("FBX-BINAIRE"));
        assert!(annulation.contains("/assets/v1/assets/555:archive"));

        // État dans l'écran Blender : la modération relue sur Roblox.
        let v = etat_de(&st, 7, "Caisse_1_ab").await.unwrap();
        assert_eq!(
            (v["envoye"].as_bool(), v["moderation"].as_str()),
            (Some(true), Some("Approved"))
        );

        // Insertion dans la place : taille attendue et texture de couleur transmises au relais.
        let r = crate::mcp::call(
            &st,
            &u,
            7,
            "inserer_asset",
            json!({ "asset_id": 555, "location": [0, 0, 10] }),
        )
        .await
        .unwrap();
        assert_eq!(r["created_ids"], json!(["pop:caisse"]), "{r}");
        assert_eq!(r["echelle"], 0.28);
        let a = recues
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|c| c["action"] == "asset_insert")
            .cloned()
            .unwrap();
        assert_eq!(a["args"]["asset_id"], 555);
        assert_eq!(a["args"]["texture"], "rbxassetid://901");
        assert_eq!(a["args"]["attendu"], json!([2.0, 4.0, 2.0]));
        assert_eq!(a["args"]["name"], "Caisse");
        let (aid, undo): (i64, String) =
            sqlx::query_as("SELECT id, undo FROM uefn_actions WHERE action = 'asset_insert'")
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert!(
            undo.contains("actor_delete") && undo.contains("pop:caisse"),
            "{undo}"
        );
        // L'annulation demandée par l'IA retire une instance : elle attend un humain.
        let r = crate::mcp::call(&st, &u, 7, "undo_action", json!({ "id": aid }))
            .await
            .unwrap();
        assert!(r["pending_approval"].is_i64(), "{r}");

        // Annuler l'envoi (journal Roblox) archive l'asset.
        let j: i64 = sqlx::query_scalar(
            "SELECT id FROM roblox_actions WHERE action = 'asset.creer' ORDER BY id DESC LIMIT 1",
        )
        .fetch_one(&st.db)
        .await
        .unwrap();
        crate::roblox::routes::annuler(State(st.clone()), u.clone(), Path(j))
            .await
            .unwrap();
        assert_eq!(*faux.archives.lock().unwrap(), ["555:archive"]);
    }
}
