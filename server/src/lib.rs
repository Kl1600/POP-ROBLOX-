// Liste des outils MCP (json! imbriqués) : au-delà de la limite par défaut de 128 expansions.
#![recursion_limit = "256"]
/// Requête SQL assemblée avec `format!` à partir de morceaux écrits dans le code (constantes, noms de tables) :
/// jamais de saisie de l'utilisateur, les valeurs passent toujours par `bind` (sqlx 0.9, #28).
#[macro_export]
macro_rules! sql {
    ($($t:tt)*) => {
        sqlx::AssertSqlSafe(format!($($t)*))
    };
}
mod access;
mod account;
mod agents;
mod aide_forge;
mod apprendre;
mod assets;
mod audit_habillage;
mod auth;
mod blender_biblio;
mod boards;
mod brief;
mod captures;
mod catalog;
mod catalogue_assets;
mod checks;
mod construire;
mod courante;
mod device_configs;
mod devices;
mod engine;
mod error;
mod faisabilite;
mod fil;
mod guide;
mod habillage;
mod integrations;
mod lancement;
mod launch;
mod library;
mod link;
mod local;
mod lots;
mod mail;
mod manage;
mod mcp;
mod mcp_sse;
mod messages;
mod miniature;
mod modulaire;
mod oauth;
mod orchestre;
mod ordre;
mod pages;
mod ping;
mod plan;
mod plan2d;
mod plan_blockout;
mod plan_image;
mod questions;
mod ranger;
mod resume;
mod retours;
mod roblox;
mod roles;
mod s3;
mod scenarios;
mod security;
mod skills;
mod studio;
mod studio3d;
mod suggestions;
mod tasks;
mod terrain;
mod uefn;
mod verify;
mod verse;
mod widgets;
mod ws;

use axum::{
    body::Body,
    extract::{Path, State},
    http::{Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
    Json, Router,
};
use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};
use tower_http::{
    limit::RequestBodyLimitLayer,
    services::{ServeDir, ServeFile},
};

#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::SqlitePool,
    pub hub: Arc<ws::Hub>,
    pub limiter: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    pub board_lock: Arc<tokio::sync::Mutex<()>>,
    pub secure_cookies: bool,
    pub dummy_hash: String,
    pub relays: Arc<uefn::RelayHub>,
    pub http: reqwest::Client,
    /// Clé Open Cloud (trousseau) et adresse d'Open Cloud (#4).
    pub roblox: Arc<roblox::Roblox>,
}

/// État d'application pour les tests de routes : base SQLite en mémoire, migrations appliquées.
#[cfg(test)]
pub async fn test_state() -> AppState {
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            <SqliteConnectOptions as std::str::FromStr>::from_str("sqlite::memory:")
                .unwrap()
                .foreign_keys(true),
        )
        .await
        .unwrap();
    sqlx::migrate!("./migrations").run(&db).await.unwrap();
    AppState {
        db,
        hub: Arc::new(ws::Hub::default()),
        limiter: Arc::new(Mutex::new(HashMap::new())),
        board_lock: Arc::new(tokio::sync::Mutex::new(())),
        secure_cookies: false,
        dummy_hash: auth::hash_password("mot-de-passe-factice").unwrap(),
        relays: Arc::new(uefn::RelayHub::default()),
        http: reqwest::Client::new(),
        roblox: Arc::new(roblox::Roblox::memoire("http://127.0.0.1:9")),
    }
}

/// Protection CSRF : toute requête qui modifie des données doit porter l'en-tête « X-POP: 1 »,
/// qu'un autre site ne peut pas ajouter sans autorisation CORS (que l'on ne donne jamais).
/// CORS des points publics de connexion des IA (#285) : sans cookie, donc sans risque pour les comptes.
async fn cors_public(req: Request<Body>, next: Next) -> Response {
    if !oauth::is_public_path(req.uri().path()) {
        return next.run(req).await;
    }
    let mut res = if req.method() == Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(req).await
    };
    let h = res.headers_mut();
    h.insert("access-control-allow-origin", "*".parse().unwrap());
    h.insert(
        "access-control-allow-methods",
        "GET, POST, OPTIONS".parse().unwrap(),
    );
    h.insert(
        "access-control-allow-headers",
        "authorization, content-type, mcp-protocol-version, mcp-session-id"
            .parse()
            .unwrap(),
    );
    h.insert(
        "access-control-expose-headers",
        "www-authenticate, mcp-session-id".parse().unwrap(),
    );
    res
}

async fn csrf(req: Request<Body>, next: Next) -> Response {
    let m = req.method().clone();
    // HTTPS forcé : derrière le proxy (Caddy, Nginx, Cloudflare…), une requête arrivée en http est renvoyée en https.
    if https_mode() {
        let proto = req
            .headers()
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if proto.eq_ignore_ascii_case("http") {
            let host = req
                .headers()
                .get("host")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            if !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
            {
                let pq = req
                    .uri()
                    .path_and_query()
                    .map(|x| x.as_str().to_string())
                    .unwrap_or_else(|| "/".into());
                return axum::response::Redirect::permanent(&format!("https://{host}{pq}"))
                    .into_response();
            }
        }
    }
    let path = req.uri().path().to_string();
    if m != Method::GET
        && m != Method::HEAD
        && m != Method::OPTIONS
        && !path.starts_with("/api/hooks/")
        && !path.starts_with("/api/relay/")
        && path != "/mcp"
        && path != "/messages"
        && !(path.starts_with("/oauth/") && path != "/oauth/authorize")
    {
        let ok = req.headers().get("x-pop").and_then(|v| v.to_str().ok()) == Some("1");
        if !ok {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({ "error": "Requête refusée (CSRF)." })),
            )
                .into_response();
        }
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert("x-content-type-options", "nosniff".parse().unwrap());
    h.insert("x-frame-options", "DENY".parse().unwrap());
    h.insert("referrer-policy", "same-origin".parse().unwrap());
    h.insert(
        "permissions-policy",
        "camera=(), microphone=(), geolocation=(), payment=()"
            .parse()
            .unwrap(),
    );
    h.insert("cross-origin-opener-policy", "same-origin".parse().unwrap());
    // Politique de contenu : scripts uniquement de POP, aucune intégration de POP dans un autre site.
    h.insert("content-security-policy", csp().parse().unwrap());
    if https_mode() {
        h.insert(
            "strict-transport-security",
            "max-age=63072000; includeSubDomains".parse().unwrap(),
        );
    }
    // Pas de mise en cache des réponses de l'API (données personnelles), sauf les vignettes relayées.
    if path.starts_with("/api/") && path != "/api/img" {
        h.insert("cache-control", "no-store".parse().unwrap());
    }
    // Fichiers de l'interface : ceux de /assets/ portent leur empreinte dans leur nom et ne changent jamais ; tout
    // le reste (index.html, pages, téléchargements) est revalidé à chaque visite. Sans cela, après une mise à jour,
    // un navigateur garde l'ancien index.html qui réclame des fichiers supprimés : page blanche.
    else if !h.contains_key("cache-control") {
        let v = if path.starts_with("/assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        h.insert("cache-control", v.parse().unwrap());
    }
    res
}

/// Production en HTTPS : `POP_SECURE_COOKIES=1`, ou une adresse publique en `https://`.
pub fn https_mode() -> bool {
    std::env::var("POP_SECURE_COOKIES")
        .map(|v| v == "1")
        .unwrap_or(false)
        || mail::public_url().starts_with("https://")
}

/// Rapport du soir (texte prêt à poster sur Discord).
async fn report(
    State(st): State<AppState>,
    u: auth::AuthUser,
    Path(mid): Path<i64>,
) -> Result<Json<Value>, error::AppError> {
    access::map_ctx(&st, &u, mid).await?;
    Ok(Json(json!({ "text": report_text(&st, mid).await? })))
}

pub async fn report_text(st: &AppState, mid: i64) -> Result<String, error::AppError> {
    let st = st.clone();
    let (name,): (String,) = sqlx::query_as("SELECT name FROM maps WHERE id = ?")
        .bind(mid)
        .fetch_one(&st.db)
        .await?;
    let done: Vec<(i64, String)> = sqlx::query_as("SELECT number, title FROM tasks WHERE map_id = ? AND status = 'done' AND done_at >= date('now') ORDER BY number").bind(mid).fetch_all(&st.db).await?;
    let (doing, blocked): (i64, i64) = sqlx::query_as("SELECT COALESCE(SUM(status = 'doing'), 0), COALESCE(SUM(status = 'blocked'), 0) FROM tasks WHERE map_id = ?").bind(mid).fetch_one(&st.db).await?;
    let next: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT t.number, t.title, u.name FROM tasks t LEFT JOIN users u ON u.id = t.assignee_id WHERE t.map_id = ? AND t.status IN ('todo', 'doing') AND t.planned_day <= date('now', '+1 day') ORDER BY t.planned_day, t.number LIMIT 5",
    )
    .bind(mid)
    .fetch_all(&st.db)
    .await?;
    let ms: Option<(String, String)> = sqlx::query_as("SELECT title, date FROM milestones WHERE map_id = ? AND date >= date('now') ORDER BY date LIMIT 1").bind(mid).fetch_optional(&st.db).await?;
    let mut t = format!("**Rapport du soir · {name}**\n");
    t.push_str(&format!(
        "Fait aujourd'hui ({}) : {}\n",
        done.len(),
        if done.is_empty() {
            "rien".into()
        } else {
            done.iter()
                .map(|(n, x)| format!("#{n} {x}"))
                .collect::<Vec<_>>()
                .join(" · ")
        }
    ));
    t.push_str(&format!("En cours : {doing} · Bloqué : {blocked}\n"));
    t.push_str(&format!(
        "Demain : {}\n",
        next.iter()
            .map(|(n, x, w)| format!("#{n} {x} ({})", w.clone().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(" · ")
    ));
    if let Some((title, date)) = ms {
        t.push_str(&format!("Prochain objectif : {title}, {date}\n"));
    }
    Ok(t)
}

fn api() -> Router<AppState> {
    Router::new()
        .route("/api/auth/login", post(auth::login))
        .route("/api/local", get(local::etat))
        .route("/api/local/entrer", get(local::entrer))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/forge-jeton", post(auth::forge_jeton))
        .route("/api/auth/forge-reprise", post(auth::forge_reprise))
        .route("/api/auth/forgot", post(account::forgot))
        .route("/api/auth/reset", post(account::reset))
        .route("/api/me/profile", post(account::update_profile))
        .route("/api/me/password", post(account::change_password))
        .route("/api/notifications", get(account::notifications))
        .route("/api/notifications/read", post(account::read_notifications))
        .route(
            "/api/studios/{sid}/members/{uid}/reset-link",
            post(account::admin_reset_link),
        )
        .route("/api/maps/{mid}/search", get(account::search))
        .route("/api/me", get(auth::me).delete(manage::delete_me))
        .route("/api/me/ui-prefs", put(auth::set_ui_prefs))
        .route("/api/me/current-map", put(courante::changer))
        .route("/api/me/export", get(manage::export_me))
        .route(
            "/api/studios/{sid}",
            patch(manage::rename_studio).delete(manage::delete_studio),
        )
        .route(
            "/api/studios/{sid}/ia-supprime",
            get(manage::ia_supprime).put(manage::changer_ia_supprime),
        )
        .route(
            "/api/studios/{sid}/creator-space",
            get(ranger::espace_studio).put(ranger::changer_espace_studio),
        )
        .route("/api/me/a-ranger", get(ranger::liste))
        .route("/api/me/a-ranger/solo", post(ranger::laisser_solo))
        .route("/api/me/creator-space", put(ranger::mon_espace))
        .route("/api/studios/{sid}/transfer", post(manage::transfer))
        .route("/api/studios/{sid}/relay/code", post(link::code))
        .route("/api/studios/{sid}/link-status", get(link::studio_status))
        .route("/api/studios/{sid}/skip-uefn", post(link::skip))
        .route("/api/relay/pair-studio", post(link::pair_studio))
        .route("/api/relay/discover", post(link::discover))
        .route("/api/studios/{sid}/leave", post(manage::leave))
        .route("/api/studios/{sid}/export", get(manage::export_studio))
        .route(
            "/api/invitations/{id}",
            axum::routing::delete(manage::cancel_invite),
        )
        .route("/api/studios", post(studio::create_studio))
        .route(
            "/api/studios/{sid}/maps",
            post(studio::create_map).get(studio::maps_summary),
        )
        .route("/api/maps/{mid}/move", post(studio::move_map))
        .route("/api/studios/{sid}/members", get(studio::members))
        .route(
            "/api/studios/{sid}/members/{uid}",
            patch(studio::update_member).delete(studio::remove_member),
        )
        .route("/api/studios/{sid}/invitations", post(studio::invite))
        .route("/api/invitations/accept", post(studio::accept_invite))
        .route("/api/invitations/info", get(studio::invite_info))
        .route("/api/studios/{sid}/integrations", get(studio::integrations))
        .route(
            "/api/studios/{sid}/integrations/{kind}",
            put(studio::set_integration),
        )
        .route("/api/hooks/lore/{sid}", post(studio::lore_hook))
        .route("/api/hooks/discord/{sid}", post(integrations::discord_hook))
        .route("/api/hooks/github/{sid}", post(integrations::github_hook))
        .route(
            "/api/studios/{sid}/discord/send",
            post(integrations::discord_send),
        )
        .route(
            "/api/studios/{sid}/discord/register",
            post(integrations::discord_register),
        )
        .route(
            "/api/studios/{sid}/github/sync",
            post(integrations::github_sync),
        )
        .route(
            "/api/maps/{mid}",
            patch(studio::update_map).delete(manage::delete_map),
        )
        .route("/api/maps/{mid}/ws", get(ws::ws_handler))
        .route("/api/maps/{mid}/overview", get(plan::overview))
        .route("/api/auth/verify-email", post(verify::verify))
        .route("/api/me/verify-email/resend", post(verify::resend))
        .route("/api/me/security", get(security::overview))
        .route("/api/me/first-password", post(account::first_password))
        .route("/api/me/sessions/{id}", delete(security::revoke_session))
        .route(
            "/api/me/sessions/close-others",
            post(security::revoke_others),
        )
        .route(
            "/api/admin/miniatures",
            // Image en base64 de 10 Mo au plus (#810) : au-delà des 2 Mo que JSON accepte par défaut.
            get(miniature::liste)
                .post(miniature::ajouter)
                .layer(axum::extract::DefaultBodyLimit::max(miniature::CORPS_MAX)),
        )
        .route("/api/admin/miniatures/{id}", delete(miniature::retirer))
        .route("/api/maps/{mid}/miniatures", get(miniature::de_la_map))
        .route(
            "/api/maps/{mid}/miniatures/demandes",
            post(miniature::demander),
        )
        .route(
            "/api/maps/{mid}/miniatures/{id}/utiliser",
            post(miniature::utiliser),
        )
        .route("/api/maps/{mid}/apprendre", get(apprendre::liste))
        .route(
            "/api/maps/{mid}/apprendre/verse",
            post(apprendre::ajouter_verse),
        )
        .route(
            "/api/maps/{mid}/apprendre/verse/ignorer",
            post(apprendre::ignorer_verse),
        )
        .route(
            "/api/maps/{mid}/apprendre/lecons/{id}/valider",
            post(apprendre::valider),
        )
        .route(
            "/api/maps/{mid}/apprendre/lecons/{id}/refuser",
            post(apprendre::refuser),
        )
        .route("/api/maps/{mid}/studio3d", get(studio3d::liste))
        .route(
            "/api/maps/{mid}/studio3d/demandes",
            post(studio3d::demander),
        )
        .route(
            "/api/maps/{mid}/studio3d/{id}/apercu",
            get(studio3d::apercu),
        )
        .route(
            "/api/maps/{mid}/studio3d/{id}/accepter",
            post(studio3d::accepter),
        )
        .route(
            "/api/maps/{mid}/studio3d/{id}/refuser",
            post(studio3d::refuser),
        )
        .route("/api/maps/{mid}/guide", get(guide::guide))
        .route("/api/maps/{mid}/guide/ask", get(guide::ask))
        .route("/api/maps/{mid}/report", get(report))
        .route("/api/roblox/compte", get(roblox::routes::compte))
        .route(
            "/api/roblox/fonctions",
            put(roblox::routes::changer_fonctions),
        )
        .route(
            "/api/roblox/cle",
            post(roblox::routes::enregistrer_cle).delete(roblox::routes::supprimer_cle),
        )
        .route(
            "/api/roblox/cle/verifier",
            post(roblox::routes::verifier_cle),
        )
        .route("/api/roblox/journal", get(roblox::routes::journal))
        .route(
            "/api/roblox/journal/{id}/annuler",
            post(roblox::routes::annuler),
        )
        .route(
            "/api/maps/{mid}/roblox",
            get(roblox::routes::lien)
                .put(roblox::routes::changer_lien)
                .delete(roblox::routes::retirer_lien),
        )
        // Tâches
        .route(
            "/api/maps/{mid}/tasks",
            get(tasks::list).post(tasks::create),
        )
        .route("/api/maps/{mid}/retours/analyse", post(retours::analyse))
        .route("/api/maps/{mid}/people", get(tasks::people))
        .route("/api/maps/{mid}/locks", get(tasks::locks))
        .route(
            "/api/tasks/{tid}",
            get(tasks::detail)
                .patch(tasks::update)
                .delete(tasks::delete),
        )
        .route("/api/tasks/{tid}/status", post(tasks::set_status))
        .route("/api/tasks/{tid}/subtasks", post(tasks::add_subtask))
        .route("/api/tasks/{tid}/comments", post(tasks::comment))
        .route("/api/subtasks/{id}", patch(tasks::toggle_subtask))
        // Pages
        .route("/api/page-templates", get(pages::templates))
        .route("/api/maps/{mid}/pages/import", post(pages::import_md))
        .route(
            "/api/maps/{mid}/pages",
            get(pages::tree).post(pages::create),
        )
        .route(
            "/api/pages/{pid}",
            get(pages::get).patch(pages::update).delete(pages::delete),
        )
        .route("/api/pages/{pid}/versions", get(pages::versions))
        .route(
            "/api/pages/{pid}/versions/{vid}/restore",
            post(pages::restore),
        )
        .route("/api/pages/{pid}/proof", get(pages::proof))
        .route("/api/pages/{pid}/export.md", get(pages::export_md))
        .route(
            "/api/pages/{pid}/comments",
            get(pages::page_comments).post(pages::add_page_comment),
        )
        .route("/api/comments/{cid}/resolve", post(pages::resolve_comment))
        .route("/api/public/pages/{token}", get(pages::public_page))
        // Tableau blanc
        .route(
            "/api/maps/{mid}/boards",
            get(boards::list).post(boards::create),
        )
        .route(
            "/api/boards/{bid}",
            get(boards::get)
                .patch(boards::update)
                .delete(boards::delete),
        )
        .route("/api/boards/{bid}/duplicate", post(boards::duplicate))
        .route("/api/maps/{mid}/trash", get(pages::trash))
        .route("/api/pages/{pid}/restore", post(pages::restore_page))
        .route("/api/pages/{pid}/duplicate", post(pages::duplicate))
        .route("/api/boards/{bid}/convert", post(boards::convert))
        .route(
            "/api/boards/{bid}/frame-to-page",
            post(boards::frame_to_page),
        )
        // Planifier
        .route("/api/maps/{mid}/milestones", post(plan::add_milestone))
        .route(
            "/api/milestones/{id}",
            delete(plan::delete_milestone).patch(plan::update_milestone),
        )
        .route("/api/maps/{mid}/plan/preview", post(plan::preview))
        .route("/api/maps/{mid}/plan/apply", post(plan::apply))
        .route("/api/maps/{mid}/plan/timeline", get(plan::timeline))
        .route("/api/maps/{mid}/plan/move", post(plan::move_and_recalc))
        .route("/api/maps/{mid}/plan/recalc", post(plan::recalc))
        .route("/api/maps/{mid}/seasons", get(plan::seasons))
        // Lancer et suivre
        .route("/api/maps/{mid}/checks", get(launch::checks))
        .route("/api/maps/{mid}/checks/{key}", put(launch::set_check))
        .route(
            "/api/maps/{mid}/launch-steps",
            get(launch::steps).post(launch::add_step),
        )
        .route("/api/launch-steps/{id}", patch(launch::toggle_step))
        .route(
            "/api/maps/{mid}/playtests",
            get(launch::exchange).post(launch::create_listing),
        )
        .route("/api/playtests/{lid}/feedback", post(launch::give_feedback))
        .route(
            "/api/playtests/{lid}/scenarios/{sid}/runs",
            post(scenarios::route_jouer_playtest),
        )
        .route("/api/maps/{mid}/churn", get(launch::churn))
        .route(
            "/api/maps/{mid}/scenarios",
            get(scenarios::route_liste).post(scenarios::route_creer),
        )
        .route(
            "/api/scenarios/{sid}",
            put(scenarios::route_modifier).delete(scenarios::route_supprimer),
        )
        .route(
            "/api/scenarios/{sid}/validate",
            post(scenarios::route_valider),
        )
        .route(
            "/api/scenarios/{sid}/runs",
            get(scenarios::route_passages).post(scenarios::route_jouer),
        )
        .route(
            "/api/scenario-runs/{rid}/results/{step}",
            put(scenarios::route_verdict),
        )
        .route(
            "/api/scenario-runs/{rid}/results/{step}/task",
            post(scenarios::route_tache),
        )
        .route(
            "/api/scenario-runs/{rid}/finish",
            post(scenarios::route_finir),
        )
        .route(
            "/api/scenario-runs/{rid}/capture",
            post(scenarios::route_capture),
        )
        // Rémunérer
        // POP Roblox : relais, Organiseur, éditeur Verse, IA, MCP
        .route("/api/maps/{mid}/relay/pair", post(uefn::pair_code))
        .route("/api/maps/{mid}/relay", get(uefn::devices))
        .route("/api/relay-devices/{id}", delete(uefn::delete_device))
        .route("/api/relay/pair", post(uefn::pair))
        .route("/api/relay/ws", get(uefn::relay_ws))
        .route("/api/maps/{mid}/uefn", get(uefn::state))
        .route("/api/maps/{mid}/uefn/props", get(uefn::props))
        .route(
            "/api/maps/{mid}/device-configs",
            post(device_configs::route_enregistrer),
        )
        .route(
            "/api/maps/{mid}/device-configs/{id}/apply",
            post(device_configs::route_appliquer),
        )
        .route(
            "/api/maps/{mid}/device-configs/{id}/place",
            post(device_configs::route_poser),
        )
        .route(
            "/api/studios/{sid}/device-configs",
            get(device_configs::route_liste),
        )
        .route(
            "/api/studios/{sid}/device-configs/{id}",
            delete(device_configs::route_supprimer),
        )
        .route(
            "/api/maps/{mid}/devices/catalog",
            get(devices::route_catalogue),
        )
        .route("/api/maps/{mid}/devices/graph", get(devices::route_graphe))
        .route("/api/maps/{mid}/captures", get(captures::route_liste))
        .route("/api/maps/{mid}/uefn/topview", get(uefn::topview))
        .route("/api/maps/{mid}/uefn/action", post(uefn::action))
        .route("/api/maps/{mid}/uefn/journal", get(uefn::journal))
        .route(
            "/api/maps/{mid}/uefn/journal/{id}",
            get(uefn::journal_detail),
        )
        .route("/api/maps/{mid}/build", get(construire::etat))
        .route("/api/maps/{mid}/diagnostic", get(aide_forge::route))
        // Vérifications automatiques du niveau (#96) ; « /checks » est la checklist de la page Lancer (#130).
        .route("/api/maps/{mid}/level-checks", get(checks::get))
        .route("/api/maps/{mid}/agents", get(agents::list))
        .route("/api/maps/{mid}/resumes", get(resume::route))
        .route("/api/maps/{mid}/agents/activity", get(agents::activite))
        .route(
            "/api/maps/{mid}/agents/messages",
            post(messages::route_equipe),
        )
        .route(
            "/api/maps/{mid}/agents/{aid}/messages",
            get(messages::route_fil).post(messages::route_ecrire),
        )
        .route(
            "/api/maps/{mid}/agents/{aid}/messages/{id}/image",
            get(messages::route_image),
        )
        .route(
            "/api/maps/{mid}/agents/{aid}/mode",
            post(agents::route_mode),
        )
        .route(
            "/api/maps/{mid}/agents/{aid}/assign",
            post(agents::route_attribuer),
        )
        .route(
            "/api/maps/{mid}/agents/{aid}/release",
            post(agents::route_liberer),
        )
        .route("/api/maps/{mid}/fil", get(fil::route))
        .route(
            "/api/maps/{mid}/plan2d",
            get(plan2d::route_plan).post(plan2d::route_creer),
        )
        .route("/api/maps/{mid}/plan2d/level", get(plan2d::route_niveau))
        .route(
            "/api/maps/{mid}/audit",
            get(audit_habillage::route_dernier).post(audit_habillage::route_lancer),
        )
        .route(
            "/api/maps/{mid}/plan2d/validate",
            post(plan2d::route_valider),
        )
        .route(
            "/api/maps/{mid}/plan2d/image/{floor}",
            get(plan_image::route_image),
        )
        .route(
            "/api/maps/{mid}/brief",
            get(brief::route_lire).put(brief::route_ecrire),
        )
        .route("/api/maps/{mid}/brief/refs", post(brief::route_ajouter_ref))
        .route("/api/kits", get(modulaire::route_apercus))
        .route(
            "/api/maps/{mid}/brief/refs/{id}",
            delete(brief::route_retirer_ref),
        )
        .route(
            "/api/maps/{mid}/plan2d/floors",
            post(plan2d::route_creer_etage),
        )
        .route(
            "/api/maps/{mid}/plan2d/floors/{id}",
            patch(plan2d::route_modifier_etage).delete(plan2d::route_supprimer_etage),
        )
        .route(
            "/api/maps/{mid}/plan2d/{id}",
            patch(plan2d::route_modifier).delete(plan2d::route_supprimer),
        )
        .route("/api/maps/{mid}/ping", post(ping::ping))
        .route("/api/maps/{mid}/questions", get(questions::route_liste))
        .route(
            "/api/maps/{mid}/faisabilite",
            get(faisabilite::route_lire).put(faisabilite::route_ecrire),
        )
        .route("/api/maps/{mid}/suggestions", get(suggestions::liste))
        .route(
            "/api/maps/{mid}/suggestions/{cle}",
            post(suggestions::route_demarrer),
        )
        .route(
            "/api/maps/{mid}/lancement",
            get(lancement::route_apercu).post(lancement::route_lancer),
        )
        .route(
            "/api/maps/{mid}/questions/{qid}",
            post(questions::route_repondre),
        )
        .route("/api/uefn-actions/{id}/undo", post(uefn::undo))
        .route("/api/approvals/{id}/{verdict}", post(uefn::decide))
        .route(
            "/api/maps/{mid}/filters",
            get(uefn::filters).post(uefn::add_filter),
        )
        .route("/api/filters/{id}", delete(uefn::delete_filter))
        .route("/api/maps/{mid}/verse/files", get(verse::files))
        .route("/api/maps/{mid}/verse/file", get(verse::file))
        .route("/api/maps/{mid}/verse/all", get(verse::all_contents))
        .route("/api/maps/{mid}/verse/versions", get(verse::versions))
        .route("/api/verse-versions/{id}", get(verse::version))
        .route("/api/verse-versions/{id}/revert", post(verse::revert))
        .route("/api/maps/{mid}/verse/symbols", get(verse::symbols))
        .route("/api/maps/{mid}/verse/send", post(verse::send))
        .route(
            "/api/studios/{sid}/assets",
            get(assets::list).post(assets::create),
        )
        .route("/api/assets/{id}/confirm", post(assets::confirm))
        .route(
            "/api/assets/{id}/files/{n}",
            put(assets::morceau)
                .get(assets::fichier)
                .layer(axum::extract::DefaultBodyLimit::max(
                    assets::MORCEAU_MAX + 1024,
                )),
        )
        .route("/api/assets/{id}/visibility", post(assets::visibilite))
        .route("/api/me/assets", get(assets::miens))
        .route("/api/assets/import/{token}", get(assets::par_lien))
        .route(
            "/api/assets/import/{token}/{n}",
            get(assets::par_lien_fichier),
        )
        .route("/api/assets/{id}/download", get(assets::download))
        .route("/api/assets/{id}", delete(assets::delete))
        .route(
            "/api/studios/{sid}/library",
            get(library::list).post(library::create),
        )
        .route(
            "/api/library/{id}",
            get(library::get)
                .post(library::update)
                .delete(library::delete),
        )
        .route(
            "/api/studios/{sid}/skills",
            get(skills::list).post(skills::save),
        )
        .route("/api/studios/{sid}/skills/{name}", get(skills::get))
        .route("/api/skills/{id}", delete(skills::delete))
        .route("/api/me/tokens", get(mcp::tokens).post(mcp::create_token))
        .route("/api/tokens/{id}/scope", post(mcp::set_scope))
        .route("/api/tokens/{id}/role", post(mcp::set_role))
        .route("/api/tokens/{id}/secret", post(mcp::nouveau_secret))
        .route("/api/tokens/{id}/name", post(mcp::renommer))
        .route("/api/agent-roles", get(mcp::roles))
        .route("/api/tokens/{id}", delete(mcp::delete_token))
        .route("/mcp", post(mcp::mcp))
        // Ancien transport HTTP + SSE, pour les clients MCP qui ne parlent pas Streamable HTTP (#375).
        .route("/sse", get(mcp_sse::ouvrir))
        .route("/messages", post(mcp_sse::message))
        .route(
            "/.well-known/oauth-protected-resource/sse",
            get(oauth::protected_resource_sse),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(oauth::protected_resource),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(oauth::protected_resource),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(oauth::authorization_server),
        )
        .route(
            "/.well-known/oauth-authorization-server/mcp",
            get(oauth::authorization_server),
        )
        .route("/oauth/register", post(oauth::register))
        .route("/oauth/authorize", get(oauth::authorize_start))
        .route("/oauth/token", post(oauth::token))
        .route("/oauth/revoke", post(oauth::revoke))
        .route(
            "/api/oauth/authorize",
            get(oauth::authorize_info).post(oauth::authorize_decide),
        )
}

/// Ouvre l'entrée du compte local pour ce jeton (à usage unique, voir `local.rs`). L'application en donne un
/// nouveau à chaque ouverture de sa fenêtre.
pub fn armer_entree(jeton: &str) {
    local::armer(jeton);
}

/// Port local de POP Roblox (POP Roblox utilise 8080 : les deux applications tournent côte à côte).
pub const PORT_DEFAUT: u16 = 8190;

/// Réglages du serveur intégré.
pub struct Config {
    /// Fichier SQLite (créé s'il manque).
    pub base: std::path::PathBuf,
    /// Dossier de l'interface construite (`web/dist`).
    pub web: std::path::PathBuf,
    /// Port sur 127.0.0.1.
    pub port: u16,
    /// Jeton d'entrée du compte local (voir `local.rs`), donné par l'application.
    pub jeton_local: Option<String>,
    /// Dossier des sauvegardes automatiques de la base (aucune si absent).
    pub sauvegardes: Option<std::path::PathBuf>,
}

/// Ouvre la base, applique les migrations et sert POP sur `127.0.0.1:port` jusqu'à l'arrêt du processus.
/// `pret` reçoit l'adresse dès que le port est ouvert.
pub async fn run(
    cfg: Config,
    pret: Option<tokio::sync::oneshot::Sender<SocketAddr>>,
) -> anyhow::Result<()> {
    if let Some(d) = cfg.base.parent() {
        std::fs::create_dir_all(d)?;
    }
    let opts = SqliteConnectOptions::new()
        .filename(&cfg.base)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let db = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    // Graine du catalogue des assets (héritée de POP Roblox, convertie pour Roblox à l'étape 3).
    catalogue_assets::seed(&db).await?;
    modulaire::seed(&db).await?;
    let st = AppState {
        db,
        hub: Arc::new(ws::Hub::default()),
        limiter: Arc::new(Mutex::new(HashMap::new())),
        board_lock: Arc::new(tokio::sync::Mutex::new(())),
        secure_cookies: false,
        dummy_hash: auth::hash_password("mot-de-passe-factice")
            .map_err(|e| anyhow::anyhow!("{e:?}"))?,
        relays: Arc::new(uefn::RelayHub::default()),
        http: reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?,
        roblox: Arc::new(roblox::Roblox::systeme()),
    };
    local::compte(&st)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    if let Some(j) = &cfg.jeton_local {
        local::armer(j);
    }
    tokio::spawn(integrations::scheduler(st.clone()));
    tokio::spawn(manage::backup_loop(st.clone(), cfg.sauvegardes.clone()));
    let web = cfg.web.to_string_lossy().to_string();
    let spa = ServeDir::new(&web).fallback(ServeFile::new(format!("{web}/index.html")));
    let app = api()
        .fallback_service(spa)
        .layer(middleware::from_fn(csrf))
        .layer(middleware::from_fn(cors_public))
        .layer(RequestBodyLimitLayer::new(16 * 1024 * 1024))
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(|_| {
            tracing::error!("erreur interne (panic) pendant une requête");
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, [(axum::http::header::CONTENT_TYPE, "application/json")], r#"{"error":"Erreur interne de POP Roblox. Réessayez ; si ça continue, regardez le journal."}"#).into_response()
        }))
        .with_state(st);
    // Toujours 127.0.0.1 : POP Roblox n'est jamais joignable depuis le réseau.
    let addr = SocketAddr::new([127, 0, 0, 1].into(), cfg.port);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let addr = listener.local_addr()?;
    tracing::info!("POP Roblox écoute sur http://{addr}");
    if let Some(p) = pret {
        let _ = p.send(addr);
    }
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod routeur {
    /// Le routeur complet se construit : axum refuse (panique) une route déclarée deux fois (#130).
    #[test]
    fn routes_sans_doublon() {
        let _ = super::api();
    }
}

/// Politique de contenu. Le navigateur envoie les assets et les captures directement au stockage (#92, #348) :
/// l'adresse du stockage (`POP_S3_ENDPOINT`) est donc permise en `connect-src`.
fn csp() -> &'static str {
    static CSP: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CSP.get_or_init(|| {
        let stockage = std::env::var("POP_S3_ENDPOINT")
            .ok()
            .map(|e| e.trim().trim_end_matches('/').to_string())
            .filter(|e| e.starts_with("https://") && !e.contains([' ', ';', ',', '\'', '"']))
            .map(|e| format!(" {e}"))
            .unwrap_or_default();
        "default-src 'self'; script-src 'self' blob:; worker-src 'self' blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' data: blob: https:; media-src 'self' blob: https:; connect-src 'self' ws: wss:; frame-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'".replace("connect-src 'self' ws: wss:;", &format!("connect-src 'self' ws: wss:{stockage};"))
    })
}
