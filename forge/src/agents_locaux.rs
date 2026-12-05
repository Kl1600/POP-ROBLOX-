//! Lancer l'IA de l'utilisateur sur une tâche POP depuis Forge (#95). POP n'appelle aucune IA : Forge démarre l'outil
//! installé (Claude Code, Codex), avec son abonnement, dans une console à lui. La clé POP de l'agent passe par la
//! variable d'environnement `POP_TOKEN` du processus lancé : aucun fichier ne la contient.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
pub struct Outil {
    pub id: &'static str,
    pub nom: &'static str,
    /// Chemin trouvé sur ce PC.
    pub chemin: Option<String>,
    /// Lançable depuis Forge (sinon `raison` dit pourquoi).
    pub lancable: bool,
    pub raison: Option<String>,
}

/// Cherche un exécutable dans le PATH, puis dans des dossiers connus.
fn trouver(noms: &[String], autres: &[PathBuf]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(autres.iter().cloned())
        .flat_map(|d| noms.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// Cherche un fichier dans un dossier et ses sous-dossiers, sur `profondeur` niveaux au plus.
fn chercher(nom: &str, dossier: &std::path::Path, profondeur: u8) -> Option<PathBuf> {
    let p = dossier.join(nom);
    if p.is_file() {
        return Some(p);
    }
    if profondeur == 0 {
        return None;
    }
    std::fs::read_dir(dossier)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|e| chercher(nom, &e.path(), profondeur - 1))
}

fn env_dir(var: &str, suite: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(|v| PathBuf::from(v).join(suite))
}

/// Noms possibles d'une commande : `x.exe` et `x.cmd` sous Windows, `x` ailleurs.
fn noms(base: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{base}.exe"), format!("{base}.cmd")]
    } else {
        vec![base.to_string()]
    }
}

/// Dossiers où les installateurs officiels et les gestionnaires de paquets rangent les commandes sous macOS et Linux.
/// Une application ouverte depuis le Finder ou le menu n'a qu'un PATH réduit (`/usr/bin:/bin…`) : on les ajoute.
fn dossiers_unix() -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![];
    }
    let mut v: Vec<PathBuf> = [".local/bin", ".npm-global/bin", "bin"]
        .iter()
        .filter_map(|d| env_dir("HOME", d))
        .collect();
    v.extend(
        ["/opt/homebrew/bin", "/usr/local/bin"]
            .iter()
            .map(PathBuf::from),
    );
    v
}

/// PATH donné aux outils lancés par POP Roblox : celui de l'application, plus `dossiers_unix()` (pour que `node` et les
/// commandes installées par npm ou Homebrew se trouvent aussi quand l'application a été ouverte depuis le Finder).
pub fn path_etendu() -> std::ffi::OsString {
    let actuel = std::env::var_os("PATH").unwrap_or_default();
    let mut tous: Vec<PathBuf> = std::env::split_paths(&actuel).collect();
    for d in dossiers_unix() {
        if !tous.contains(&d) {
            tous.push(d);
        }
    }
    std::env::join_paths(tous).unwrap_or(actuel)
}

/// Outils d'IA en ligne de commande et leur état sur ce PC (Cursor, l'app Claude et ChatGPT : « Mon IA », #420).
pub fn outils() -> Vec<Outil> {
    let npm: Vec<PathBuf> = [env_dir("APPDATA", "npm")]
        .into_iter()
        .flatten()
        .chain(dossiers_unix())
        .collect();
    let claude = trouver(
        &noms("claude"),
        &[
            npm.clone(),
            [env_dir("USERPROFILE", ".local/bin")]
                .into_iter()
                .flatten()
                .collect(),
        ]
        .concat(),
    );
    // Installateur officiel (#621) : Codex rangé sous %USERPROFILE%\.codex (Windows) ou ~/.codex ; npm : %APPDATA%\npm.
    let codex_exe = if cfg!(windows) { "codex.exe" } else { "codex" };
    let codex = trouver(&noms("codex"), &npm).or_else(|| {
        env_dir(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, ".codex")
            .and_then(|d| chercher(codex_exe, &d, 5))
    });
    // Cursor Agent (#636) : installateur officiel sous %LOCALAPPDATA%\cursor-agent (Windows) ou ~/.local/bin,
    // commande `agent` ou `cursor-agent`.
    let cursor = trouver(&noms("cursor-agent"), &dossiers_unix()).or_else(|| {
        env_dir("LOCALAPPDATA", "cursor-agent").and_then(|d| {
            chercher("cursor-agent.exe", &d, 3)
                .or_else(|| chercher("agent.exe", &d, 3))
                .or_else(|| chercher("cursor-agent.cmd", &d, 3))
                .or_else(|| chercher("agent.cmd", &d, 3))
        })
    });
    // Gemini (Antigravity CLI, #640) : commande `agy`, sous %LOCALAPPDATA%\agy\bin (ou %LOCALAPPDATA%\Antigravity),
    // ou ~/.local/bin, ~/.agy, ~/.antigravity hors Windows.
    let agy = trouver(&noms("agy"), &dossiers_unix()).or_else(|| {
        if cfg!(windows) {
            ["agy", "Antigravity"]
                .iter()
                .filter_map(|n| env_dir("LOCALAPPDATA", n))
                .find_map(|d| chercher("agy.exe", &d, 3))
        } else {
            [".agy", ".antigravity"]
                .iter()
                .filter_map(|n| env_dir("HOME", n))
                .find_map(|d| chercher("agy", &d, 3))
        }
    });
    let absent = |n: &str| Some(format!("{n} n'est pas installé sur ce PC."));
    vec![
        Outil {
            id: "claude_code",
            nom: "Claude Code",
            lancable: claude.is_some(),
            raison: if claude.is_none() {
                absent("Claude Code")
            } else {
                None
            },
            chemin: claude.map(|p| p.to_string_lossy().into()),
        },
        Outil {
            id: "codex",
            nom: "Codex",
            lancable: codex.is_some(),
            raison: if codex.is_none() {
                absent("Codex (en ligne de commande)")
            } else {
                None
            },
            chemin: codex.map(|p| p.to_string_lossy().into()),
        },
        Outil {
            id: "cursor_agent",
            nom: "Cursor Agent",
            lancable: cursor.is_some(),
            raison: if cursor.is_none() {
                absent("Cursor Agent")
            } else {
                None
            },
            chemin: cursor.map(|p| p.to_string_lossy().into()),
        },
        Outil {
            id: "antigravity",
            nom: "Gemini (Antigravity CLI)",
            lancable: agy.is_some(),
            raison: if agy.is_none() {
                absent("Gemini (Antigravity CLI)")
            } else {
                None
            },
            chemin: agy.map(|p| p.to_string_lossy().into()),
        },
    ]
}

/// Texte sûr pour la ligne de commande et le presse-papiers : lettres, chiffres et ponctuation simple, 120 au plus.
fn propre(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || " .,:;!?'()-#/".contains(*c))
        .take(120)
        .collect()
}

const ETAPES: &str = "lis-la avec get_task, passe-la en cours, avance en notant ta progression avec save_progress, puis termine-la. Reponds en francais.";

/// Consigne de départ d'un agent lancé par Forge (elle passe par la ligne de commande).
pub fn consigne(map: &str, tache: Option<i64>, titre: &str) -> String {
    match tache {
        Some(tache) => format!(
            "Tu travailles sur POP Roblox, map {}. Prends la tache #{tache} ({}) : {ETAPES}",
            propre(map),
            propre(titre)
        ),
        None => format!(
            "Tu travailles sur POP Roblox, map {}. {ATTENDRE}",
            propre(map)
        ),
    }
}

/// Sans tâche (#455) : l'humain donne les instructions depuis le terminal de l'agent dans Forge.
const ATTENDRE: &str = "L'humain va te donner ses instructions depuis Forge : lis tes messages avec read_messages, reponds avec send_message, et relis-les entre deux actions. Reponds en francais.";

/// Consigne pour « Mon IA » (#420) : l'IA est déjà branchée à POP, peut-être sur une autre map ; elle choisit d'abord
/// la map avec use_map.
pub fn consigne_mon_ia(map: &str, map_id: i64, tache: Option<i64>, titre: &str) -> String {
    let debut = format!(
        "Dans POP Roblox, choisis la map {} avec use_map({map_id}) si ce n'est pas deja ta map de travail.",
        propre(map)
    );
    match tache {
        Some(tache) => format!(
            "{debut} Prends la tache #{tache} ({}) : {ETAPES}",
            propre(titre)
        ),
        None => format!("{debut} {ATTENDRE}"),
    }
}

/// IA que l'utilisateur a branchée à POP par MCP (#420) : Forge ouvre son app si elle est installée, sinon son site.
#[derive(Serialize, Clone)]
pub struct AppIa {
    pub id: &'static str,
    pub nom: &'static str,
    pub app: Option<String>,
    pub site: Option<&'static str>,
}

pub fn apps_ia() -> Vec<AppIa> {
    // Une app macOS est un dossier `.app` ; sous Windows, un `.exe`. Pas d'app de bureau connue sous Linux : le site.
    let app = |chemins: &[Option<PathBuf>]| {
        chemins
            .iter()
            .flatten()
            .find(|p| {
                if cfg!(target_os = "macos") {
                    p.is_dir()
                } else {
                    p.is_file()
                }
            })
            .map(|p| p.to_string_lossy().into())
    };
    let chemins = |windows: &str, mac: &str| -> Vec<Option<PathBuf>> {
        if cfg!(windows) {
            vec![env_dir("LOCALAPPDATA", windows)]
        } else if cfg!(target_os = "macos") {
            vec![
                Some(PathBuf::from("/Applications").join(mac)),
                env_dir("HOME", &format!("Applications/{mac}")),
            ]
        } else {
            vec![]
        }
    };
    vec![
        AppIa {
            id: "claude_desktop",
            nom: "App Claude",
            app: app(&chemins("AnthropicClaude/claude.exe", "Claude.app")),
            site: Some("https://claude.ai/new"),
        },
        AppIa {
            id: "chatgpt",
            nom: "ChatGPT",
            app: app(&chemins("Programs/ChatGPT/ChatGPT.exe", "ChatGPT.app")),
            site: Some("https://chatgpt.com/"),
        },
        AppIa {
            id: "cursor",
            nom: "Cursor",
            app: app(&chemins("Programs/cursor/Cursor.exe", "Cursor.app")),
            site: None,
        },
    ]
}

/// Config MCP de Claude Code : l'en-tête lit la clé dans `POP_TOKEN` (aucune clé dans le fichier).
pub fn config_claude(serveur: &str) -> String {
    serde_json::json!({ "mcpServers": { "pop": {
        "type": "http",
        "url": format!("{}/mcp", serveur.trim_end_matches('/')),
        "headers": { "Authorization": "Bearer ${POP_TOKEN}" }
    } } })
    .to_string()
}

/// Arguments de l'outil pour démarrer sur la tâche.
pub fn arguments(outil: &str, serveur: &str, config: &Path, consigne: &str) -> Option<Vec<String>> {
    let mcp = format!("{}/mcp", serveur.trim_end_matches('/'));
    match outil {
        // La consigne d'abord (#413) : `--mcp-config` accepte plusieurs fichiers et prendrait la consigne pour l'un d'eux.
        "claude_code" => Some(vec![
            consigne.into(),
            "--mcp-config".into(),
            config.to_string_lossy().into(),
        ]),
        // Codex lit `-c clé=valeur` ; une valeur qui n'est pas du TOML est prise telle quelle.
        "codex" => Some(vec![
            "-c".into(),
            format!("mcp_servers.pop.url={mcp}"),
            "-c".into(),
            "mcp_servers.pop.bearer_token_env_var=POP_TOKEN".into(),
            consigne.into(),
        ]),
        _ => None,
    }
}

/// Démarre l'outil dans une nouvelle console Windows, dans le dossier du projet UEFN s'il est connu.
#[cfg(windows)]
pub fn lancer(exe: &Path, args: &[String], dossier: &Path, token: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const NOUVELLE_CONSOLE: u32 = 0x0000_0010;
    // cmd /k "…" garde la console ouverte à la fin ; les guillemets extérieurs sont retirés par cmd.
    let mut ligne = format!("\"{}\"", exe.display());
    for a in args {
        if a.contains('"') {
            return Err("Argument invalide.".into());
        }
        ligne.push_str(&format!(" \"{a}\""));
    }
    std::process::Command::new("cmd")
        .raw_arg(format!("/k \"{ligne}\""))
        .current_dir(dossier)
        .env("POP_TOKEN", token)
        .creation_flags(NOUVELLE_CONSOLE)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Lancement impossible : {e}"))
}

/// Hors Windows : l'outil s'ouvre dans le Terminal (macOS) ou le terminal du bureau (Linux), par un petit script
/// temporaire qui s'efface en démarrant. La clé de l'agent ne passerait pas par le Terminal de macOS sans être écrite
/// dans ce script : avec une clé, on refuse et on renvoie vers le terminal intégré de POP Roblox (onglet Agents), qui la
/// donne par l'environnement du processus seulement.
#[cfg(not(windows))]
pub fn lancer(exe: &Path, args: &[String], dossier: &Path, token: &str) -> Result<(), String> {
    if !token.is_empty() {
        return Err("Sous macOS et Linux, lancez l'agent dans le terminal intégré de POP Roblox (onglet Agents) : sa clé ne passe que par l'environnement du processus, jamais par un fichier.".into());
    }
    let script = script_terminal(exe, args, dossier, &path_etendu().to_string_lossy());
    let f = std::env::temp_dir().join(format!(
        "pop-roblox-{}-{}.command",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut o = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&f)
            .map_err(|e| format!("Script de lancement impossible : {e}"))?;
        o.write_all(script.as_bytes())
            .map_err(|e| format!("Script de lancement impossible : {e}"))?;
    }
    ouvrir_terminal(&f).inspect_err(|_| {
        let _ = std::fs::remove_file(&f);
    })
}

#[cfg(target_os = "macos")]
fn ouvrir_terminal(script: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .args(["-a", "Terminal"])
        .arg(script)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Terminal introuvable : {e}"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn ouvrir_terminal(script: &Path) -> Result<(), String> {
    // Le terminal par défaut (Debian, Ubuntu), puis les plus courants. gnome-terminal attend `--` au lieu de `-e`.
    let essais: [(&str, &[&str]); 6] = [
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("kitty", &[]),
        ("xterm", &["-e"]),
    ];
    for (prog, avant) in essais {
        let r = std::process::Command::new(prog)
            .args(avant)
            .arg(script)
            .spawn();
        if r.is_ok() {
            return Ok(());
        }
    }
    Err("Aucun terminal trouvé (x-terminal-emulator, gnome-terminal, konsole, xfce4-terminal, kitty, xterm) : utilisez le terminal intégré de POP Roblox (onglet Agents).".into())
}

/// Texte entre apostrophes pour `sh` : rien n'y est interprété (une apostrophe devient `'\''`).
#[cfg_attr(windows, allow(dead_code))]
fn citer_sh(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Script de lancement : il s'efface, se place dans le dossier, complète le PATH, puis lance l'outil, et garde le
/// terminal ouvert à la fin (comme `cmd /k` sous Windows).
#[cfg_attr(windows, allow(dead_code))]
fn script_terminal(exe: &Path, args: &[String], dossier: &Path, path: &str) -> String {
    let mut ligne = citer_sh(&exe.to_string_lossy());
    for a in args {
        ligne.push(' ');
        ligne.push_str(&citer_sh(a));
    }
    format!(
        "#!/bin/sh\nrm -f \"$0\"\ncd {} || exit 1\nPATH={}\nexport PATH\n{ligne}\nexec \"${{SHELL:-/bin/sh}}\"\n",
        citer_sh(&dossier.to_string_lossy()),
        citer_sh(path)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #3 : le script de lancement macOS/Linux ne laisse rien interpréter par le shell.
    #[test]
    fn script_terminal_cite_tout() {
        assert_eq!(citer_sh("a b"), "'a b'");
        assert_eq!(citer_sh("l'ile $HOME `x`"), "'l'\\''ile $HOME `x`'");
        let s = script_terminal(
            Path::new("/u/.local/bin/claude"),
            &["login".into(), "x; rm -rf ~".into()],
            Path::new("/u/Mon projet"),
            "/usr/bin:/u/.local/bin",
        );
        assert!(s.starts_with("#!/bin/sh\nrm -f \"$0\"\n"), "{s}");
        assert!(s.contains("cd '/u/Mon projet' || exit 1"), "{s}");
        assert!(
            s.contains("'/u/.local/bin/claude' 'login' 'x; rm -rf ~'"),
            "{s}"
        );
        assert!(!s.contains("POP_TOKEN"), "aucune clé dans le script");
    }

    #[test]
    fn noms_et_path_selon_le_systeme() {
        if cfg!(windows) {
            assert_eq!(noms("agy"), ["agy.exe", "agy.cmd"]);
            assert!(dossiers_unix().is_empty());
        } else {
            assert_eq!(noms("agy"), ["agy"]);
            let p = path_etendu();
            assert!(std::env::split_paths(&p).any(|d| d == Path::new("/usr/local/bin")));
        }
    }

    /// Hors Windows, une clé d'agent ne part jamais dans un script : refus net, avant toute écriture.
    #[cfg(not(windows))]
    #[test]
    fn pas_de_cle_dans_un_terminal_externe() {
        let e = lancer(Path::new("/bin/true"), &[], Path::new("/"), "cle-secrete").unwrap_err();
        assert!(e.contains("terminal intégré"), "{e}");
    }

    #[test]
    fn codex_installe_trouve() {
        // L'installateur officiel range Codex sous %USERPROFILE%\.codex\packages\standalone\<version> (#623).
        let racine = std::env::temp_dir().join(format!("pop-codex-{}", std::process::id()));
        let d = racine.join("packages").join("standalone").join("0.170.0");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("codex.exe"), b"x").unwrap();
        assert_eq!(chercher("codex.exe", &racine, 5), Some(d.join("codex.exe")));
        assert_eq!(chercher("codex.exe", &racine, 1), None);
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[test]
    fn consigne_sans_caracteres_dangereux() {
        let c = consigne(
            "Vault\"Rush & co",
            Some(3),
            "Ajouter | le minuteur %PATH% <x>",
        );
        assert!(!c.contains(['"', '&', '|', '%', '<', '>', '^']), "{c}");
        assert!(c.contains("#3"));
    }

    #[test]
    fn consigne_pour_mon_ia() {
        let c = consigne_mon_ia("VaultRush", 12, Some(3), "Ajouter le minuteur");
        assert!(
            c.starts_with("Dans POP Roblox, choisis la map VaultRush avec use_map(12)"),
            "{c}"
        );
        assert!(
            c.contains("Prends la tache #3 (Ajouter le minuteur)") && c.contains("get_task"),
            "{c}"
        );
    }

    /// #455 : sans tâche, l'IA attend les instructions de l'humain dans son terminal.
    #[test]
    fn consigne_sans_tache() {
        for c in [
            consigne("VaultRush", None, ""),
            consigne_mon_ia("VaultRush", 12, None, ""),
        ] {
            assert!(
                !c.contains("tache #") && c.contains("read_messages") && c.contains("VaultRush"),
                "{c}"
            );
        }
    }

    #[test]
    fn aucune_cle_dans_la_config() {
        let c = config_claude("http://127.0.0.1:8190/");
        assert!(c.contains("http://127.0.0.1:8190/mcp") && c.contains("${POP_TOKEN}"));
        let a = arguments("codex", "http://127.0.0.1:8190", Path::new("x.json"), "go").unwrap();
        assert!(a.contains(&"mcp_servers.pop.bearer_token_env_var=POP_TOKEN".to_string()));
        assert!(arguments("cursor", "https://x", Path::new("x"), "go").is_none());
        assert!(
            outils().iter().all(|o| o.id != "cursor"),
            "Cursor passe par « Mon IA »"
        );
    }

    #[test]
    fn consigne_avant_mcp_config() {
        // #413 : après `--mcp-config`, Claude Code lisait la consigne comme un second fichier de configuration.
        let a = arguments(
            "claude_code",
            "http://127.0.0.1:8190",
            Path::new("pop.json"),
            "go",
        )
        .unwrap();
        assert_eq!(a, ["go", "--mcp-config", "pop.json"]);
    }
}
