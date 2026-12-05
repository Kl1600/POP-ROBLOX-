//! Bibliothèque (#955) : un modèle de la galerie Blender de Forge (#954), importé dans UEFN (galerie ou import_asset
//! d'un agent), est publié dans la bibliothèque d'assets publique : FBX, ses textures T_*.png à côté (#972), glTF et aperçu ; titre = nom du modèle ;
//! mots-clés et « Créé avec Blender dans POP Roblox » dans la description (trouvés par search_library) ; pas d'auteur
//! affiché. POP lit les fichiers sur le PC du créateur par son relais, en morceaux, puis les dépose dans le stockage.
//! Pas de doublon : un modèle déjà publié (même empreinte du glTF) garde son asset.
use crate::{
    access::MapCtx,
    auth::random_token,
    error::{bad, AppError},
    s3::S3,
    uefn::relay_call,
    AppState,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const MENTION: &str = "Créé avec Blender dans POP Roblox";
/// Taille maximale d'un fichier lu sur le PC (Forge en produit 50 Mo au plus).
const FICHIER_MAX: usize = 60 << 20;

/// Identifiant de galerie d'un FBX de la galerie : « …\creations\blender\<id>\<fichier>.fbx ».
pub fn galerie_id(chemin: &str) -> Option<String> {
    let p: Vec<&str> = chemin
        .split(['\\', '/'])
        .filter(|x| !x.is_empty())
        .collect();
    let n = p.len();
    let ok = n >= 4
        && p[n - 4].eq_ignore_ascii_case("creations")
        && p[n - 3].eq_ignore_ascii_case("blender");
    let id = p.get(n.wrapping_sub(2))?;
    (ok && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .then(|| id.to_string())
}

/// Texture d'un modèle (#972) : `T_<nom>.png`, nom simple (comme le relais l'écrit).
fn est_texture(n: &str) -> bool {
    n.len() <= 80
        && n.starts_with("T_")
        && n.ends_with(".png")
        && n[..n.len() - 4]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Un fichier du modèle (`modele.glb`, `apercu.png`, `fbx`, une texture), lu en morceaux sur le relais du créateur ; et ses infos.
pub(crate) async fn lire(
    st: &AppState,
    ctx: &MapCtx,
    id: &str,
    quoi: &str,
) -> Result<(Value, Vec<u8>), AppError> {
    use base64::Engine;
    let mut data = vec![];
    loop {
        let args = json!({ "id": id, "quoi": quoi, "offset": data.len() });
        let r = relay_call(
            st,
            ctx.map_id,
            ctx.user.id,
            "blender_galerie_lire",
            &args,
            60,
        )
        .await?;
        let total = r["total"].as_u64().unwrap_or(0) as usize;
        let bout = base64::engine::general_purpose::STANDARD
            .decode(r["data"].as_str().unwrap_or(""))
            .map_err(|_| bad("Fichier du modèle illisible."))?;
        data.extend_from_slice(&bout);
        if total > FICHIER_MAX || data.len() > total {
            return Err(bad("Fichier du modèle trop gros pour la bibliothèque."));
        }
        if data.len() == total || bout.is_empty() {
            return Ok((r["infos"].clone(), data));
        }
    }
}

/// Nom de fichier sûr pour le stockage.
fn propre(n: &str) -> String {
    let s: String = n
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let s = s.trim_matches('_');
    if s.is_empty() {
        "Modele".into()
    } else {
        s.into()
    }
}

/// Mots-clés du modèle : ceux de Blender et de la 3D, puis les mots de son nom.
fn description(nom: &str) -> String {
    let mots: Vec<String> = nom
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| m.chars().count() > 1)
        .map(|m| m.to_lowercase())
        .collect();
    format!(
        "{MENTION}. Mots-clés : blender, modèle 3D, mesh, fbx, gltf{}{}",
        if mots.is_empty() { "" } else { ", " },
        mots.join(", ")
    )
}

/// Publie le modèle `id` de la galerie du créateur dans la bibliothèque publique (stockage `s3`).
pub async fn publier(st: &AppState, ctx: &MapCtx, id: &str, s3: &S3) -> Result<Value, AppError> {
    let (infos, glb) = lire(st, ctx, id, "modele.glb").await?;
    let empreinte = hex::encode(Sha256::digest(&glb));
    let deja: Option<i64> = sqlx::query_scalar("SELECT id FROM assets WHERE empreinte = ?")
        .bind(&empreinte)
        .fetch_optional(&st.db)
        .await?;
    if let Some(aid) = deja {
        marquer(st, ctx, id, aid).await;
        return Ok(json!({ "asset_id": aid, "created": false }));
    }
    let (_, fbx) = lire(st, ctx, id, "fbx").await?;
    let (_, png) = lire(st, ctx, id, "apercu.png").await?;
    let nom = infos["nom"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let nom = nom.unwrap_or("Modèle Blender").to_string();
    let base = propre(&nom);
    let mut fichiers = vec![
        (format!("{base}/{base}.fbx"), fbx),
        (format!("{base}/{base}.glb"), glb),
        (format!("{base}/apercu.png"), png),
    ];
    // Textures (#972) : à côté du FBX, sous leur nom (le FBX les cite ainsi) ; l'import les met avec le mesh.
    let mut textures: Vec<&str> = infos["textures"]
        .as_array()
        .map(|t| t.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    textures.retain(|t| est_texture(t));
    textures.sort();
    textures.dedup();
    for t in textures.into_iter().take(32) {
        let (_, data) = lire(st, ctx, id, t).await?;
        fichiers.push((format!("{base}/{t}"), data));
    }
    let total: i64 = fichiers.iter().map(|f| f.1.len() as i64).sum();
    let prefixe = format!("studios/{}/{}/", ctx.studio_id, &random_token()[..20]);
    // L'empreinte, unique, réserve la publication : deux imports en même temps ne font qu'un asset.
    let aid: i64 = match sqlx::query_scalar("INSERT INTO assets (studio_id, name, kind, size, object_key, origin, rights, author_id, visibility, title, description, empreinte) VALUES (?, ?, 'fbx', ?, ?, 'studio', ?, ?, 'public', ?, ?, ?) RETURNING id")
        .bind(ctx.studio_id).bind(&base).bind(total).bind(&prefixe).bind(MENTION).bind(ctx.user.id).bind(&nom).bind(description(&nom)).bind(&empreinte)
        .fetch_one(&st.db).await
    {
        Ok(a) => a,
        Err(_) => return Err(bad("Ce modèle est déjà en cours de publication.")),
    };
    let mut ok = true;
    for (n, (p, data)) in fichiers.iter().enumerate() {
        let key = format!("{prefixe}{p}");
        let r = st
            .http
            .put(s3.presign("PUT", &key, 900, chrono::Utc::now()))
            .timeout(std::time::Duration::from_secs(600))
            .body(data.clone())
            .send()
            .await;
        ok &= matches!(&r, Ok(x) if x.status().is_success());
        sqlx::query("INSERT INTO asset_files (asset_id, n, path, object_key, size, recu) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(aid).bind(n as i64).bind(p).bind(&key).bind(data.len() as i64).bind(data.len() as i64)
            .execute(&st.db).await?;
    }
    let q = if ok {
        "UPDATE assets SET status = 'ready' WHERE id = ?"
    } else {
        "DELETE FROM assets WHERE id = ?"
    };
    sqlx::query(q).bind(aid).execute(&st.db).await?;
    if !ok {
        return Err(bad(
            "Le stockage des assets n’a pas accepté le modèle : réessayez l’import.",
        ));
    }
    marquer(st, ctx, id, aid).await;
    Ok(json!({ "asset_id": aid, "created": true }))
}

/// La galerie de Forge montre « Publié dans la bibliothèque » (un relais ancien l'ignore).
async fn marquer(st: &AppState, ctx: &MapCtx, id: &str, aid: i64) {
    let (a, m, u) = (
        json!({ "id": id, "asset_id": aid }),
        ctx.map_id,
        ctx.user.id,
    );
    let _ = relay_call(st, m, u, "blender_galerie_publie", &a, 30).await;
}

/// Après un import réussi dans UEFN : un FBX de la galerie Blender est publié ; une erreur n'annule pas l'import.
pub async fn apres_import(st: &AppState, ctx: &MapCtx, args: &Value, r: &mut Value) {
    let Some(id) = args["local_path"].as_str().and_then(galerie_id) else {
        return;
    };
    let res = async { publier(st, ctx, &id, &crate::s3::requis("bibliothèque")?).await };
    r["library"] = res
        .await
        .unwrap_or_else(|e| json!({ "error": e.to_string() }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthUser;

    #[test]
    fn chemin_de_galerie() {
        let id = galerie_id(
            "C:\\Users\\kl\\AppData\\Local\\POP Roblox\\creations\\blender\\Tour_1_ab12\\Tour_1.fbx",
        );
        assert_eq!(id.as_deref(), Some("Tour_1_ab12"));
        for autre in [
            "C:\\x\\creations\\Texte_1.fbx",
            "C:\\creations\\blender\\..\\x.fbx",
            "x.fbx",
            "",
        ] {
            assert_eq!(galerie_id(autre), None, "{autre}");
        }
        assert!(description("Tour de garde")
            .ends_with("blender, modèle 3D, mesh, fbx, gltf, tour, de, garde"));
    }

    /// Modèle de la galerie publié dans la bibliothèque, lu en morceaux sur le relais ; réimporté : pas de doublon ;
    /// trouvé par search_library par son titre et ses mots-clés ; la galerie est prévenue.
    #[tokio::test]
    async fn publie_une_fois_et_trouve() {
        let st = crate::test_state().await;
        for q in [
            "INSERT INTO users (id, email, name, password_hash) VALUES (1, 'a@a.fr', 'A', 'x')",
            "INSERT INTO studios (id, name) VALUES (1, 'S')",
            "INSERT INTO memberships (studio_id, user_id, role) VALUES (1, 1, 'owner')",
            "INSERT INTO maps (id, studio_id, name) VALUES (7, 1, 'M')",
        ] {
            sqlx::query(q).execute(&st.db).await.unwrap();
        }
        let (email, name, sid) = ("a@a.fr".into(), "A".into(), String::new());
        let u = AuthUser {
            id: 1,
            email,
            name,
            sid,
        };
        let ctx = crate::access::map_ctx(&st, &u, 7).await.unwrap();
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, usize)>::new()));
        let r2 = recus.clone();
        let app =
            axum::Router::new().fallback(move |uri: axum::http::Uri, body: axum::body::Bytes| {
                let r2 = r2.clone();
                async move {
                    r2.lock()
                        .unwrap()
                        .push((uri.path().to_string(), body.len()));
                    "ok"
                }
            });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let s3 = S3::test(&format!("http://{}", l.local_addr().unwrap()));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let relais = crate::uefn::relais_de_test(&st, 7, 1, |action, a| {
            use base64::Engine;
            if action == "blender_galerie_publie" {
                return Ok(json!({}));
            }
            assert_eq!(
                (action, a["id"].as_str()),
                ("blender_galerie_lire", Some("Tour_1_ab12"))
            );
            let f: &[u8] = match a["quoi"].as_str().unwrap() {
                "modele.glb" => b"glTF-tour",
                "fbx" => b"FBX-tour!",
                "T_Pierre.png" => b"TEX",
                "apercu.png" => b"PNG",
                q => panic!("fichier inattendu : {q}"),
            };
            // Morceaux de 4 octets pour suivre la lecture en plusieurs fois.
            let o = a["offset"].as_u64().unwrap() as usize;
            let bout = &f[o.min(f.len())..(o + 4).min(f.len())];
            Ok(
                json!({ "infos": { "nom": "Tour de garde", "createur": "Claude", "textures": ["T_Pierre.png", "../x.png", "T_Pierre.png"] }, "total": f.len(),
                "data": base64::engine::general_purpose::STANDARD.encode(bout) }),
            )
        });
        let r = publier(&st, &ctx, "Tour_1_ab12", &s3).await.unwrap();
        assert_eq!(r["created"], true);
        let aid = r["asset_id"].as_i64().unwrap();
        let mut f: Vec<String> = recus
            .lock()
            .unwrap()
            .iter()
            .map(|(p, n)| format!("{}:{n}", p.split("/Tour_de_garde/").last().unwrap()))
            .collect();
        f.sort();
        assert_eq!(
            f,
            [
                "T_Pierre.png:3",
                "Tour_de_garde.fbx:9",
                "Tour_de_garde.glb:9",
                "apercu.png:3"
            ]
        );
        // Asset en dossier (#779, #972) : la texture à côté du FBX, importée avec lui.
        let l = crate::assets::lien_import(&st, &u, aid).await.unwrap();
        let chemins: Vec<&str> = l.files.iter().filter_map(|f| f["path"].as_str()).collect();
        assert_eq!(
            chemins,
            [
                "Tour_de_garde/Tour_de_garde.fbx",
                "Tour_de_garde/Tour_de_garde.glb",
                "Tour_de_garde/apercu.png",
                "Tour_de_garde/T_Pierre.png"
            ]
        );
        let q = "SELECT visibility || '|' || title || '|' || rights || '|' || status || '|' || author_id FROM assets";
        let fiche: String = sqlx::query_scalar(q).fetch_one(&st.db).await.unwrap();
        assert_eq!(fiche, format!("public|Tour de garde|{MENTION}|ready|1"));
        // Réimporté : même asset, rien de renvoyé au stockage.
        let r = publier(&st, &ctx, "Tour_1_ab12", &s3).await.unwrap();
        assert_eq!(
            (r["asset_id"].as_i64(), r["created"].as_bool()),
            (Some(aid), Some(false))
        );
        assert_eq!(recus.lock().unwrap().len(), 4);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM assets")
            .fetch_one(&st.db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        // search_library : par le titre et par un mot-clé.
        for q in ["tour de garde", "blender"] {
            let l = crate::assets::chercher(&st, 1, q).await.unwrap();
            assert_eq!(l.len(), 1, "{q}");
            assert_eq!(l[0]["asset_id"], aid);
            assert!(l[0]["description"].as_str().unwrap().starts_with(MENTION));
        }
        // La galerie a été prévenue deux fois (publication, puis réimport).
        let publie = relais
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c["action"] == "blender_galerie_publie" && c["args"]["asset_id"] == aid)
            .count();
        assert_eq!(publie, 2);
    }
}
