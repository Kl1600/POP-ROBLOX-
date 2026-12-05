//! Bibliothèque d'assets (#91) : FBX, images et sons de l'équipe POP et des studios, à ajouter aux projets UEFN.
//! Les fichiers vont dans un stockage objet compatible S3 (Cloudflare R2). Envoi par POP (#779) : Forge envoie chaque
//! fichier en morceaux de 8 Mo au plus ; POP les met bout à bout dans un fichier temporaire, vérifie la taille, puis le
//! dépose dans le stockage et efface le temporaire (l'envoi direct au stockage depuis Forge était refusé). Un asset est
//! un fichier ou un dossier (fichiers gardés avec leur chemin relatif, table `asset_files`), avec un titre.
//! Lecture par lien signé de 5 minutes. Les clés du stockage restent sur le serveur (variables d'environnement).
//!
//! Variables : `POP_S3_ENDPOINT` (ex. https://<compte>.r2.cloudflarestorage.com), `POP_S3_BUCKET`, `POP_S3_REGION`
//! (auto pour R2), `POP_S3_KEY_ID`, `POP_S3_SECRET`, `POP_ASSET_MAX_MB` (par fichier, 200 par défaut),
//! `POP_ASSET_STUDIO_MB` (par studio, 2000 par défaut).
use crate::{
    access::{studio_role, Role},
    auth::{random_token, AuthUser},
    error::{bad, check_len, ApiResult, AppError},
    s3::S3,
    AppState,
};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Visibilités d'un asset (#382).

pub const TYPES: &[&str] = &[
    "fbx", "obj", "png", "jpg", "jpeg", "tga", "wav", "ogg", "mp3",
];
/// Fichiers acceptés seulement dans un dossier, à côté d'un mesh : matériaux d'un OBJ, glTF (#804). Gardés dans le
/// stockage ; le relais n'importe dans UEFN que les `TYPES`.
const COMPAGNONS: &[&str] = &["mtl", "glb", "gltf", "bin"];
/// Taille d'un morceau d'envoi (#779) : sous la limite globale des requêtes (16 Mo).
pub const MORCEAU_MAX: usize = 8 * 1024 * 1024;
/// Fichiers d'un asset en dossier, au plus.
const FICHIERS_MAX: usize = 200;

fn ext(chemin: &str) -> String {
    let nom = chemin.rsplit('/').next().unwrap_or(chemin);
    if nom.contains('.') {
        nom.rsplit('.').next().unwrap_or("").to_lowercase()
    } else {
        String::new()
    }
}

/// Chemin relatif propre (« Arbre/textures/ecorce.png ») ou `None` : pas de « .. », de fichier caché ni de
/// caractère spécial.
fn chemin_propre(p: &str) -> Option<String> {
    let parts: Vec<String> = p
        .split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != ".")
        .map(|c| {
            let propre = c
                .trim()
                .chars()
                .filter(|c| c.is_alphanumeric() || "._- ".contains(*c))
                .collect::<String>();
            // Nom fait seulement de symboles (« 【】 », « (1) ») : « _ » plutôt qu'un refus (#804).
            if propre.trim().is_empty() && !c.trim().is_empty() {
                "_".to_string()
            } else {
                propre.trim().to_string()
            }
        })
        .collect();
    if parts.is_empty()
        || parts.len() > 8
        || parts.iter().any(|c| c.is_empty() || c.starts_with('.'))
    {
        return None;
    }
    let s = parts.join("/");
    (s.len() <= 300).then_some(s)
}

fn dossier_tmp() -> std::path::PathBuf {
    let d = std::env::temp_dir().join("pop-assets");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Clé du fichier principal d'un asset : le mesh d'un dossier (sinon son premier fichier), ou le fichier d'un ancien
/// asset (`object_key`).
async fn cle_principale(st: &AppState, id: i64, defaut: String) -> Result<String, AppError> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT path, object_key FROM asset_files WHERE asset_id = ? ORDER BY n")
            .bind(id)
            .fetch_all(&st.db)
            .await?;
    Ok(rows
        .iter()
        .find(|r| matches!(ext(&r.0).as_str(), "fbx" | "obj"))
        .or(rows.first())
        .map(|r| r.1.clone())
        .unwrap_or(defaut))
}

/// Assets lisibles par les IA d'un studio dont le titre ou le nom contient `q` (#779) : `search_library` les montre
/// avec leur `asset_id`, à importer avec `import_asset` avant de créer un modèle neuf.
pub async fn chercher(st: &AppState, studio_id: i64, q: &str) -> Result<Vec<Value>, AppError> {
    let texte = format!("%{}%", q.trim().to_lowercase());
    // Description (#955) : mots-clés d'un modèle Blender publié depuis Forge.
    let rows: Vec<(i64, String, String, String, i64, i64, String)> = sqlx::query_as(
        "SELECT a.id, a.title, a.name, a.kind, a.size, (SELECT COUNT(*) FROM asset_files f WHERE f.asset_id = a.id), a.description FROM assets a
         WHERE a.status = 'ready' AND (a.visibility = 'public' OR a.studio_id IS NULL OR (a.studio_id = ? AND a.visibility = 'studio'))
           AND (lower(a.title) LIKE ? OR lower(a.name) LIKE ? OR lower(a.description) LIKE ?) ORDER BY a.id DESC LIMIT 50",
    )
    .bind(studio_id)
    .bind(&texte)
    .bind(&texte)
    .bind(&texte)
    .fetch_all(&st.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| json!({ "type": "asset", "asset_id": r.0, "title": r.1, "name": r.2, "kind": r.3, "size": r.4, "files": r.5.max(1), "description": r.6 }))
        .collect())
}

fn s3() -> Result<S3, AppError> {
    crate::s3::requis("assets")
}

fn mo(var: &str, defaut: i64) -> i64 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(defaut)
        * 1024
        * 1024
}

async fn est_admin(st: &AppState, u: &AuthUser) -> Result<bool, AppError> {
    Ok(
        sqlx::query_scalar::<_, i64>("SELECT is_admin FROM users WHERE id = ?")
            .bind(u.id)
            .fetch_one(&st.db)
            .await?
            == 1,
    )
}

/// Assets visibles par un studio : les siens et ceux de l'équipe POP.
pub async fn list(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    studio_role(&st, &u, sid).await?;
    let rows: Vec<(i64, Option<i64>, String, String, i64, String, String, String, i64)> = sqlx::query_as(
        "SELECT a.id, a.studio_id, a.name, a.kind, a.size, a.origin, a.title, a.created_at, (SELECT COUNT(*) FROM asset_files f WHERE f.asset_id = a.id) FROM assets a
         WHERE a.status = 'ready' AND ((a.studio_id = ? AND a.visibility <> 'private') OR a.studio_id IS NULL) ORDER BY a.origin, a.name",
    )
    .bind(sid)
    .fetch_all(&st.db)
    .await?;
    let utilise: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(size), 0) FROM assets WHERE studio_id = ? AND (status = 'ready' OR created_at > datetime('now', '-1 day'))")
            .bind(sid)
            .fetch_one(&st.db)
            .await?;
    Ok(Json(json!({
        "assets": rows.into_iter().map(|r| json!({ "id": r.0, "pop": r.1.is_none(), "name": r.2, "kind": r.3, "size": r.4, "origin": r.5, "title": r.6, "created_at": r.7, "files": r.8.max(1) })).collect::<Vec<_>>(),
        "quota": { "utilise": utilise, "max_studio": mo("POP_ASSET_STUDIO_MB", 2000), "max_fichier": mo("POP_ASSET_MAX_MB", 200), "morceau": MORCEAU_MAX },
        "configure": S3::from_env().is_some(),
    })))
}

#[derive(Deserialize)]
pub struct FichierIn {
    path: String,
    size: i64,
}

#[derive(Deserialize)]
pub struct NewAsset {
    /// Titre donné par la personne (#779), obligatoire.
    #[serde(default)]
    title: String,
    /// Asset d'un seul fichier : son nom et sa taille.
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: i64,
    /// Asset en dossier (#779) : ses fichiers, avec leur chemin relatif.
    #[serde(default)]
    files: Vec<FichierIn>,
    /// Déclaration de droits, obligatoire (ex. « Créé par notre équipe »).
    rights: String,
    /// true : asset de l'équipe POP, visible par tous (administrateurs du serveur seulement).
    #[serde(default)]
    pop: bool,
    /// Ancien choix de visibilité (#382) : seul « public » est accepté (décision du 27/11, #462).
    visibility: Option<String>,
    /// L'auteur confirme avoir le droit de partager ce fichier publiquement (tout asset est public, #462).
    #[serde(default)]
    partage_public: bool,
}

/// Prépare l'envoi : contrôles (type, taille, quota, droits), fiche « en cours », lien signé d'envoi (PUT, 15 min).
pub async fn create(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
    Json(b): Json<NewAsset>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Member {
        return Err(AppError::Forbidden);
    }
    if b.pop && !est_admin(&st, &u).await? {
        return Err(AppError::Forbidden);
    }
    // Tout asset est public (décision du 27/11, #462).
    if b.visibility.as_deref().is_some_and(|v| v != "public") {
        return Err(bad("Tout asset est public dans POP : on ne peut plus en garder un privé ou réservé au studio."));
    }
    if !b.pop && !b.partage_public {
        return Err(bad("Tout asset est public dans POP : confirmez que vous avez le droit de partager ce fichier avec tous les utilisateurs (créé par vous, ou licence libre). Sinon, ne l'envoyez pas."));
    }
    let vis = "public".to_string();
    check_len("Titre", &b.title, 1, 120)?;
    check_len("Déclaration de droits", &b.rights, 3, 300)?;
    let dossier = !b.files.is_empty();
    let bruts: Vec<(String, i64)> = if dossier {
        b.files.iter().map(|f| (f.path.clone(), f.size)).collect()
    } else {
        vec![(b.name.clone(), b.size)]
    };
    let max = mo("POP_ASSET_MAX_MB", 200);
    let mut fichiers: Vec<(String, i64)> = vec![];
    // Dossier (#804) : un fichier inconnu ou refusé (licence .txt, .blend, .uasset, Thumbs.db, nom illisible, trop
    // gros, en double) est ignoré, avec sa raison, au lieu de faire échouer tout l'asset.
    let mut ignores: Vec<String> = vec![];
    for (p, size) in bruts {
        let Some(mut propre) = chemin_propre(&p) else {
            if dossier {
                ignores.push(format!(
                    "{p} (chemin trop long ou trop profond, caché ou illisible)"
                ));
                continue;
            }
            return Err(bad(format!("Nom de fichier invalide : « {p} ».")));
        };
        if !dossier {
            propre = propre.rsplit('/').next().unwrap_or(&propre).to_string();
        }
        let e = ext(&propre);
        if !(TYPES.contains(&e.as_str()) || dossier && COMPAGNONS.contains(&e.as_str())) {
            if dossier {
                ignores.push(format!("{propre} (type non accepté)"));
                continue;
            }
            return Err(bad(format!(
                "Type de fichier non accepté ({propre}). Types : {}.",
                TYPES.join(", ")
            )));
        }
        if size <= 0 || size > max {
            if dossier {
                ignores.push(format!(
                    "{propre} ({})",
                    if size <= 0 {
                        "fichier vide".to_string()
                    } else {
                        format!("plus de {} Mo", max / 1024 / 1024)
                    }
                ));
                continue;
            }
            return Err(bad(format!(
                "Fichier trop gros ({propre}) : {} Mo au plus.",
                max / 1024 / 1024
            )));
        }
        if fichiers.iter().any(|f| f.0 == propre) {
            ignores.push(format!("{propre} (en double)"));
            continue;
        }
        fichiers.push((propre, size));
    }
    if !fichiers.iter().any(|f| TYPES.contains(&ext(&f.0).as_str())) {
        let detail = if ignores.is_empty() {
            String::new()
        } else {
            format!(
                " Ignorés : {}{}.",
                ignores
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                if ignores.len() > 5 { ", …" } else { "" }
            )
        };
        return Err(bad(format!(
            "Aucun fichier importable dans ce dossier (il faut au moins un {}).{detail}",
            TYPES.join(", ")
        )));
    }
    if fichiers.len() > FICHIERS_MAX {
        return Err(bad(format!(
            "Trop de fichiers dans ce dossier ({}) : {FICHIERS_MAX} au plus par asset. Si chaque sous-dossier est un asset, choisissez le dossier parent : POP fera un asset par sous-dossier.",
            fichiers.len()
        )));
    }
    let total: i64 = fichiers.iter().map(|f| f.1).sum();
    if !b.pop {
        let utilise: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(size), 0) FROM assets WHERE studio_id = ? AND (status = 'ready' OR created_at > datetime('now', '-1 day'))")
                .bind(sid)
                .fetch_one(&st.db)
                .await?;
        let quota = mo("POP_ASSET_STUDIO_MB", 2000);
        if utilise + total > quota {
            return Err(bad(format!(
                "Espace du studio plein : {} Mo sur {} Mo. Supprimez des assets ou demandez plus d’espace.",
                utilise / 1024 / 1024,
                quota / 1024 / 1024
            )));
        }
    }
    s3()?;
    let principal = fichiers
        .iter()
        .find(|f| matches!(ext(&f.0).as_str(), "fbx" | "obj"))
        .unwrap_or(&fichiers[0]);
    let kind = ext(&principal.0);
    // Nom : celui du fichier, ou le dossier commun des fichiers d'un dossier.
    let premier = |p: &str| p.split('/').next().unwrap_or("").to_string();
    let nom = if !dossier {
        fichiers[0].0.clone()
    } else if fichiers
        .iter()
        .all(|f| f.0.contains('/') && premier(&f.0) == premier(&fichiers[0].0))
    {
        premier(&fichiers[0].0)
    } else {
        b.title.trim().to_string()
    };
    let prefixe = format!(
        "{}/{}/",
        if b.pop {
            "pop".to_string()
        } else {
            format!("studios/{sid}")
        },
        &random_token()[..20],
    );
    let cle = |p: &str| format!("{prefixe}{}", p.replace(' ', "_"));
    let key = if dossier {
        prefixe.clone()
    } else {
        cle(&fichiers[0].0)
    };
    let mut tx = st.db.begin().await?;
    let id: i64 = sqlx::query_scalar("INSERT INTO assets (studio_id, name, kind, size, object_key, origin, rights, author_id, visibility, title) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(if b.pop { None } else { Some(sid) }).bind(&nom).bind(&kind).bind(total).bind(&key)
        .bind(if b.pop { "pop" } else { "studio" }).bind(b.rights.trim()).bind(u.id).bind(if b.pop { "public" } else { vis.as_str() })
        .bind(b.title.trim())
        .fetch_one(&mut *tx).await?;
    for (n, (p, size)) in fichiers.iter().enumerate() {
        sqlx::query(
            "INSERT INTO asset_files (asset_id, n, path, object_key, size) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(n as i64)
        .bind(p)
        .bind(if dossier { cle(p) } else { key.clone() })
        .bind(size)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({
        "id": id,
        "files": fichiers.iter().enumerate().map(|(n, f)| json!({ "n": n, "path": f.0, "size": f.1 })).collect::<Vec<_>>(),
        "morceau": MORCEAU_MAX,
        "ignores": ignores,
    })))
}

#[derive(Deserialize)]
pub struct MorceauQ {
    #[serde(default)]
    offset: i64,
}

/// `PUT /api/assets/{id}/files/{n}?offset=…` (#779) : un morceau (8 Mo au plus) du fichier `n`, à la suite des
/// précédents. Fichier complet : POP le dépose dans le stockage.
pub async fn morceau(
    State(st): State<AppState>,
    u: AuthUser,
    Path((id, n)): Path<(i64, i64)>,
    Query(q): Query<MorceauQ>,
    body: Bytes,
) -> ApiResult<Value> {
    recevoir(&st, &u, id, n, q.offset, &body, &s3()?)
        .await
        .map(Json)
}

async fn recevoir(
    st: &AppState,
    u: &AuthUser,
    id: i64,
    n: i64,
    offset: i64,
    body: &[u8],
    s3: &S3,
) -> Result<Value, AppError> {
    let (_, _, _, status, _) = fiche(st, u, id, Role::Member).await?;
    if status != "pending" {
        return Err(bad("Cet asset est déjà publié."));
    }
    let (key, size, recu): (String, i64, i64) = sqlx::query_as(
        "SELECT object_key, size, recu FROM asset_files WHERE asset_id = ? AND n = ?",
    )
    .bind(id)
    .bind(n)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)?;
    if body.is_empty() || body.len() > MORCEAU_MAX {
        return Err(bad("Morceau vide ou trop gros (8 Mo au plus)."));
    }
    if offset != recu {
        return Err(bad(format!(
            "Morceau inattendu : POP attend la suite à partir de l’octet {recu}."
        )));
    }
    // La clé (aléatoire) dans le nom : deux envois ne partagent jamais un fichier temporaire (#838).
    let tmp = dossier_tmp().join(format!("{id}-{n}-{}", &crate::auth::sha256_hex(&key)[..16]));
    let remettre = || async {
        let _ = tokio::fs::remove_file(&tmp).await;
        let _ = sqlx::query("UPDATE asset_files SET recu = 0 WHERE asset_id = ? AND n = ?")
            .bind(id)
            .bind(n)
            .execute(&st.db)
            .await;
    };
    let recu = recu + body.len() as i64;
    if recu > size {
        remettre().await;
        return Err(bad(
            "Le fichier dépasse la taille annoncée : renvoyez-le depuis le début.",
        ));
    }
    let ecrit = async {
        use tokio::io::AsyncWriteExt;
        let mut f = tokio::fs::OpenOptions::new()
            .create(true)
            .append(offset > 0)
            .write(true)
            .truncate(offset == 0)
            .open(&tmp)
            .await?;
        f.write_all(body).await?;
        f.flush().await
    }
    .await;
    if ecrit.is_err() {
        remettre().await;
        return Err(bad(
            "POP n’a pas pu garder ce morceau : renvoyez le fichier.",
        ));
    }
    if recu == size {
        // Fichier complet : taille vérifiée, dépôt dans le stockage, temporaire effacé.
        let data = tokio::fs::read(&tmp).await.unwrap_or_default();
        let _ = tokio::fs::remove_file(&tmp).await;
        if data.len() as i64 != size {
            remettre().await;
            return Err(bad(
                "La taille reçue ne correspond pas au fichier : renvoyez-le.",
            ));
        }
        let r = st
            .http
            .put(s3.presign("PUT", &key, 900, chrono::Utc::now()))
            // Jusqu'à 200 Mo à déposer : plus que les 30 s du client HTTP commun (#804).
            .timeout(std::time::Duration::from_secs(600))
            .body(data)
            .send()
            .await;
        if !matches!(&r, Ok(x) if x.status().is_success()) {
            remettre().await;
            return Err(bad(
                "Le stockage des assets n’a pas accepté le fichier : réessayez.",
            ));
        }
    }
    sqlx::query("UPDATE asset_files SET recu = ? WHERE asset_id = ? AND n = ?")
        .bind(recu)
        .bind(id)
        .bind(n)
        .execute(&st.db)
        .await?;
    Ok(json!({ "recu": recu, "complet": recu == size }))
}

/// Fiche d'un asset et contrôle d'accès : (studio, clé, nom, statut, taille déclarée).
async fn fiche(
    st: &AppState,
    u: &AuthUser,
    id: i64,
    min: Role,
) -> Result<(Option<i64>, String, String, String, i64), AppError> {
    let (r, vis, auteur): ((Option<i64>, String, String, String, i64), String, Option<i64>) = sqlx::query_as::<_, (Option<i64>, String, String, String, i64, String, Option<i64>)>(
        "SELECT studio_id, object_key, name, status, size, visibility, author_id FROM assets WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&st.db)
    .await?
    .map(|x| ((x.0, x.1, x.2, x.3, x.4), x.5, x.6))
    .ok_or(AppError::NotFound)?;
    // Bibliothèque personnelle (#382) : l'auteur fait tout sur ses assets ; un asset privé n'existe pour personne
    // d'autre ; un asset public se lit par tous.
    if auteur == Some(u.id) && r.0.is_some() {
        return Ok(r);
    }
    if vis == "private" && r.0.is_some() {
        return Err(AppError::NotFound);
    }
    if vis == "public" && min <= Role::Viewer {
        return Ok(r);
    }
    match r.0 {
        Some(sid) => {
            if studio_role(st, u, sid).await? < min {
                return Err(AppError::Forbidden);
            }
        }
        // Asset de l'équipe POP : lisible par tous, modifiable par les administrateurs.
        None if min > Role::Viewer && !est_admin(st, u).await? => return Err(AppError::Forbidden),
        None => {}
    }
    Ok(r)
}

/// Après l'envoi : POP vérifie que le fichier est bien dans le stockage, avec une taille permise.
pub async fn confirm(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let (_, key, _, _, declaree) = fiche(&st, &u, id, Role::Member).await?;
    // Envoi par POP (#779) : tous les fichiers doivent être arrivés.
    let fichiers: Vec<(i64, i64)> =
        sqlx::query_as("SELECT size, recu FROM asset_files WHERE asset_id = ?")
            .bind(id)
            .fetch_all(&st.db)
            .await?;
    if !fichiers.is_empty() {
        let manquants = fichiers.iter().filter(|f| f.0 != f.1).count();
        if manquants > 0 {
            return Err(bad(format!(
                "Envoi incomplet : {manquants} fichier(s) pas encore arrivé(s). Renvoyez-les."
            )));
        }
        let total: i64 = fichiers.iter().map(|f| f.0).sum();
        sqlx::query("UPDATE assets SET status = 'ready', size = ? WHERE id = ?")
            .bind(total)
            .bind(id)
            .execute(&st.db)
            .await?;
        return Ok(Json(json!({ "id": id, "size": total })));
    }
    let url = s3()?.presign("HEAD", &key, 60, chrono::Utc::now());
    let r = st
        .http
        .head(url)
        .send()
        .await
        .map_err(|_| bad("Stockage des assets injoignable."))?;
    if !r.status().is_success() {
        return Err(bad(
            "Le fichier n’est pas arrivé dans le stockage : renvoyez-le.",
        ));
    }
    let taille = r.content_length().unwrap_or(0) as i64;
    if taille == 0 || taille > mo("POP_ASSET_MAX_MB", 200) || taille > declaree * 2 {
        let _ = st
            .http
            .delete(s3()?.presign("DELETE", &key, 60, chrono::Utc::now()))
            .send()
            .await;
        sqlx::query("DELETE FROM assets WHERE id = ?")
            .bind(id)
            .execute(&st.db)
            .await?;
        return Err(bad("Taille du fichier refusée : l’asset a été retiré."));
    }
    sqlx::query("UPDATE assets SET status = 'ready', size = ? WHERE id = ?")
        .bind(taille)
        .bind(id)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "id": id, "size": taille })))
}

/// Téléchargement : redirection vers un lien signé de 5 minutes.
pub async fn download(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let (_, key, _, status, _) = fiche(&st, &u, id, Role::Viewer).await?;
    if status != "ready" {
        return Err(AppError::NotFound);
    }
    let key = cle_principale(&st, id, key).await?;
    Ok(Redirect::temporary(&s3()?.presign("GET", &key, 300, chrono::Utc::now())).into_response())
}

/// `GET /api/assets/{id}/files/{n}` (#955) : un fichier d'un asset en dossier (l'aperçu d'un modèle Blender), par
/// un lien signé de 5 minutes.
pub async fn fichier(
    State(st): State<AppState>,
    u: AuthUser,
    Path((id, n)): Path<(i64, i64)>,
) -> Result<Response, AppError> {
    let (_, _, _, status, _) = fiche(&st, &u, id, Role::Viewer).await?;
    let key: Option<String> =
        sqlx::query_scalar("SELECT object_key FROM asset_files WHERE asset_id = ? AND n = ?")
            .bind(id)
            .bind(n)
            .fetch_optional(&st.db)
            .await?;
    match key.filter(|_| status == "ready") {
        Some(k) => Ok(
            Redirect::temporary(&s3()?.presign("GET", &k, 300, chrono::Utc::now())).into_response(),
        ),
        None => Err(AppError::NotFound),
    }
}

pub async fn delete(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let (_, key, _, _, _) = fiche(&st, &u, id, Role::Member).await?;
    let mut cles: Vec<String> =
        sqlx::query_scalar("SELECT object_key FROM asset_files WHERE asset_id = ?")
            .bind(id)
            .fetch_all(&st.db)
            .await?;
    if cles.is_empty() {
        cles.push(key);
    }
    for key in cles {
        let r = st
            .http
            .delete(s3()?.presign("DELETE", &key, 60, chrono::Utc::now()))
            .send()
            .await;
        if !matches!(&r, Ok(x) if x.status().is_success() || x.status().as_u16() == 404) {
            return Err(bad(
                "Le stockage n’a pas confirmé la suppression : réessayez.",
            ));
        }
    }
    sqlx::query("DELETE FROM assets WHERE id = ?")
        .bind(id)
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Lien d'import d'un asset (#382, #90, #779) : adresse du fichier principal, nom, et pour un asset en dossier la
/// liste de ses fichiers (`url`, `path` relatif), que le relais télécharge dans un même dossier avant l'import.
#[allow(dead_code)] // import dans Roblox : étape 4 du BRIEF
pub struct LienImport {
    pub url: String,
    pub name: String,
    pub files: Vec<Value>,
}

/// Lien d'import (15 min) d'un asset que le compte peut lire, pour l'importer dans un projet UEFN (#382, #90) :
/// une adresse du serveur POP (le relais n'importe que depuis POP), qui redirige vers le stockage.
#[allow(dead_code)]
pub async fn lien_import(st: &AppState, u: &AuthUser, id: i64) -> Result<LienImport, AppError> {
    let (_, _, name, status, _) = fiche(st, u, id, Role::Viewer).await?;
    if status != "ready" {
        return Err(AppError::NotFound);
    }
    let token = random_token();
    sqlx::query("INSERT INTO asset_import_links (token, asset_id, expires_at) VALUES (?, ?, datetime('now', '+15 minutes'))")
        .bind(&token)
        .bind(id)
        .execute(&st.db)
        .await?;
    let base = format!(
        "{}/api/assets/import/{token}",
        crate::mail::public_url().trim_end_matches('/')
    );
    let chemins: Vec<(i64, String)> =
        sqlx::query_as("SELECT n, path FROM asset_files WHERE asset_id = ? ORDER BY n")
            .bind(id)
            .fetch_all(&st.db)
            .await?;
    let files = if chemins.len() > 1 {
        chemins
            .into_iter()
            .map(|(n, p)| json!({ "url": format!("{base}/{n}"), "path": p }))
            .collect()
    } else {
        vec![]
    };
    Ok(LienImport {
        url: base,
        name,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn monde() -> (AppState, i64, AuthUser, AuthUser, AuthUser) {
        let st = crate::test_state().await;
        let s1: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('A') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let s2: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES ('B') RETURNING id")
            .fetch_one(&st.db)
            .await
            .unwrap();
        let mut us = vec![];
        for (e, s, r) in [
            ("m@a.fr", s1, "member"),
            ("v@a.fr", s1, "viewer"),
            ("o@b.fr", s2, "owner"),
        ] {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO users (email, name, password_hash) VALUES (?, ?, 'x') RETURNING id",
            )
            .bind(e)
            .bind(e)
            .fetch_one(&st.db)
            .await
            .unwrap();
            sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)")
                .bind(s)
                .bind(id)
                .bind(r)
                .execute(&st.db)
                .await
                .unwrap();
            us.push(AuthUser {
                id,
                email: e.into(),
                name: e.into(),
                sid: String::new(),
            });
        }
        (st, s1, us[0].clone(), us[1].clone(), us[2].clone())
    }

    fn envoi(name: &str, size: i64, rights: &str) -> Json<NewAsset> {
        Json(
            serde_json::from_value(
                json!({ "title": "Mon asset", "name": name, "size": size, "rights": rights, "partage_public": true }),
            )
            .unwrap(),
        )
    }

    /// #462 (décision du 27/11) : tout asset est public ; l'auteur le retrouve dans « Mes assets » ; plus de privé.
    #[tokio::test]
    async fn assets_publics_d_office() {
        std::env::set_var("POP_S3_ENDPOINT", "https://compte.r2.cloudflarestorage.com");
        std::env::set_var("POP_S3_BUCKET", "pop-assets");
        std::env::set_var("POP_S3_KEY_ID", "cle");
        std::env::set_var("POP_S3_SECRET", "secret");
        let (st, s1, m, _v, o) = monde().await;
        // Sans confirmer le droit de partage public : refus, avec la raison.
        let e = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            Json(
                serde_json::from_value(
                    json!({ "name": "arbre.fbx", "size": 1000, "rights": "Acheté sur un store" }),
                )
                .unwrap(),
            ),
        )
        .await
        .unwrap_err();
        assert!(format!("{e:?}").contains("public"), "{e:?}");
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            Json(serde_json::from_value(json!({ "name": "arbre.fbx", "size": 1000, "rights": "Créé par moi", "partage_public": true, "visibility": "private" })).unwrap()),
        )
        .await
        .is_err(), "plus de privé");
        let Json(r) = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("arbre.fbx", 1000, "Créé par moi"),
        )
        .await
        .unwrap();
        let id = r["id"].as_i64().unwrap();
        sqlx::query("UPDATE assets SET status = 'ready' WHERE id = ?")
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        let vis: String = sqlx::query_scalar("SELECT visibility FROM assets WHERE id = ?")
            .bind(id)
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(vis, "public");
        let q = |tab: &str| {
            axum::extract::Query(std::collections::HashMap::from([(
                "tab".to_string(),
                tab.to_string(),
            )]))
        };
        // L'auteur le voit dans « Mes assets » et dans « Public » ; un compte d'un autre studio le voit dans « Public »
        // et peut l'importer, mais pas dans ses « Mes assets ».
        let Json(mien) = miens(State(st.clone()), m.clone(), q("mine"))
            .await
            .unwrap();
        assert_eq!(mien["assets"][0]["id"], id);
        let Json(pubs) = miens(State(st.clone()), o.clone(), q("public"))
            .await
            .unwrap();
        assert!(pubs["assets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id));
        let Json(siens) = miens(State(st.clone()), o.clone(), q("mine"))
            .await
            .unwrap();
        assert!(!siens["assets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id));
        assert!(lien_import(&st, &o, id).await.is_ok());
        assert!(
            super::delete(State(st.clone()), o.clone(), Path(id))
                .await
                .is_err(),
            "public ne veut pas dire modifiable"
        );
        let vis_in = |x: &str| {
            Json(VisIn {
                visibility: x.into(),
            })
        };
        assert!(
            visibilite(State(st.clone()), m.clone(), Path(id), vis_in("private"))
                .await
                .is_err()
        );
        // Un ancien asset privé reste privé ; son auteur peut le rendre public.
        sqlx::query("UPDATE assets SET visibility = 'private' WHERE id = ?")
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        assert!(lien_import(&st, &o, id).await.is_err());
        visibilite(State(st.clone()), m.clone(), Path(id), vis_in("public"))
            .await
            .unwrap();
        assert!(lien_import(&st, &o, id).await.is_ok());
    }

    #[tokio::test]
    async fn controles_et_droits() {
        std::env::set_var("POP_S3_ENDPOINT", "https://compte.r2.cloudflarestorage.com");
        std::env::set_var("POP_S3_BUCKET", "pop-assets");
        std::env::set_var("POP_S3_KEY_ID", "cle");
        std::env::set_var("POP_S3_SECRET", "secret");
        std::env::set_var("POP_ASSET_MAX_MB", "10");
        std::env::set_var("POP_ASSET_STUDIO_MB", "15");
        let (st, s1, m, v, o) = monde().await;
        let mb = 1024 * 1024;
        // Refus : invité, sans droits déclarés, mauvais type, trop gros.
        assert!(matches!(
            create(
                State(st.clone()),
                v.clone(),
                Path(s1),
                envoi("arbre.fbx", mb, "Créé par nous")
            )
            .await,
            Err(AppError::Forbidden)
        ));
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("arbre.fbx", mb, "")
        )
        .await
        .is_err());
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("outil.exe", mb, "Créé par nous")
        )
        .await
        .is_err());
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("gros.fbx", 11 * mb, "Créé par nous")
        )
        .await
        .is_err());
        // Envoi accepté : lien signé vers R2 (par chemin), jamais vers le serveur.
        let Json(r) = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            Json(
                serde_json::from_value(json!({ "title": "Arbre", "name": "arbre.fbx", "size": 9 * mb, "rights": "Créé par notre équipe", "partage_public": true }))
                    .unwrap(),
            ),
        )
        .await
        .unwrap();
        // Envoi par POP (#779) : plus de lien direct vers le stockage, la liste des fichiers à envoyer.
        assert!(r.get("upload_url").is_none());
        assert_eq!(r["files"][0]["path"], "arbre.fbx");
        // Sans titre : refus.
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            Json(serde_json::from_value(json!({ "name": "b.fbx", "size": mb, "rights": "Créé par nous", "partage_public": true })).unwrap()),
        )
        .await
        .is_err());
        // Quota du studio : 9 Mo déjà réservés sur 15.
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("son.wav", 7 * mb, "Créé par nous")
        )
        .await
        .is_err());
        // Asset de l'équipe POP : réservé aux administrateurs du serveur.
        let pop = Json(
            serde_json::from_value::<NewAsset>(
                json!({ "name": "rocher.fbx", "size": mb, "rights": "Équipe POP", "pop": true }),
            )
            .unwrap(),
        );
        assert!(matches!(
            create(State(st.clone()), m.clone(), Path(s1), pop).await,
            Err(AppError::Forbidden)
        ));
        // Un autre studio ne voit pas la liste ni la fiche.
        assert!(list(State(st.clone()), o.clone(), Path(s1)).await.is_err());
        let id = r["id"].as_i64().unwrap();
        assert!(download(State(st.clone()), o.clone(), Path(id))
            .await
            .is_err());
        // Tant que l'envoi n'est pas confirmé, l'asset n'est pas listé.
        let Json(l) = list(State(st.clone()), v.clone(), Path(s1)).await.unwrap();
        assert_eq!(l["assets"].as_array().unwrap().len(), 0);
        sqlx::query("UPDATE assets SET status = 'ready' WHERE id = ?")
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        let Json(l) = list(State(st.clone()), v.clone(), Path(s1)).await.unwrap();
        assert_eq!(l["assets"][0]["name"], "arbre.fbx");
        // Lecture par l'invité : redirection vers un lien signé.
        let rep = download(State(st.clone()), v.clone(), Path(id))
            .await
            .unwrap();
        assert_eq!(rep.status(), axum::http::StatusCode::TEMPORARY_REDIRECT);
    }

    /// #779 : asset en dossier envoyé par POP en morceaux, déposé dans le stockage (faux S3 local), trouvé par son
    /// titre (search_library des IA) et importé avec tous ses fichiers.
    #[tokio::test]
    async fn dossier_envoye_par_pop_et_trouve() {
        std::env::set_var("POP_S3_ENDPOINT", "https://compte.r2.cloudflarestorage.com");
        std::env::set_var("POP_S3_BUCKET", "pop-assets");
        std::env::set_var("POP_S3_KEY_ID", "cle");
        std::env::set_var("POP_S3_SECRET", "secret");
        let (st, s1, m, _v, o) = monde().await;
        // Faux stockage : garde chaque fichier reçu (chemin, taille).
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, usize)>::new()));
        let r2 = recus.clone();
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: Bytes| {
            let r2 = r2.clone();
            async move {
                r2.lock()
                    .unwrap()
                    .push((uri.path().to_string(), body.len()));
                "ok"
            }
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let faux = S3::test(&format!("http://{}", l.local_addr().unwrap()));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });

        let Json(r) = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            Json(
                serde_json::from_value(json!({
                    "title": "Brainrot géant",
                    "rights": "Créé par moi",
                    "partage_public": true,
                    "files": [
                        { "path": "Brainrot/textures/peau.png", "size": 5 },
                        { "path": "Brainrot/brainrot.fbx", "size": 12 },
                        { "path": "Brainrot/brainrot.mtl", "size": 3 },
                    ],
                }))
                .unwrap(),
            ),
        )
        .await
        .unwrap();
        let id = r["id"].as_i64().unwrap();
        assert_eq!(r["files"].as_array().unwrap().len(), 3);
        // Un chemin qui sort du dossier ou un type refusé : refus.
        for mauvais in ["../secret.png", "Brainrot/outil.exe"] {
            assert!(create(
                State(st.clone()),
                m.clone(),
                Path(s1),
                Json(serde_json::from_value(json!({ "title": "X", "rights": "Créé par moi", "partage_public": true, "files": [{ "path": mauvais, "size": 5 }] })).unwrap()),
            )
            .await
            .is_err(), "{mauvais}");
        }
        // Pas confirmable tant que tout n'est pas arrivé.
        assert!(confirm(State(st.clone()), m.clone(), Path(id))
            .await
            .is_err());
        // Fichier 1 (12 octets) en deux morceaux ; un morceau hors de suite est refusé.
        assert!(recevoir(&st, &m, id, 1, 4, b"xxxx", &faux).await.is_err());
        let v = recevoir(&st, &m, id, 1, 0, b"abcdefgh", &faux)
            .await
            .unwrap();
        assert_eq!(v["complet"], false);
        assert!(recus.lock().unwrap().is_empty());
        let v = recevoir(&st, &m, id, 1, 8, b"ijkl", &faux).await.unwrap();
        assert_eq!(v["complet"], true);
        // Trop d'octets pour le fichier 2 : refus, et l'envoi repart de zéro.
        assert!(recevoir(&st, &m, id, 2, 0, b"abcd", &faux).await.is_err());
        recevoir(&st, &m, id, 2, 0, b"abc", &faux).await.unwrap();
        recevoir(&st, &m, id, 0, 0, b"12345", &faux).await.unwrap();
        // Un autre compte ne peut pas envoyer dans cet asset.
        assert!(recevoir(&st, &o, id, 0, 0, b"12345", &faux).await.is_err());
        let mut chemins: Vec<_> = recus.lock().unwrap().clone();
        chemins.sort();
        assert_eq!(chemins.len(), 3, "{chemins:?}");
        assert!(
            chemins
                .iter()
                .any(|c| c.0.ends_with("/Brainrot/brainrot.fbx") && c.1 == 12),
            "{chemins:?}"
        );
        assert!(chemins
            .iter()
            .any(|c| c.0.ends_with("/Brainrot/textures/peau.png") && c.1 == 5));
        let Json(c) = confirm(State(st.clone()), m.clone(), Path(id))
            .await
            .unwrap();
        assert_eq!(c["size"], 20);
        // Liste : titre, nom du dossier, nombre de fichiers, plus d'auteur ; recherche par titre.
        let q = |tab: &str, q: &str| {
            axum::extract::Query(std::collections::HashMap::from([
                ("tab".to_string(), tab.to_string()),
                ("q".to_string(), q.to_string()),
            ]))
        };
        let Json(l) = miens(State(st.clone()), o.clone(), q("public", "BRAINROT"))
            .await
            .unwrap();
        let a = &l["assets"][0];
        assert_eq!(a["id"], id);
        assert_eq!(a["title"], "Brainrot géant");
        assert_eq!(a["name"], "Brainrot");
        assert_eq!(a["kind"], "fbx");
        assert_eq!(a["files"], 3);
        assert!(a.get("author").is_none());
        let Json(l) = miens(State(st.clone()), o.clone(), q("public", "dragon"))
            .await
            .unwrap();
        assert!(l["assets"].as_array().unwrap().is_empty());
        // Une IA qui cherche « brainrot » le trouve, avec son asset_id.
        let t = chercher(&st, s1, "brainrot").await.unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0]["asset_id"], id);
        assert_eq!(t[0]["type"], "asset");
        // Import : un lien par fichier, avec son chemin relatif.
        let li = lien_import(&st, &o, id).await.unwrap();
        assert_eq!(li.files.len(), 3);
        let mut ps: Vec<&str> = li
            .files
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect();
        ps.sort();
        assert_eq!(
            ps,
            [
                "Brainrot/brainrot.fbx",
                "Brainrot/brainrot.mtl",
                "Brainrot/textures/peau.png"
            ]
        );
        assert!(li
            .files
            .iter()
            .all(|f| f["url"].as_str().unwrap().starts_with(&li.url)));
        // Un asset d'un seul fichier n'a pas de liste (le relais importe un fichier, comme avant).
        let Json(r) = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("seul.png", 3, "Créé par moi"),
        )
        .await
        .unwrap();
        let sid = r["id"].as_i64().unwrap();
        recevoir(&st, &m, sid, 0, 0, b"png", &faux).await.unwrap();
        confirm(State(st.clone()), m.clone(), Path(sid))
            .await
            .unwrap();
        assert!(lien_import(&st, &o, sid).await.unwrap().files.is_empty());
    }

    /// #804 : un dossier « ASSETS » téléchargé (un sous-dossier par asset) : chaque sous-dossier devient un asset ;
    /// les fichiers inconnus (licence, .blend, .uasset, Thumbs.db, fichiers cachés) sont ignorés et listés, pas
    /// bloquants ; les compagnons glTF et .mtl sont gardés ; un asset sans fichier importable est refusé seul.
    #[tokio::test]
    async fn dossier_d_assets_fichiers_ignores_et_plusieurs_assets() {
        std::env::set_var("POP_S3_ENDPOINT", "https://compte.r2.cloudflarestorage.com");
        std::env::set_var("POP_S3_BUCKET", "pop-assets");
        std::env::set_var("POP_S3_KEY_ID", "cle");
        std::env::set_var("POP_S3_SECRET", "secret");
        let (st, s1, m, _v, _o) = monde().await;
        let faux_recus = std::sync::Arc::new(std::sync::Mutex::new(0usize));
        let r2 = faux_recus.clone();
        let app = axum::Router::new().fallback(move || {
            let r2 = r2.clone();
            async move {
                *r2.lock().unwrap() += 1;
                "ok"
            }
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let faux = S3::test(&format!("http://{}", l.local_addr().unwrap()));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let lots = [
            (
                "Arbre ancien",
                json!([
                    { "path": "Arbre ancien/arbre.fbx", "size": 4 },
                    { "path": "Arbre ancien/Textures/écorce 4K.png", "size": 3 },
                    { "path": "Arbre ancien/Textures/【】/feuille.tga", "size": 2 },
                    { "path": "Arbre ancien/License.txt", "size": 9 },
                    { "path": "Arbre ancien/arbre.blend", "size": 9 },
                    { "path": "Arbre ancien/Arbre.uasset", "size": 9 },
                    { "path": "Arbre ancien/Thumbs.db", "size": 9 },
                    { "path": "Arbre ancien/.DS_Store", "size": 9 },
                    { "path": "Arbre ancien/Licence.pdf", "size": 9 },
                ]),
            ),
            (
                "Rocher (gratuit)",
                json!([
                    { "path": "Rocher (gratuit)/rocher.obj", "size": 4 },
                    { "path": "Rocher (gratuit)/rocher.mtl", "size": 2 },
                    { "path": "Rocher (gratuit)/rocher.glb", "size": 2 },
                    { "path": "Rocher (gratuit)/rocher.gltf", "size": 2 },
                    { "path": "Rocher (gratuit)/rocher.bin", "size": 2 },
                ]),
            ),
            (
                "Licences",
                json!([{ "path": "Licences/LISEZMOI.txt", "size": 9 }]),
            ),
            ("Épée", json!([{ "path": "Épée/épée.fbx", "size": 4 }])),
        ];
        let mut publies = vec![];
        let mut erreurs = vec![];
        for (titre, files) in lots {
            let r = create(
                State(st.clone()),
                m.clone(),
                Path(s1),
                Json(serde_json::from_value(json!({ "title": titre, "rights": "Acheté sur Fab", "partage_public": true, "files": files })).unwrap()),
            )
            .await;
            let Json(r) = match r {
                Ok(r) => r,
                Err(e) => {
                    erreurs.push((titre, format!("{e:?}")));
                    continue;
                }
            };
            let id = r["id"].as_i64().unwrap();
            for f in r["files"].as_array().unwrap() {
                let taille = f["size"].as_i64().unwrap() as usize;
                recevoir(
                    &st,
                    &m,
                    id,
                    f["n"].as_i64().unwrap(),
                    0,
                    &vec![b'x'; taille],
                    &faux,
                )
                .await
                .unwrap();
            }
            confirm(State(st.clone()), m.clone(), Path(id))
                .await
                .unwrap();
            publies.push((titre, id, r));
        }
        // Le sous-dossier sans fichier importable est refusé seul, avec sa raison ; les trois autres sont publiés.
        assert_eq!(erreurs.len(), 1, "{erreurs:?}");
        assert_eq!(erreurs[0].0, "Licences");
        assert!(
            erreurs[0].1.contains("Aucun fichier importable"),
            "{erreurs:?}"
        );
        assert_eq!(publies.len(), 3);
        assert_eq!(*faux_recus.lock().unwrap(), 3 + 5 + 1);
        // Arbre : 3 fichiers gardés (chemins à accents et espaces, dossier fait de symboles renommé « _ »), 6 ignorés.
        let arbre = &publies[0].2;
        let chemins: Vec<&str> = arbre["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect();
        assert_eq!(
            chemins,
            [
                "Arbre ancien/arbre.fbx",
                "Arbre ancien/Textures/écorce 4K.png",
                "Arbre ancien/Textures/_/feuille.tga"
            ]
        );
        let ignores: Vec<&str> = arbre["ignores"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        assert_eq!(ignores.len(), 6, "{ignores:?}");
        assert!(ignores
            .iter()
            .any(|i| i.starts_with("Arbre ancien/License.txt")));
        assert!(ignores
            .iter()
            .any(|i| i.starts_with("Arbre ancien/arbre.blend")));
        // Rocher : glTF et .mtl gardés à côté de l'OBJ ; le mesh principal reste l'OBJ.
        assert_eq!(publies[1].2["files"].as_array().unwrap().len(), 5);
        let (nom, kind, titre): (String, String, String) =
            sqlx::query_as("SELECT name, kind, title FROM assets WHERE id = ?")
                .bind(publies[1].1)
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert_eq!(
            (nom.as_str(), kind.as_str(), titre.as_str()),
            ("Rocher gratuit", "obj", "Rocher (gratuit)")
        );
        // Un fichier seul (hors dossier) d'un type inconnu reste refusé.
        assert!(create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("licence.txt", 3, "Créé par moi"),
        )
        .await
        .is_err());
        // Quota : un envoi inachevé de plus d'un jour ne compte plus dans l'espace du studio.
        // (Plus de 100 Go réservés il y a deux jours, jamais finis : au-dessus de tout quota.)
        sqlx::query("INSERT INTO assets (studio_id, name, kind, size, object_key, origin, rights, created_at) VALUES (?, 'vieux', 'fbx', 109951162777600, 'k-vieux', 'studio', 'x', datetime('now', '-2 days'))")
            .bind(s1)
            .execute(&st.db)
            .await
            .unwrap();
        let r = create(
            State(st.clone()),
            m.clone(),
            Path(s1),
            envoi("petit.png", 3, "Créé par moi"),
        )
        .await;
        assert!(r.is_ok(), "{:?}", r.err());
    }
}

#[derive(Deserialize)]
pub struct VisIn {
    visibility: String,
}

/// `POST /api/assets/{id}/visibility` (#382, #462) : l'auteur rend public un ancien asset privé ou « studio » ;
/// l'inverse n'est plus possible (tout asset est public, décision du 27/11).
pub async fn visibilite(
    State(st): State<AppState>,
    u: AuthUser,
    Path(id): Path<i64>,
    Json(b): Json<VisIn>,
) -> ApiResult<Value> {
    if b.visibility != "public" {
        return Err(bad("Tout asset est public dans POP : on ne peut plus en rendre un privé ou réservé au studio."));
    }
    let n = sqlx::query(
        "UPDATE assets SET visibility = ? WHERE id = ? AND author_id = ? AND studio_id IS NOT NULL",
    )
    .bind(&b.visibility)
    .bind(id)
    .bind(u.id)
    .execute(&st.db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(Json(json!({ "ok": true, "visibility": b.visibility })))
}

/// `GET /api/me/assets?tab=mine|public` (#382) : mes assets (toutes mes maps et studios), ou les assets publics.
pub async fn miens(
    State(st): State<AppState>,
    u: AuthUser,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Value> {
    let publics = q.get("tab").map(String::as_str) == Some("public");
    let texte = format!(
        "%{}%",
        q.get("q")
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default()
    );
    // Aperçu (#955) : le fichier « apercu.png » d'un asset en dossier (modèle Blender publié depuis Forge).
    let rows: Vec<(i64, Option<i64>, String, String, i64, String, String, String, String, Option<i64>, i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT a.id, a.studio_id, a.name, a.kind, a.size, a.origin, a.title, a.created_at, a.visibility, a.author_id, (SELECT COUNT(*) FROM asset_files f WHERE f.asset_id = a.id), a.description,
           (SELECT f.n FROM asset_files f WHERE f.asset_id = a.id AND f.path LIKE '%/apercu.png' LIMIT 1) FROM assets a
         WHERE a.status = 'ready' AND (CASE WHEN ? THEN (a.visibility = 'public' OR a.studio_id IS NULL) ELSE a.author_id = ? END)
           AND (lower(a.title) LIKE ? OR lower(a.name) LIKE ? OR lower(a.description) LIKE ?) ORDER BY a.id DESC LIMIT 500",
    )
    .bind(publics)
    .bind(u.id)
    .bind(&texte)
    .bind(&texte)
    .bind(&texte)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({
        "assets": rows.into_iter().map(|r| json!({ "id": r.0, "pop": r.1.is_none(), "name": r.2, "kind": r.3, "size": r.4, "origin": r.5, "title": r.6, "created_at": r.7, "visibility": r.8, "mine": r.9 == Some(u.id), "files": r.10.max(1), "description": r.11, "apercu": r.12 })).collect::<Vec<_>>(),
        "morceau": MORCEAU_MAX,
        "configure": S3::from_env().is_some(),
    })))
}

async fn cle_par_lien(st: &AppState, token: &str) -> Result<(i64, String), AppError> {
    sqlx::query_as(
        "SELECT a.id, a.object_key FROM asset_import_links l JOIN assets a ON a.id = l.asset_id WHERE l.token = ? AND l.expires_at > datetime('now') AND a.status = 'ready'",
    )
    .bind(token)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)
}

/// `GET /api/assets/import/{token}` : sans compte (le relais n'en a pas), lien valable 15 min ; fichier principal.
pub async fn par_lien(
    State(st): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    let (id, key) = cle_par_lien(&st, &token).await?;
    let key = cle_principale(&st, id, key).await?;
    Ok(Redirect::temporary(&s3()?.presign("GET", &key, 300, chrono::Utc::now())).into_response())
}

/// `GET /api/assets/import/{token}/{n}` (#779) : le fichier `n` d'un asset en dossier.
pub async fn par_lien_fichier(
    State(st): State<AppState>,
    Path((token, n)): Path<(String, i64)>,
) -> Result<Response, AppError> {
    let (id, _) = cle_par_lien(&st, &token).await?;
    let key: String =
        sqlx::query_scalar("SELECT object_key FROM asset_files WHERE asset_id = ? AND n = ?")
            .bind(id)
            .bind(n)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    Ok(Redirect::temporary(&s3()?.presign("GET", &key, 300, chrono::Utc::now())).into_response())
}
