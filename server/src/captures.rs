//! Photos de l'île (#306) : le relais place la caméra de l'éditeur, passe en vue jeu, capture en 1920 × 1080, remet la
//! vue comme avant et envoie l'image directement au stockage objet (#121) par un lien signé ; POP garde la liste.
use crate::{
    access::map_ctx,
    auth::{random_token, AuthUser},
    error::{bad, ApiResult, AppError},
    s3::S3,
    AppState,
};
use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

/// Vérifie une caméra : position (cm, 10 km au plus) et rotation [pitch, yaw, roll] en degrés.
pub fn check_shot(n: usize, s: &Value) -> Result<(Value, Value), AppError> {
    let trois = |v: &Value, max: f64| {
        v.as_array().is_some_and(|a| {
            a.len() == 3
                && a.iter()
                    .all(|x| x.as_f64().is_some_and(|f| f.is_finite() && f.abs() <= max))
        })
    };
    if !trois(&s["location"], 1_000_000.0) {
        return Err(bad(format!(
            "Angle {n} : position invalide (trois nombres en cm, 10 km au plus)."
        )));
    }
    if !trois(&s["rotation"], 3600.0) {
        return Err(bad(format!(
            "Angle {n} : rotation invalide ([pitch, yaw, roll] en degrés)."
        )));
    }
    Ok((s["location"].clone(), s["rotation"].clone()))
}

/// Lien de lecture (1 h) d'une capture.
fn lien(s3: &S3, key: &str) -> String {
    s3.presign("GET", key, 3600, chrono::Utc::now())
}

/// Largeur maximale des photos rendues à l'IA comme images MCP (#614) : assez pour juger, sans alourdir la conversation.
pub const LARGEUR_VUE: u32 = 1280;

/// Photo réduite pour l'IA (#614) : JPEG de `LARGEUR_VUE` px de large au plus, proportions gardées.
pub fn vignette(octets: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(octets).map_err(|e| format!("photo illisible : {e}"))?;
    let img = if img.width() > LARGEUR_VUE {
        img.resize(LARGEUR_VUE, u32::MAX, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut v = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 80)
        .encode_image(&img.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(v)
}

/// Relit une photo dans le stockage et la rend en image MCP (base64), ou une explication si elle n'est pas lisible.
async fn image_mcp(s3: &S3, key: &str) -> Result<Value, String> {
    let c = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let r = c
        .get(lien(s3, key))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("stockage : HTTP {}", r.status().as_u16()));
    }
    let octets = r.bytes().await.map_err(|e| e.to_string())?;
    let jpeg = vignette(&octets)?;
    use base64::Engine;
    Ok(
        json!({ "type": "image", "data": base64::engine::general_purpose::STANDARD.encode(jpeg), "mimeType": "image/jpeg" }),
    )
}

/// Prend une photo par angle (1 à 6), l'une après l'autre. `voir` (#614) : les photos reviennent aussi comme images MCP
/// (clé `_images`, que la route MCP transforme en blocs `image`), pour que l'IA les regarde directement.
pub async fn capturer(
    st: &AppState,
    mid: i64,
    uid: i64,
    shots: &Value,
    voir: bool,
) -> Result<Value, AppError> {
    let shots = shots.as_array().cloned().unwrap_or_default();
    if shots.is_empty() || shots.len() > 6 {
        return Err(bad("Photos de l’île : de 1 à 6 angles (shots)."));
    }
    let angles = shots
        .iter()
        .enumerate()
        .map(|(i, s)| check_shot(i + 1, s))
        .collect::<Result<Vec<_>, _>>()?;
    let s3 = crate::s3::requis("photos de l'île")?;
    if st.relays.status(mid, uid) != "connected" {
        return Err(bad(
            "UEFN n’est pas connecté : ouvrez le projet avec le relais POP, puis recommencez.",
        ));
    }
    let mut out = vec![];
    let mut images = vec![];
    for (loc, rot) in angles {
        let key = format!("captures/{mid}/{}.png", &random_token()[..24]);
        let put = s3.presign("PUT", &key, 900, chrono::Utc::now());
        let r = crate::uefn::relay_call(st, mid, uid, "capture_island", &json!({ "location": loc, "rotation": rot, "width": 1920, "height": 1080, "put_url": put }), 150).await?;
        let id: i64 = sqlx::query_scalar("INSERT INTO island_captures (map_id, s3_key, location, rotation, width, height, bytes, created_by) VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id")
            .bind(mid)
            .bind(&key)
            .bind(loc.to_string())
            .bind(rot.to_string())
            .bind(r["width"].as_i64().unwrap_or(1920))
            .bind(r["height"].as_i64().unwrap_or(1080))
            .bind(r["bytes"].as_i64().unwrap_or(0))
            .bind(uid)
            .fetch_one(&st.db)
            .await?;
        let mut photo = json!({ "id": id, "url": lien(&s3, &key), "width": r["width"], "height": r["height"], "location": loc, "rotation": rot });
        if voir {
            match image_mcp(&s3, &key).await {
                Ok(i) => images.push(i),
                Err(e) => {
                    photo["image"] = json!(format!("photo non jointe ({e}) : ouvrez le lien"))
                }
            }
        }
        out.push(photo);
    }
    let mut res = json!({ "captures": out });
    if voir {
        res["_images"] = json!(images);
    }
    Ok(res)
}

/// Les 50 dernières photos de la map, avec un lien de lecture.
pub async fn liste(st: &AppState, mid: i64) -> Result<Value, AppError> {
    let rows: Vec<(i64, String, String, String, i64, i64, String)> = sqlx::query_as("SELECT id, s3_key, location, rotation, width, height, created_at FROM island_captures WHERE map_id = ? ORDER BY id DESC LIMIT 50")
        .bind(mid)
        .fetch_all(&st.db)
        .await?;
    let s3 = S3::from_env();
    Ok(
        json!({ "captures": rows.into_iter().map(|(id, k, l, r, w, h, at)| json!({
        "id": id, "url": s3.as_ref().map(|s| lien(s, &k)), "width": w, "height": h, "created_at": at,
        "location": serde_json::from_str::<Value>(&l).unwrap_or(Value::Null), "rotation": serde_json::from_str::<Value>(&r).unwrap_or(Value::Null),
    })).collect::<Vec<_>>() }),
    )
}

/// `GET /api/maps/{mid}/captures`
pub async fn route_liste(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
) -> ApiResult<Value> {
    map_ctx(&st, &u, mid).await?;
    Ok(Json(liste(&st, mid).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #614 : une photo 1920 × 1080 devient un JPEG de 1280 × 720 ; une plus petite garde sa taille.
    #[test]
    fn vignette_pour_l_ia() {
        let png = |w: u32, h: u32| {
            let mut v = vec![];
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
                w,
                h,
                image::Rgb([40, 160, 60]),
            ))
            .write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png)
            .unwrap();
            v
        };
        let j = vignette(&png(1920, 1080)).unwrap();
        assert_eq!(&j[..2], &[0xFF, 0xD8], "JPEG");
        let i = image::load_from_memory(&j).unwrap();
        assert_eq!((i.width(), i.height()), (1280, 720));
        let i = image::load_from_memory(&vignette(&png(800, 600)).unwrap()).unwrap();
        assert_eq!((i.width(), i.height()), (800, 600));
        assert!(vignette(b"pas une image").is_err());
    }

    #[tokio::test]
    async fn angles_verifies_avant_tout_envoi() {
        assert!(check_shot(
            1,
            &json!({ "location": [0, 0, 5000], "rotation": [-30, 45, 0] })
        )
        .is_ok());
        assert!(check_shot(
            1,
            &json!({ "location": [0, "x", 0], "rotation": [0, 0, 0] })
        )
        .is_err());
        assert!(check_shot(
            1,
            &json!({ "location": [0, 0, 1e9], "rotation": [0, 0, 0] })
        )
        .is_err());
        assert!(check_shot(1, &json!({ "location": [0, 0, 0], "rotation": [0, 0] })).is_err());
        let st = crate::test_state().await;
        assert!(
            capturer(&st, 1, 1, &json!([]), false).await.is_err(),
            "au moins un angle"
        );
        let sept: Vec<Value> = (0..7)
            .map(|_| json!({ "location": [0, 0, 0], "rotation": [0, 0, 0] }))
            .collect();
        assert!(
            capturer(&st, 1, 1, &json!(sept), false).await.is_err(),
            "six au plus"
        );
        assert!(liste(&st, 1).await.unwrap()["captures"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}
