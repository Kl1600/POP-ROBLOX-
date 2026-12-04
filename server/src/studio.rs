use crate::{
    access::{log_activity, map_ctx, studio_role, Role},
    auth::{random_token, sha256_hex, AuthUser},
    error::{bad, check_len, ApiResult, AppError},
    AppState,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::FromRow;

pub const DEFAULT_CHECKS: &[(&str, &str, &str)] = &[
    (
        "title",
        "Titre",
        "Pas de mention de V-Bucks, d’XP ni de récompense trompeuse.",
    ),
    (
        "thumbnail",
        "Vignette",
        "Image fidèle au jeu, sans texte racoleur ni faux éléments d’interface.",
    ),
    (
        "description",
        "Description",
        "Décrit le vrai gameplay, sans promesse de gains.",
    ),
    (
        "tags",
        "Tags",
        "Tags pertinents, en nombre autorisé, cohérents avec le gameplay.",
    ),
    (
        "rating",
        "Classification d’âge",
        "Questionnaire de classification rempli et cohérent.",
    ),
    (
        "notes",
        "Notes de version",
        "Changements de la version résumés clairement.",
    ),
    (
        "memory",
        "Mémoire et performances",
        "Budget mémoire de l’île respecté sur toutes les plateformes.",
    ),
];

pub async fn seed_map_defaults(st: &AppState, map_id: i64) -> Result<(), AppError> {
    for (k, _, _) in DEFAULT_CHECKS {
        sqlx::query("INSERT OR IGNORE INTO publish_checks (map_id, key) VALUES (?, ?)")
            .bind(map_id)
            .bind(k)
            .execute(&st.db)
            .await?;
    }
    for (t, title, owner) in [
        (
            "10:00",
            "Vérifier que la version validée par Epic est la bonne",
            "",
        ),
        ("14:00", "Dernier playtest de contrôle (30 min)", ""),
        ("16:30", "Publier la version", ""),
        ("17:30", "Rappel aux testeurs inscrits", "Bot Discord"),
        ("18:00", "Ouverture et posts de lancement", ""),
        (
            "21:00",
            "Bilan : joueurs, durée moyenne, bugs",
            "Toute l’équipe",
        ),
    ] {
        sqlx::query("INSERT INTO launch_steps (map_id, time, title, owner) VALUES (?, ?, ?, ?)")
            .bind(map_id)
            .bind(t)
            .bind(title)
            .bind(owner)
            .execute(&st.db)
            .await?;
    }
    sqlx::query("INSERT INTO boards (map_id, title) VALUES (?, 'Plan de la map')")
        .bind(map_id)
        .execute(&st.db)
        .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct NewStudio {
    name: String,
    /// Facultatif : un studio peut naître sans map.
    #[serde(default)]
    map_name: Option<String>,
    genre: Option<String>,
    release_date: Option<String>,
}

pub async fn create_studio(
    State(st): State<AppState>,
    u: AuthUser,
    Json(b): Json<NewStudio>,
) -> ApiResult<Value> {
    crate::error::check_nom("Nom du studio", &b.name, 1, 60)?;
    let map_name = b.map_name.as_deref().map(str::trim).unwrap_or("");
    if !map_name.is_empty() {
        check_len("Nom de la map", map_name, 1, 60)?;
        // #925 : la limite « une map » de la version gratuite se vérifie avant de créer quoi que ce soit (sinon le
        // studio restait vide avec une erreur). Même règle que la création de map : celle du compte, vue par son
        // espace perso (dont il est le seul propriétaire).
        let perso = ensure_personal(&st, u.id).await?;
        crate::billing::verifier_nouvelle_map(&st, perso).await?;
    }
    let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES (?) RETURNING id")
        .bind(b.name.trim())
        .fetch_one(&st.db)
        .await?;
    sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')")
        .bind(sid)
        .bind(u.id)
        .execute(&st.db)
        .await?;
    if map_name.is_empty() {
        return Ok(Json(json!({ "studio_id": sid, "map_id": null })));
    }
    let mid = insert_map(
        &st,
        sid,
        map_name,
        b.genre.as_deref().unwrap_or(""),
        b.release_date.as_deref(),
    )
    .await?;
    log_activity(
        &st,
        mid,
        Some(u.id),
        "map",
        "Map créée",
        &format!("{} a créé {}", u.name, map_name),
    )
    .await?;
    Ok(Json(json!({ "studio_id": sid, "map_id": mid })))
}

pub async fn insert_map(
    st: &AppState,
    sid: i64,
    name: &str,
    genre: &str,
    release: Option<&str>,
) -> Result<i64, AppError> {
    crate::error::check_nom("Nom de la map", name, 1, 60)?;
    crate::billing::verifier_nouvelle_map(st, sid).await?;
    if let Some(d) = release {
        if !d.is_empty()
            && time::Date::parse(d, time::macros::format_description!("[year]-[month]-[day]"))
                .is_err()
        {
            return Err(bad("Date de sortie invalide (AAAA-MM-JJ)."));
        }
    }
    let mid: i64 = sqlx::query_scalar(
        "INSERT INTO maps (studio_id, name, genre, release_date) VALUES (?, ?, ?, ?) RETURNING id",
    )
    .bind(sid)
    .bind(name)
    .bind(genre)
    .bind(release.filter(|d| !d.is_empty()))
    .fetch_one(&st.db)
    .await?;
    seed_map_defaults(st, mid).await?;
    Ok(mid)
}

#[derive(Deserialize)]
pub struct NewMap {
    name: String,
    genre: Option<String>,
    release_date: Option<String>,
    /// Équipe de la map à la création (#149) : qui, combien d'heures par semaine, indisponibilités, début, marge.
    team: Option<crate::faisabilite::EquipeIn>,
}

pub async fn create_map(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
    Json(b): Json<NewMap>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Admin {
        return Err(AppError::Forbidden);
    }
    check_len("Nom de la map", &b.name, 1, 60)?;
    let mid = insert_map(
        &st,
        sid,
        b.name.trim(),
        b.genre.as_deref().unwrap_or(""),
        b.release_date.as_deref(),
    )
    .await?;
    let mut avis = Value::Null;
    if let Some(eq) = &b.team {
        let ctx = map_ctx(&st, &u, mid).await?;
        // Équipe invalide : la map n'est pas créée à moitié.
        if let Err(e) = crate::faisabilite::enregistrer(&st, &ctx, eq).await {
            sqlx::query("DELETE FROM maps WHERE id = ?")
                .bind(mid)
                .execute(&st.db)
                .await?;
            return Err(e);
        }
        avis = crate::faisabilite::avis_de_la_map(&st, mid).await?;
    }
    Ok(Json(json!({ "map_id": mid, "avis": avis })))
}

#[derive(Deserialize)]
pub struct MapPatch {
    name: Option<String>,
    genre: Option<String>,
    release_date: Option<String>,
    status: Option<String>,
}

pub async fn update_map(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Json(b): Json<MapPatch>,
) -> ApiResult<Value> {
    let ctx = map_ctx(&st, &u, mid).await?;
    ctx.require(Role::Admin)?;
    if let Some(n) = &b.name {
        crate::error::check_nom("Nom", n, 1, 60)?;
        sqlx::query("UPDATE maps SET name = ? WHERE id = ?")
            .bind(n.trim())
            .bind(mid)
            .execute(&st.db)
            .await?;
    }
    if let Some(g) = &b.genre {
        sqlx::query("UPDATE maps SET genre = ? WHERE id = ?")
            .bind(g.trim())
            .bind(mid)
            .execute(&st.db)
            .await?;
    }
    if let Some(d) = &b.release_date {
        sqlx::query("UPDATE maps SET release_date = ? WHERE id = ?")
            .bind(d)
            .bind(mid)
            .execute(&st.db)
            .await?;
    }
    if let Some(s) = &b.status {
        sqlx::query("UPDATE maps SET status = ? WHERE id = ?")
            .bind(s)
            .bind(mid)
            .execute(&st.db)
            .await?;
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(FromRow, serde::Serialize)]
struct MemberRow {
    id: i64,
    name: String,
    email: String,
    role: String,
    specialty: String,
    portfolio: String,
    hours_per_week: i64,
}

pub async fn members(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    let my = studio_role(&st, &u, sid).await?;
    let rows: Vec<MemberRow> = sqlx::query_as(
        "SELECT u.id, u.name, u.email, m.role, m.specialty, m.portfolio, m.hours_per_week FROM memberships m JOIN users u ON u.id = m.user_id WHERE m.studio_id = ? ORDER BY CASE m.role WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 WHEN 'member' THEN 2 WHEN 'freelance' THEN 3 ELSE 4 END, u.name",
    )
    .bind(sid)
    .fetch_all(&st.db)
    .await?;
    let invites: Vec<(i64, String, String, String)> = if my >= Role::Admin {
        sqlx::query_as("SELECT id, email, role, created_at FROM invitations WHERE studio_id = ? AND accepted_at IS NULL ORDER BY id DESC")
            .bind(sid)
            .fetch_all(&st.db)
            .await?
    } else {
        vec![]
    };
    Ok(Json(json!({
        "my_role": my.as_str(),
        "members": rows,
        "invitations": invites.into_iter().map(|(id, email, role, at)| json!({"id": id, "email": email, "role": role, "created_at": at})).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
pub struct MemberPatch {
    role: Option<String>,
    specialty: Option<String>,
    portfolio: Option<String>,
    hours_per_week: Option<i64>,
}

pub async fn update_member(
    State(st): State<AppState>,
    u: AuthUser,
    Path((sid, uid)): Path<(i64, i64)>,
    Json(b): Json<MemberPatch>,
) -> ApiResult<Value> {
    let my = studio_role(&st, &u, sid).await?;
    let target: (String,) =
        sqlx::query_as("SELECT role FROM memberships WHERE studio_id = ? AND user_id = ?")
            .bind(sid)
            .bind(uid)
            .fetch_one(&st.db)
            .await?;
    let self_edit = uid == u.id;
    if !self_edit && my < Role::Admin {
        return Err(AppError::Forbidden);
    }
    if let Some(r) = &b.role {
        let new = Role::parse(r).ok_or_else(|| bad("Rôle inconnu."))?;
        if my < Role::Admin
            || new == Role::Owner
            || target.0 == "owner"
            || (new == Role::Admin && my < Role::Owner)
        {
            return Err(AppError::Forbidden);
        }
        sqlx::query("UPDATE memberships SET role = ? WHERE studio_id = ? AND user_id = ?")
            .bind(new.as_str())
            .bind(sid)
            .bind(uid)
            .execute(&st.db)
            .await?;
    }
    if let Some(s) = &b.specialty {
        check_len("Spécialité", s, 0, 60)?;
        sqlx::query("UPDATE memberships SET specialty = ? WHERE studio_id = ? AND user_id = ?")
            .bind(s.trim())
            .bind(sid)
            .bind(uid)
            .execute(&st.db)
            .await?;
    }
    if let Some(p) = &b.portfolio {
        check_len("Portfolio", p, 0, 280)?;
        sqlx::query("UPDATE memberships SET portfolio = ? WHERE studio_id = ? AND user_id = ?")
            .bind(p.trim())
            .bind(sid)
            .bind(uid)
            .execute(&st.db)
            .await?;
    }
    if let Some(h) = b.hours_per_week {
        if !(0..=80).contains(&h) {
            return Err(bad("Heures par semaine entre 0 et 80."));
        }
        sqlx::query(
            "UPDATE memberships SET hours_per_week = ? WHERE studio_id = ? AND user_id = ?",
        )
        .bind(h)
        .bind(sid)
        .bind(uid)
        .execute(&st.db)
        .await?;
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn remove_member(
    State(st): State<AppState>,
    u: AuthUser,
    Path((sid, uid)): Path<(i64, i64)>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Admin {
        return Err(AppError::Forbidden);
    }
    let r = sqlx::query(
        "DELETE FROM memberships WHERE studio_id = ? AND user_id = ? AND role <> 'owner'",
    )
    .bind(sid)
    .bind(uid)
    .execute(&st.db)
    .await?;
    if r.rows_affected() == 0 {
        return Err(bad("Impossible de retirer ce membre."));
    }
    Ok(Json(json!({ "ok": true })))
}

/// Espace perso (maps faites seul) : pas d'invitations ni de gestion de studio.
pub async fn is_personal(st: &AppState, sid: i64) -> Result<bool, AppError> {
    Ok(
        sqlx::query_scalar::<_, i64>("SELECT personal FROM studios WHERE id = ?")
            .bind(sid)
            .fetch_optional(&st.db)
            .await?
            .unwrap_or(0)
            == 1,
    )
}

/// Crée (si besoin) l'espace perso du compte et renvoie son id.
pub async fn ensure_personal(st: &AppState, uid: i64) -> Result<i64, AppError> {
    let found: Option<i64> = sqlx::query_scalar("SELECT s.id FROM studios s JOIN memberships m ON m.studio_id = s.id WHERE s.personal = 1 AND m.user_id = ? AND m.role = 'owner' LIMIT 1").bind(uid).fetch_optional(&st.db).await?;
    if let Some(id) = found {
        return Ok(id);
    }
    // Ancien studio créé automatiquement (« Studio de … », seul membre) : il devient l'espace perso.
    let auto: Option<i64> = sqlx::query_scalar(
        "SELECT s.id FROM studios s JOIN memberships m ON m.studio_id = s.id WHERE m.user_id = ? AND m.role = 'owner' AND s.name LIKE 'Studio de %'
           AND (SELECT COUNT(*) FROM memberships x WHERE x.studio_id = s.id) = 1 ORDER BY s.id LIMIT 1",
    ).bind(uid).fetch_optional(&st.db).await?;
    if let Some(id) = auto {
        sqlx::query("UPDATE studios SET personal = 1 WHERE id = ?")
            .bind(id)
            .execute(&st.db)
            .await?;
        return Ok(id);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO studios (name, personal) VALUES ('Mes maps', 1) RETURNING id",
    )
    .fetch_one(&st.db)
    .await?;
    sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')")
        .bind(id)
        .bind(uid)
        .execute(&st.db)
        .await?;
    Ok(id)
}

#[derive(Deserialize)]
pub struct MoveIn {
    studio_id: Option<i64>,
    new_studio: Option<String>,
    /// Vrai : ne déplace rien, renvoie seulement ce que le déplacement changerait (pour la confirmation).
    #[serde(default)]
    preview: bool,
}

/// Passer une map dans un autre studio (ou dans un nouveau studio créé pour l'occasion), par exemple
/// pour travailler en équipe sur une map commencée seul, ou la reprendre seul. Il faut être admin des deux côtés.
/// Vers l'espace perso : les tâches attribuées à quelqu'un d'autre redeviennent « sans personne »
/// (rien n'est réattribué en silence, #157) et les fichiers verrouillés par d'autres sont libérés.
pub async fn move_map(
    State(st): State<AppState>,
    u: AuthUser,
    Path(mid): Path<i64>,
    Json(b): Json<MoveIn>,
) -> ApiResult<Value> {
    let ctx = map_ctx(&st, &u, mid).await?;
    ctx.require(Role::Admin)?;
    let new_name = b
        .new_studio
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if let Some(name) = new_name {
        check_len("Nom du studio", name, 1, 60)?;
    }
    if let (Some(sid), None) = (b.studio_id, new_name) {
        if studio_role(&st, &u, sid).await? < Role::Admin {
            return Err(AppError::Forbidden);
        }
        if sid == ctx.studio_id {
            return Ok(Json(
                json!({ "ok": true, "studio_id": sid, "reassigned": 0 }),
            ));
        }
    } else if new_name.is_none() {
        return Err(bad("Choisissez un studio."));
    }
    if !is_personal(&st, ctx.studio_id).await? {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM maps WHERE studio_id = ?")
            .bind(ctx.studio_id)
            .fetch_one(&st.db)
            .await?;
        if n <= 1 {
            return Err(bad(
                "C’est la dernière map du studio : elle ne peut pas le quitter.",
            ));
        }
    }
    let to_personal = match (b.studio_id, new_name) {
        (Some(sid), None) => is_personal(&st, sid).await?,
        _ => false,
    };
    let others: i64 = if to_personal {
        sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE map_id = ? AND assignee_id IS NOT NULL AND assignee_id <> ?").bind(mid).bind(u.id).fetch_one(&st.db).await?
    } else {
        0
    };
    if b.preview {
        return Ok(Json(
            json!({ "ok": true, "preview": true, "to_personal": to_personal, "reassigned": others }),
        ));
    }

    // Tout ou rien : la map ne peut pas se retrouver à moitié déplacée.
    let mut tx = st.db.begin().await?;
    let target = match (b.studio_id, new_name) {
        (_, Some(name)) => {
            let sid: i64 = sqlx::query_scalar("INSERT INTO studios (name) VALUES (?) RETURNING id")
                .bind(name)
                .fetch_one(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO memberships (studio_id, user_id, role) VALUES (?, ?, 'owner')",
            )
            .bind(sid)
            .bind(u.id)
            .execute(&mut *tx)
            .await?;
            sid
        }
        (Some(sid), None) => sid,
        _ => unreachable!(),
    };
    // Garde-fou si la map a été déplacée entre-temps par quelqu'un d'autre.
    let r = sqlx::query("UPDATE maps SET studio_id = ? WHERE id = ? AND studio_id = ?")
        .bind(target)
        .bind(mid)
        .bind(ctx.studio_id)
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() == 0 {
        return Err(bad(
            "La map a changé de place entre-temps. Rechargez la page.",
        ));
    }
    let mut reassigned = 0;
    if to_personal {
        reassigned = sqlx::query("UPDATE tasks SET assignee_id = NULL WHERE map_id = ? AND assignee_id IS NOT NULL AND assignee_id <> ?")
            .bind(mid).bind(u.id).execute(&mut *tx).await?.rows_affected();
        sqlx::query(
            "DELETE FROM file_locks WHERE map_id = ? AND (user_id IS NULL OR user_id <> ?)",
        )
        .bind(mid)
        .bind(u.id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let (title, detail) = if to_personal {
        (
            "Map reprise en solo",
            if reassigned > 0 {
                format!(
                    "{} tâche(s) d’autres membres redevenue(s) sans personne",
                    reassigned
                )
            } else {
                String::new()
            },
        )
    } else {
        ("Map passée dans un studio", String::new())
    };
    log_activity(&st, mid, Some(u.id), "team", title, &detail).await?;
    crate::access::notify(&st, mid, json!({ "t": "refresh", "what": "me" }));
    Ok(Json(
        json!({ "ok": true, "studio_id": target, "reassigned": reassigned }),
    ))
}

#[derive(Deserialize)]
pub struct InviteIn {
    email: String,
    role: String,
}

pub async fn invite(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
    Json(b): Json<InviteIn>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Admin {
        return Err(AppError::Forbidden);
    }
    if is_personal(&st, sid).await? {
        return Err(bad("Vos maps perso sont pour travailler seul. Pour inviter quelqu’un, passez la map dans un studio (Équipe → Travailler en équipe)."));
    }
    let role = Role::parse(&b.role)
        .filter(|r| *r != Role::Owner)
        .ok_or_else(|| bad("Rôle invalide."))?;
    check_len("E-mail", &b.email, 3, 200)?;
    let token = random_token();
    sqlx::query("INSERT INTO invitations (studio_id, email, role, token_hash) VALUES (?, ?, ?, ?)")
        .bind(sid)
        .bind(b.email.trim().to_lowercase())
        .bind(role.as_str())
        .bind(sha256_hex(&token))
        .execute(&st.db)
        .await?;
    let mut mailed = false;
    if crate::mail::configured() {
        let sname: String = sqlx::query_scalar("SELECT name FROM studios WHERE id = ?")
            .bind(sid)
            .fetch_one(&st.db)
            .await?;
        let link = format!("{}/invitation/{token}", crate::mail::public_url());
        // Pendant la bêta (#952) : se connecter, ou demander l'accès à la bêta pour créer son compte.
        let comment = if crate::billing::beta_en_cours() {
            format!("Pour accepter l’invitation, ouvrez ce lien (valable 7 jours) :\n{link}\n\nVous avez déjà un compte POP : connectez-vous, l’invitation est acceptée aussitôt.\nPas encore de compte : POP est en bêta, demandez l’accès à la bêta depuis ce lien avec cette adresse e-mail. L’invitation sera acceptée à la création de votre compte.")
        } else {
            format!("Pour accepter l’invitation, ouvrez ce lien (valable 7 jours) :\n{link}")
        };
        mailed = crate::mail::send(b.email.trim(), &format!("{} vous invite dans {sname} sur POP", u.name), &format!("Bonjour,\n\n{} vous invite à rejoindre le studio {sname} sur POP.\n\n{comment}\n\nL’équipe POP", u.name)).await.is_ok();
    }
    Ok(Json(
        json!({ "token": token, "link": format!("/invitation/{token}"), "mailed": mailed }),
    ))
}

pub async fn accept_invite_for(st: &AppState, user_id: i64, token: &str) -> Result<i64, AppError> {
    let row: Option<(i64, i64, String)> = sqlx::query_as(
        "SELECT id, studio_id, role FROM invitations WHERE token_hash = ? AND accepted_at IS NULL AND created_at > datetime('now', '-7 days')",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&st.db)
    .await?;
    let (iid, sid, role) = row.ok_or_else(|| bad("Invitation invalide ou expirée."))?;
    sqlx::query("INSERT OR IGNORE INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)")
        .bind(sid)
        .bind(user_id)
        .bind(role)
        .execute(&st.db)
        .await?;
    sqlx::query("UPDATE invitations SET accepted_at = datetime('now') WHERE id = ?")
        .bind(iid)
        .execute(&st.db)
        .await?;
    Ok(sid)
}

/// Inscription par le lien d'accès de la bêta (#952) : accepte les invitations en attente pour l'adresse du compte,
/// envoyées depuis 30 jours au plus (durée d'un lien d'accès : la demande peut attendre plus que les 7 jours d'un lien
/// d'invitation). Renvoie le nombre d'invitations acceptées.
pub async fn accept_invites_by_email(st: &AppState, user_id: i64) -> Result<usize, AppError> {
    let rows: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT i.id, i.studio_id, i.role FROM invitations i JOIN users u ON u.id = ? AND lower(u.email) = lower(i.email)
          WHERE i.accepted_at IS NULL AND i.created_at > datetime('now', '-30 days') ORDER BY i.id",
    )
    .bind(user_id)
    .fetch_all(&st.db)
    .await?;
    for (iid, sid, role) in &rows {
        sqlx::query(
            "INSERT OR IGNORE INTO memberships (studio_id, user_id, role) VALUES (?, ?, ?)",
        )
        .bind(sid)
        .bind(user_id)
        .bind(role)
        .execute(&st.db)
        .await?;
        sqlx::query("UPDATE invitations SET accepted_at = datetime('now') WHERE id = ?")
            .bind(iid)
            .execute(&st.db)
            .await?;
    }
    Ok(rows.len())
}

#[derive(Deserialize)]
pub struct InviteInfoQ {
    token: String,
}

/// `GET /api/invitations/info?token=` (#952), sans compte : studio et adresse invitée, et bêta en cours, pour la page
/// /invitation (se connecter, ou demander l'accès à la bêta avec l'adresse préremplie). Le jeton est le secret.
pub async fn invite_info(
    State(st): State<AppState>,
    crate::security::ClientIp(ip): crate::security::ClientIp,
    Query(q): Query<InviteInfoQ>,
) -> ApiResult<Value> {
    crate::auth::rate_limit(&st, &format!("ip:invinfo:{ip}"))?;
    let r: Option<(String, String)> = sqlx::query_as(
        "SELECT i.email, s.name FROM invitations i JOIN studios s ON s.id = i.studio_id
          WHERE i.token_hash = ? AND i.accepted_at IS NULL AND i.created_at > datetime('now', '-7 days')",
    )
    .bind(sha256_hex(&q.token))
    .fetch_optional(&st.db)
    .await?;
    let (email, studio) = r.ok_or_else(|| bad("Invitation invalide ou expirée."))?;
    Ok(Json(
        json!({ "email": email, "studio": studio, "beta": crate::billing::beta_en_cours() }),
    ))
}

#[derive(Deserialize)]
pub struct AcceptIn {
    token: String,
}

pub async fn accept_invite(
    State(st): State<AppState>,
    u: AuthUser,
    Json(b): Json<AcceptIn>,
) -> ApiResult<Value> {
    let sid = accept_invite_for(&st, u.id, &b.token).await?;
    Ok(Json(json!({ "studio_id": sid })))
}

pub async fn maps_summary(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    studio_role(&st, &u, sid).await?;
    let maps: Vec<(i64, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, genre, status, release_date FROM maps WHERE studio_id = ? ORDER BY id",
    )
    .bind(sid)
    .fetch_all(&st.db)
    .await?;
    let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memberships WHERE studio_id = ?")
        .bind(sid)
        .fetch_one(&st.db)
        .await?;
    let mut out = vec![];
    for (id, name, genre, status, rd) in maps {
        let (total, done): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COALESCE(SUM(status = 'done'), 0) FROM tasks WHERE map_id = ?",
        )
        .bind(id)
        .fetch_one(&st.db)
        .await?;
        let last: Option<(String, i64, i64)> = sqlx::query_as("SELECT month, engagement_cents, sales_cents FROM revenues WHERE map_id = ? ORDER BY month DESC LIMIT 1").bind(id).fetch_optional(&st.db).await?;
        let activity: Option<String> =
            sqlx::query_scalar("SELECT MAX(at) FROM activity WHERE map_id = ?")
                .bind(id)
                .fetch_one(&st.db)
                .await?;
        out.push(json!({
            "id": id, "name": name, "genre": genre, "status": status, "release_date": rd, "members": members,
            "tasks": total, "done": done, "progress": if total > 0 { done * 100 / total } else { 0 },
            "last_month": last.as_ref().map(|l| l.0.clone()), "last_gains_cents": last.map(|l| l.1 + l.2).unwrap_or(0),
            "last_activity": activity
        }));
    }
    Ok(Json(json!(out)))
}

// ---------- Intégrations ----------

const SECRET_MASK: &str = "••••••••";

pub async fn integrations(
    State(st): State<AppState>,
    u: AuthUser,
    Path(sid): Path<i64>,
) -> ApiResult<Value> {
    let role = studio_role(&st, &u, sid).await?;
    let rows: Vec<(String, i64, String)> =
        sqlx::query_as("SELECT kind, enabled, config FROM integrations WHERE studio_id = ?")
            .bind(sid)
            .fetch_all(&st.db)
            .await?;
    let mut out = serde_json::Map::new();
    for kind in [
        "discord", "github", "lore", "apify", "youtube", "reddit", "x",
    ] {
        let r = rows.iter().find(|r| r.0 == kind);
        let mut cfg: Value = r
            .map(|r| serde_json::from_str(&r.2).unwrap_or(json!({})))
            .unwrap_or(json!({}));
        if role < Role::Admin {
            cfg = json!({});
        }
        // Les secrets ne repartent jamais vers le navigateur.
        for k in ["bot_token", "token", "key"] {
            if cfg
                .get(k)
                .and_then(|v| v.as_str())
                .map(|v| !v.is_empty())
                .unwrap_or(false)
                && !(kind == "lore" && k == "token")
            {
                cfg[k] = json!(SECRET_MASK);
            }
        }
        out.insert(
            kind.into(),
            json!({ "enabled": r.map(|r| r.1 == 1).unwrap_or(false), "config": cfg }),
        );
    }
    Ok(Json(Value::Object(out)))
}

#[derive(Deserialize)]
pub struct IntegIn {
    enabled: bool,
    config: Option<Value>,
}

pub async fn set_integration(
    State(st): State<AppState>,
    u: AuthUser,
    Path((sid, kind)): Path<(i64, String)>,
    Json(b): Json<IntegIn>,
) -> ApiResult<Value> {
    if studio_role(&st, &u, sid).await? < Role::Admin {
        return Err(AppError::Forbidden);
    }
    if ![
        "discord", "github", "lore", "apify", "youtube", "reddit", "x",
    ]
    .contains(&kind.as_str())
    {
        return Err(AppError::NotFound);
    }
    let mut cfg = b.config.unwrap_or(json!({}));
    if !cfg.is_object() {
        return Err(bad("Configuration invalide."));
    }
    // Secrets masqués côté navigateur : on garde la valeur enregistrée.
    let old: Option<String> =
        sqlx::query_scalar("SELECT config FROM integrations WHERE studio_id = ? AND kind = ?")
            .bind(sid)
            .bind(&kind)
            .fetch_optional(&st.db)
            .await?;
    let old: Value = old
        .and_then(|o| serde_json::from_str(&o).ok())
        .unwrap_or(json!({}));
    for k in ["bot_token", "token", "last_report", "secret", "key"] {
        let masked = cfg.get(k).and_then(|v| v.as_str()) == Some(SECRET_MASK)
            || (cfg.get(k).is_none() && old.get(k).is_some());
        if masked && !(kind == "lore" && k == "token") {
            cfg[k] = old.get(k).cloned().unwrap_or(json!(""));
        }
    }
    if kind == "github"
        && cfg
            .get("secret")
            .and_then(|t| t.as_str())
            .map(|t| t.is_empty())
            .unwrap_or(true)
    {
        cfg["secret"] = json!(random_token());
    }
    // Jeton du webhook Lore généré côté serveur.
    if kind == "lore" && b.enabled && cfg.get("token").and_then(|t| t.as_str()).is_none() {
        cfg["token"] = json!(random_token());
    }
    sqlx::query("INSERT INTO integrations (studio_id, kind, enabled, config) VALUES (?, ?, ?, ?) ON CONFLICT(studio_id, kind) DO UPDATE SET enabled = excluded.enabled, config = excluded.config")
        .bind(sid)
        .bind(&kind)
        .bind(b.enabled as i64)
        .bind(cfg.to_string())
        .execute(&st.db)
        .await?;
    Ok(Json(json!({ "ok": true, "config": cfg })))
}

#[derive(Deserialize)]
pub struct HookQ {
    token: String,
}

#[derive(Deserialize)]
pub struct LoreHook {
    map_id: i64,
    user_email: String,
    action: String, // checkin | lock | unlock
    message: Option<String>,
    files: Option<Vec<String>>,
}

/// Webhook appelé par un script de check-in Lore / UEFN. « #15 » relie le check-in à la tâche 15,
/// « fini #15 » la passe à Fait.
pub async fn lore_hook(
    State(st): State<AppState>,
    Path(sid): Path<i64>,
    Query(q): Query<HookQ>,
    Json(b): Json<LoreHook>,
) -> ApiResult<Value> {
    let cfg: Option<(i64, String)> = sqlx::query_as(
        "SELECT enabled, config FROM integrations WHERE studio_id = ? AND kind = 'lore'",
    )
    .bind(sid)
    .fetch_optional(&st.db)
    .await?;
    let (enabled, cfg) = cfg.ok_or(AppError::Unauthorized)?;
    let cfg: Value = serde_json::from_str(&cfg)?;
    let expected = cfg["token"].as_str().unwrap_or("");
    if enabled != 1 || expected.is_empty() || sha256_hex(expected) != sha256_hex(&q.token) {
        return Err(AppError::Unauthorized);
    }
    let map_ok: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM maps WHERE id = ? AND studio_id = ?")
            .bind(b.map_id)
            .bind(sid)
            .fetch_optional(&st.db)
            .await?;
    map_ok.ok_or(AppError::NotFound)?;
    let user: Option<(i64, String)> = sqlx::query_as("SELECT u.id, u.name FROM users u JOIN memberships m ON m.user_id = u.id AND m.studio_id = ? WHERE u.email = ?")
        .bind(sid)
        .bind(b.user_email.trim().to_lowercase())
        .fetch_optional(&st.db)
        .await?;
    let (uid, uname) = user.ok_or_else(|| bad("Membre inconnu."))?;
    let msg = b.message.unwrap_or_default();
    let num: Option<i64> = msg.split('#').nth(1).and_then(|s| {
        s.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .ok()
    });
    let files = b.files.unwrap_or_default();
    match b.action.as_str() {
        "lock" => {
            for f in &files {
                sqlx::query("INSERT INTO file_locks (map_id, path, user_id, task_number) VALUES (?, ?, ?, ?) ON CONFLICT(map_id, path) DO UPDATE SET user_id = excluded.user_id, task_number = excluded.task_number, since = datetime('now')")
                    .bind(b.map_id).bind(f).bind(uid).bind(num).execute(&st.db).await?;
            }
        }
        "unlock" => {
            for f in &files {
                sqlx::query("DELETE FROM file_locks WHERE map_id = ? AND path = ?")
                    .bind(b.map_id)
                    .bind(f)
                    .execute(&st.db)
                    .await
                    .ok();
            }
        }
        _ => {
            for f in &files {
                sqlx::query("DELETE FROM file_locks WHERE map_id = ? AND path = ?")
                    .bind(b.map_id)
                    .bind(f)
                    .execute(&st.db)
                    .await
                    .ok();
            }
            // Un check-in fait dans Lore ou UEFN compte comme archivé, comme ceux passés par POP (#161).
            if !msg.trim().is_empty() {
                sqlx::query("INSERT INTO uefn_actions (map_id, user_id, source, action, args, summary, status) VALUES (?, ?, 'lore', 'lore_checkin', ?, ?, 'done')")
                    .bind(b.map_id)
                    .bind(uid)
                    .bind(json!({ "message": msg.trim() }).to_string())
                    .bind(format!("Archivage Lore : {}", msg.trim().chars().take(280).collect::<String>()))
                    .execute(&st.db)
                    .await?;
                crate::tasks::close_from_checkin(&st, b.map_id, uid, msg.trim()).await;
            }
            if let Some(n) = num {
                let tid: Option<(i64,)> =
                    sqlx::query_as("SELECT id FROM tasks WHERE map_id = ? AND number = ?")
                        .bind(b.map_id)
                        .bind(n)
                        .fetch_optional(&st.db)
                        .await?;
                if let Some((tid,)) = tid {
                    sqlx::query("INSERT INTO task_events (task_id, user_id, what, via) VALUES (?, ?, ?, 'Lore / UEFN')")
                        .bind(tid).bind(uid).bind(format!("Check-in : {}", files.join(", "))).execute(&st.db).await?;
                    if msg.to_lowercase().contains("fini") {
                        // Le message de ce check-in Lore vaut check-in pour une tâche UEFN (#127).
                        match crate::tasks::set_status_checked(
                            &st,
                            b.map_id,
                            tid,
                            uid,
                            "done",
                            "Lore / UEFN",
                            Some(&msg),
                            None,
                        )
                        .await
                        {
                            // Message qui ne commence pas par #N : la tâche UEFN reste ouverte, le check-in est noté.
                            Err(AppError::Conflict(_) | AppError::BadRequest(_)) => {}
                            r => r?,
                        }
                    }
                }
            }
            log_activity(
                &st,
                b.map_id,
                Some(uid),
                "checkin",
                &format!("Check-in Lore de {uname}"),
                &msg.chars().take(140).collect::<String>(),
            )
            .await?;
        }
    }
    crate::access::notify(&st, b.map_id, json!({ "t": "refresh", "what": "tasks" }));
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn compte(st: &AppState) -> AuthUser {
        let id: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('s@exemple.com', 'Sam', 'x') RETURNING id")
            .fetch_one(&st.db).await.unwrap();
        AuthUser {
            id,
            email: "s@exemple.com".into(),
            name: "Sam".into(),
            sid: String::new(),
        }
    }
    fn studio(map: Option<&str>) -> Json<NewStudio> {
        Json(NewStudio {
            name: "POP Studio".into(),
            map_name: map.map(Into::into),
            genre: Some("Tycoon".into()),
            release_date: None,
        })
    }
    async fn maps(st: &AppState, sid: i64) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM maps WHERE studio_id = ?")
            .bind(sid)
            .fetch_one(&st.db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn studio_avec_ou_sans_premiere_map() {
        let st = crate::test_state().await;
        let u = compte(&st).await;
        // Sans map (absente ou vide) : le studio existe, sans aucune map.
        for m in [None, Some("   ")] {
            let r = create_studio(State(st.clone()), u.clone(), studio(m))
                .await
                .unwrap()
                .0;
            assert!(r["map_id"].is_null());
            assert_eq!(maps(&st, r["studio_id"].as_i64().unwrap()).await, 0);
        }
        // Avec map : comme avant.
        let r = create_studio(State(st.clone()), u.clone(), studio(Some("VaultRush")))
            .await
            .unwrap()
            .0;
        assert!(r["map_id"].as_i64().is_some());
        assert_eq!(maps(&st, r["studio_id"].as_i64().unwrap()).await, 1);
        // Nom de map trop long : refusé.
        assert!(
            create_studio(State(st.clone()), u.clone(), studio(Some(&"x".repeat(61))))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn gratuit_studio_avec_map_refuse_sans_studio_vide() {
        // #925 : compte gratuit qui a déjà une map → refus clair, aucun studio créé.
        let st = crate::test_state().await;
        let u = compte(&st).await;
        sqlx::query("UPDATE users SET plan = 'starter', plan_source = 'trial', trial_until = NULL WHERE id = ?")
            .bind(u.id)
            .execute(&st.db)
            .await
            .unwrap();
        create_studio(State(st.clone()), u.clone(), studio(Some("Une")))
            .await
            .unwrap();
        let studios = |st: AppState| async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM studios")
                .fetch_one(&st.db)
                .await
                .unwrap()
        };
        let avant = studios(st.clone()).await;
        let e = create_studio(State(st.clone()), u.clone(), studio(Some("Deux")))
            .await
            .unwrap_err();
        assert!(format!("{e:?}").contains("gratuit_une_map"), "{e:?}");
        assert_eq!(studios(st.clone()).await, avant, "aucun studio vide");
        // Sans map, le studio reste possible ; avec Forge Pro, la map aussi.
        create_studio(State(st.clone()), u.clone(), studio(None))
            .await
            .unwrap();
        sqlx::query("UPDATE users SET plan = 'pro', plan_source = 'manual' WHERE id = ?")
            .bind(u.id)
            .execute(&st.db)
            .await
            .unwrap();
        create_studio(State(st.clone()), u.clone(), studio(Some("Deux")))
            .await
            .unwrap();
    }
}

/// #952 : pendant la bêta, une invitation de studio = se connecter, ou créer son compte par la demande d'accès.
#[cfg(test)]
mod tests_invitation_beta {
    use super::*;
    use crate::security::ClientIp;
    use axum::http::HeaderMap;
    use axum_extra::extract::cookie::CookieJar;

    const IP: &str = "203.0.113.52";
    const PW: &str = "Secret-de-test-952-solide";

    /// Un studio dont `chef@exemple.com` est propriétaire, et une invitation de ce studio à `email`.
    async fn studio_et_invitation(st: &AppState, email: &str) -> (i64, String) {
        let id: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, email_verified_at) VALUES ('chef@exemple.com', 'Chef', 'x', datetime('now')) RETURNING id")
            .fetch_one(&st.db).await.unwrap();
        let chef = AuthUser {
            id,
            email: "chef@exemple.com".into(),
            name: "Chef".into(),
            sid: String::new(),
        };
        sqlx::query("INSERT INTO studios (id, name) VALUES (52, 'Studio 952')")
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO memberships (studio_id, user_id, role) VALUES (52, ?, 'owner')")
            .bind(id)
            .execute(&st.db)
            .await
            .unwrap();
        let r = invite(
            State(st.clone()),
            chef,
            Path(52),
            Json(InviteIn {
                email: email.into(),
                role: "member".into(),
            }),
        )
        .await
        .unwrap()
        .0;
        (52, r["token"].as_str().unwrap().to_string())
    }
    async fn membre(st: &AppState, sid: i64, email: &str) -> bool {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM memberships m JOIN users u ON u.id = m.user_id WHERE m.studio_id = ? AND u.email = ?")
            .bind(sid).bind(email).fetch_one(&st.db).await.unwrap()
            > 0
    }
    async fn inscrire(st: &AppState, body: Value) -> Result<Value, AppError> {
        crate::auth::register(
            State(st.clone()),
            ClientIp(IP.into()),
            HeaderMap::new(),
            CookieJar::new(),
            Json(serde_json::from_value(body).unwrap()),
        )
        .await
        .map(|(_, Json(v))| v)
    }

    /// Critère 1 : une adresse qui a un compte se connecte, l'invitation est acceptée et le studio apparaît.
    #[tokio::test]
    async fn compte_existant_se_connecte() {
        let st = crate::test_state().await;
        let (sid, tok) = studio_et_invitation(&st, "lea@exemple.com").await;
        let uid: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash, email_verified_at) VALUES ('lea@exemple.com', 'Léa', ?, datetime('now')) RETURNING id")
            .bind(crate::auth::hash_password(PW).unwrap()).fetch_one(&st.db).await.unwrap();
        // La page /invitation lit le studio et l'adresse sans compte.
        let info = invite_info(
            State(st.clone()),
            ClientIp(IP.into()),
            Query(InviteInfoQ { token: tok.clone() }),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(info["email"], "lea@exemple.com");
        assert_eq!(info["studio"], "Studio 952");
        crate::auth::login(
            State(st.clone()),
            ClientIp(IP.into()),
            HeaderMap::new(),
            CookieJar::new(),
            Json(
                serde_json::from_value(json!({ "email": "lea@exemple.com", "password": PW }))
                    .unwrap(),
            ),
        )
        .await
        .unwrap();
        let u = AuthUser {
            id: uid,
            email: "lea@exemple.com".into(),
            name: "Léa".into(),
            sid: String::new(),
        };
        let r = accept_invite(State(st.clone()), u, Json(AcceptIn { token: tok }))
            .await
            .unwrap()
            .0;
        assert_eq!(r["studio_id"], sid);
        assert!(membre(&st, sid, "lea@exemple.com").await);
    }

    /// Critère 2 : sans compte, pendant la bêta, l'invitation seule est refusée ; la demande d'accès puis le lien
    /// d'accès créent un compte bêta (maps illimitées) et membre du studio.
    #[tokio::test]
    async fn sans_compte_passe_par_la_beta() {
        assert!(crate::billing::beta_en_cours(), "POP_BETA n'est pas à 0");
        let st = crate::test_state().await;
        let (sid, tok) = studio_et_invitation(&st, "Max@Exemple.com").await;
        let e = inscrire(&st, json!({ "email": "max@exemple.com", "name": "Max", "password": PW, "invite": tok, "accept_terms": true }))
            .await
            .unwrap_err();
        assert!(
            matches!(&e, AppError::BadRequest(m) if m == crate::admin::INVITE_BETA),
            "{e:?}"
        );
        let comptes: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE email = 'max@exemple.com'")
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert_eq!(comptes, 0);
        // Demande d'accès à la bêta, avec l'adresse invitée.
        crate::admin::join(
            State(st.clone()),
            ClientIp(IP.into()),
            Json(
                serde_json::from_value(json!({ "email": "max@exemple.com", "name": "Max" }))
                    .unwrap(),
            ),
        )
        .await
        .unwrap();
        let statut: String =
            sqlx::query_scalar("SELECT status FROM waitlist WHERE email = 'max@exemple.com'")
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert_eq!(statut, "pending");
        // L'équipe valide la demande : un lien d'accès.
        sqlx::query("UPDATE waitlist SET status = 'approved', token_hash = ?, decided_at = datetime('now') WHERE email = 'max@exemple.com'")
            .bind(sha256_hex("acces-952")).execute(&st.db).await.unwrap();
        // Le lien d'accès, sans le jeton d'invitation : l'invitation est retrouvée par l'adresse.
        let r = inscrire(&st, json!({ "email": "max@exemple.com", "name": "Max", "password": PW, "access": "acces-952", "accept_terms": true }))
            .await
            .unwrap();
        let uid = r["id"].as_i64().unwrap();
        assert!(membre(&st, sid, "max@exemple.com").await);
        assert!(crate::billing::user_beta(&st, uid).await.unwrap());
        assert_eq!(crate::billing::limite_maps(&st, uid).await.unwrap(), None);
        let acceptee: Option<String> =
            sqlx::query_scalar("SELECT accepted_at FROM invitations WHERE token_hash = ?")
                .bind(sha256_hex(&tok))
                .fetch_one(&st.db)
                .await
                .unwrap();
        assert!(acceptee.is_some());
        // Lien d'accès et jeton d'invitation ensemble (page /invitation) : marche aussi.
        sqlx::query("INSERT INTO waitlist (email, name, status, token_hash, decided_at) VALUES ('zoe@exemple.com', 'Zoé', 'approved', ?, datetime('now'))")
            .bind(sha256_hex("acces-952b")).execute(&st.db).await.unwrap();
        let tok2 = random_token();
        sqlx::query("INSERT INTO invitations (studio_id, email, role, token_hash) VALUES (?, 'zoe@exemple.com', 'member', ?)")
            .bind(sid).bind(sha256_hex(&tok2)).execute(&st.db).await.unwrap();
        inscrire(&st, json!({ "email": "zoe@exemple.com", "name": "Zoé", "password": PW, "access": "acces-952b", "invite": tok2, "accept_terms": true }))
            .await
            .unwrap();
        assert!(membre(&st, sid, "zoe@exemple.com").await);
    }

    /// Critère 3 : après la bêta (POP_BETA=0), l'invitation suffit pour s'inscrire, comme avant.
    #[tokio::test]
    async fn apres_la_beta_invitation_directe() {
        let st = crate::test_state().await;
        let (sid, tok) = studio_et_invitation(&st, "noe@exemple.com").await;
        let w =
            crate::admin::signup_allowed_beta(&st, "noe@exemple.com", IP, Some(&tok), None, false)
                .await
                .unwrap();
        assert_eq!(w, None);
        // Pendant la bêta, la même demande est refusée.
        assert!(crate::admin::signup_allowed_beta(
            &st,
            "noe@exemple.com",
            IP,
            Some(&tok),
            None,
            true
        )
        .await
        .is_err());
        let uid: i64 = sqlx::query_scalar("INSERT INTO users (email, name, password_hash) VALUES ('noe@exemple.com', 'Noé', 'x') RETURNING id")
            .fetch_one(&st.db).await.unwrap();
        assert_eq!(accept_invite_for(&st, uid, &tok).await.unwrap(), sid);
        assert!(membre(&st, sid, "noe@exemple.com").await);
    }
}
