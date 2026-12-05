//! `pop-server` : le serveur de POP Roblox lancé seul, pour le développement (l'application l'embarque).
//!
//! Variables : `POP_BASE` (fichier SQLite, défaut `pop-roblox-dev.db`), `POP_WEB_DIR` (défaut `../web/dist`),
//! `PORT` (défaut 8190), `POP_JETON_LOCAL` (jeton d'entrée du compte local, voir `local.rs`).
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "pop_server=info".into()))
        .init();
    let v = |k: &str| std::env::var(k).ok().filter(|s| !s.trim().is_empty());
    let cfg = pop_server::Config {
        base: v("POP_BASE")
            .unwrap_or_else(|| "pop-roblox-dev.db".into())
            .into(),
        web: v("POP_WEB_DIR")
            .unwrap_or_else(|| "../web/dist".into())
            .into(),
        port: v("PORT")
            .and_then(|p| p.parse().ok())
            .unwrap_or(pop_server::PORT_DEFAUT),
        jeton_local: v("POP_JETON_LOCAL"),
        sauvegardes: None,
    };
    if let Some(j) = &cfg.jeton_local {
        println!(
            "Entrée du compte local : http://127.0.0.1:{}/api/local/entrer?jeton={j}",
            cfg.port
        );
    }
    pop_server::run(cfg, None).await
}
