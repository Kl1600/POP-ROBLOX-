//! Relais local entre Roblox Studio (sur le PC du créateur) et POP Roblox. Ligne de commande de `pop-link` ; tout
//! le relais est dans la bibliothèque (`lib.rs`), partagée avec l'application POP Roblox.
//!
//!   pop-link                      (double-clic : appairage guidé la première fois, puis connexion)
//!   pop-link pair <adresse POP> <code> <nom de la place Roblox> [--name "PC de Kl1600"]
//!   pop-link run [--port 47900]
//!   pop-link diagnostic           (Studio trouvé ? MCP de Studio activé ? places ouvertes ?)
use pop_link::{auto_pair, diagnostic, embedded, guided_pair, load, pair, pause, run};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |f: &str| {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let port = flag("--port").and_then(|p| p.parse().ok()).unwrap_or(47900);
    let r = match args.get(1).map(String::as_str) {
        Some("pair") if args.len() >= 5 => {
            pair(
                &args[2],
                &args[3],
                &args[4],
                &flag("--name").unwrap_or_else(|| "Relais Roblox".into()),
            )
            .await
        }
        Some("diagnostic") => {
            let r = diagnostic().await;
            if let Err(e) = &r {
                println!("{e:#}")
            }
            pause();
            Ok(())
        }
        Some("run") => run(port).await,
        None => {
            if load().is_err() {
                let r = match embedded() {
                    Some(emb) => auto_pair(&emb).await,
                    None => guided_pair().await,
                };
                if let Err(e) = r {
                    println!("\nLiaison impossible : {e:#}");
                    pause();
                    return;
                }
            }
            run(port).await
        }
        _ => {
            println!("Relais Roblox Studio\n  pop-link                 appairage guidé puis connexion\n  pop-link pair <adresse POP> <code> <nom de la place Roblox> [--name \"PC de Kl1600\"]\n  pop-link run [--port 47900]\n  pop-link diagnostic      vérifie Roblox Studio et son MCP");
            Ok(())
        }
    };
    if let Err(e) = r {
        println!("Erreur : {e:#}");
        pause();
    }
}
