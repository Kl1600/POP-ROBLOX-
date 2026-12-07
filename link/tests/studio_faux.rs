//! Chemin complet du relais sans Roblox Studio (étape 2) : un faux POP (WebSocket) envoie les commandes comme le
//! serveur ; le relais pilote le faux serveur MCP de Studio (`faux-studio-mcp`, stdio). Critère : créer une Part, la
//! déplacer, annuler le déplacement ; aussi suppression et restauration, test de jeu, refus des outils d'UEFN ; voir le
//! jeu (capture), jouer pendant un test, chercher et insérer un asset (scripts contenus).
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

/// Prochain message du relais dont le type est `t`.
async fn attendre(ws: &mut Ws, t: &str) -> Value {
    let fin = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let m = tokio::time::timeout_at(fin, ws.next())
            .await
            .unwrap_or_else(|_| panic!("pas de message « {t} »"))
            .expect("relais déconnecté")
            .unwrap();
        if let Message::Text(txt) = m {
            let v: Value = serde_json::from_str(&txt).unwrap();
            if v["t"] == t {
                return v;
            }
        }
    }
}

/// Envoie une commande au relais et rend sa réponse (`ok`, `data` ou `error`).
async fn commande(ws: &mut Ws, n: &mut u32, action: &str, args: Value) -> Value {
    *n += 1;
    let id = format!("c{n}");
    ws.send(Message::Text(
        json!({ "t": "cmd", "id": id, "action": action, "args": args })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    loop {
        let r = attendre(ws, "result").await;
        if r["id"] == id {
            return r;
        }
    }
}

fn config(port: u16, place: &str) -> pop_link::Config {
    pop_link::Config {
        server: format!("http://127.0.0.1:{port}"),
        token: "jeton-de-test".into(),
        project: place.into(),
        map: "Map de test".into(),
        studio_mcp: vec![env!("CARGO_BIN_EXE_faux-studio-mcp").into()],
        ..Default::default()
    }
}

#[tokio::test]
async fn creer_deplacer_annuler_par_le_relais() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let h = pop_link::start(config(port, "Place de test")).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();

    // Présentation : outils de Studio découverts (deux pages de tools/list), protocole 5, place ouverte.
    let outils = attendre(&mut ws, "tools").await;
    let noms: Vec<&str> = outils["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(
        noms.contains(&"execute_luau") && noms.contains(&"save_place"),
        "{noms:?}"
    );
    assert_eq!(outils["roles"]["session_start"], "start_stop_play");
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["proto"], pop_link::PROTO);
    assert_eq!(hello["uefn"], "connected");
    assert_eq!(hello["project"], "Place de test");
    let etat = attendre(&mut ws, "actors").await;
    assert_eq!(etat["actors"][0]["id"], "Workspace.Baseplate");

    let mut n = 0;
    // 1. Créer une Part.
    let r = commande(
        &mut ws,
        &mut n,
        "actor_spawn",
        json!({ "class": "Part", "name": "Bloc", "location": [0, 5, 0], "size": [4, 1, 2] }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    let id = r["data"]["created_ids"][0].as_str().unwrap().to_string();
    assert!(id.starts_with("pop:"), "{id}");
    assert_eq!(
        r["data"]["changed"][0]["transform"]["location"],
        json!([0.0, 5.0, 0.0])
    );

    // 2. La déplacer (comme `update_actors` : transformation complète).
    let r = commande(&mut ws, &mut n, "actor_update", json!({ "ids": [id], "patches": [{ "id": id, "changes": { "transform": { "location": [10, 5, 0], "rotation": [0, 0, 0], "scale": [4, 1, 2] } } }] })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(
        r["data"]["changed"][0]["transform"]["location"],
        json!([10.0, 5.0, 0.0])
    );

    // 3. Annuler : POP renvoie l'état d'avant (`actor_update_raw`).
    let r = commande(&mut ws, &mut n, "actor_update_raw", json!({ "ids": [id], "patches": [{ "id": id, "changes": { "transform": { "location": [0, 5, 0], "rotation": [0, 0, 0], "scale": [4, 1, 2] } } }] })).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(&mut ws, &mut n, "refresh_actors", json!({})).await;
    let bloc = r["data"]["actors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap();
    assert_eq!(
        bloc["transform"]["location"],
        json!([0.0, 5.0, 0.0]),
        "revenue à sa place"
    );

    // Une instance existante reçoit un identifiant stable à sa première modification ; l'ancien est retiré.
    let r = commande(&mut ws, &mut n, "actor_update", json!({ "ids": ["Workspace.Baseplate"], "patches": [{ "id": "Workspace.Baseplate", "changes": { "props": { "Anchored": false } } }] })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["removed"], json!(["Workspace.Baseplate"]));
    assert!(r["data"]["changed"][0]["id"]
        .as_str()
        .unwrap()
        .starts_with("pop:"));
    // Refus de Studio : message clair, rien n'est appliqué.
    let r = commande(&mut ws, &mut n, "actor_update", json!({ "ids": [id], "patches": [{ "id": id, "changes": { "props": { "Inconnue": 1 } } }] })).await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"].as_str().unwrap().contains("Studio a refusé"),
        "{r}"
    );

    // Suppression (corbeille de POP) puis restauration avec la sauvegarde.
    let r = commande(&mut ws, &mut n, "actor_delete", json!({ "ids": [id] })).await;
    assert_eq!(r["ok"], true, "{r}");
    let saved = r["data"]["saved"].as_str().unwrap().to_string();
    let r = commande(&mut ws, &mut n, "refresh_actors", json!({})).await;
    assert!(
        !r["data"]["actors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id),
        "supprimée"
    );
    let r = commande(
        &mut ws,
        &mut n,
        "actor_restore",
        json!({ "ids": [id], "saved": saved }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(
        r["data"]["created_ids"],
        json!([id]),
        "même identifiant après restauration"
    );

    // Blender → Roblox : un asset envoyé par l'Assets API est mis dans la place, à la taille attendue, puis retiré
    // (annulation = suppression de l'instance insérée).
    let r = commande(&mut ws, &mut n, "asset_insert", json!({ "asset_id": 555, "name": "Caisse", "location": [0, 0, 10], "attendu": [4.0, 4.0, 4.0], "texture": "rbxassetid://901" })).await;
    assert_eq!(r["ok"], true, "{r}");
    let caisse = r["data"]["created_ids"][0].as_str().unwrap().to_string();
    assert!(caisse.starts_with("pop:"), "{r}");
    assert_eq!(r["data"]["echelle"], 0.28);
    assert_eq!(r["data"]["textures_posees"], 1);
    assert_eq!(r["data"]["taille_studs"], json!([4.0, 4.0, 4.0]));
    assert_eq!(r["data"]["changed"][0]["name"], "Caisse");
    let r = commande(&mut ws, &mut n, "actor_delete", json!({ "ids": [caisse] })).await;
    assert_eq!(r["ok"], true, "{r}");
    // Asset refusé par InsertService et par l'outil insert_asset de Studio : message clair.
    let r = commande(&mut ws, &mut n, "asset_insert", json!({ "asset_id": 404 })).await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("InsertService a refusé l'asset (User is not authorized to access Asset 404) et l'outil insert_asset de Studio aussi"),
        "{r}"
    );

    // Classe interdite : refusée avant d'aller dans Studio.
    let r = commande(&mut ws, &mut n, "actor_spawn", json!({ "class": "Script" })).await;
    assert_eq!(r["ok"], false);
    assert!(r["error"].as_str().unwrap().contains("Classe non posable"));

    // Test de jeu, sortie, enregistrement.
    let r = commande(&mut ws, &mut n, "start_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(&mut ws, &mut n, "session_output", json!({})).await;
    assert_eq!(r["data"]["output"]["lines"], json!(["Partie lancée"]));
    let r = commande(&mut ws, &mut n, "stop_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(&mut ws, &mut n, "save_level", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");

    // Outil d'UEFN : refusé clairement.
    let r = commande(&mut ws, &mut n, "compile", json!({})).await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"].as_str().unwrap().contains("sans équivalent"),
        "{r}"
    );

    let st = h.status();
    assert_eq!(st[0].uefn, "connecté");
    assert!(
        st[0]
            .journal
            .iter()
            .any(|(_, a, r)| a == "actor_spawn" && r == "ok"),
        "journal"
    );
    h.stop();
}

/// Étape 3 : écrire un script, le relire, le remplacer, remettre l'ancienne source (comme l'annulation de POP), lister
/// les scripts, exécuter un extrait Luau. Le Luau lui-même n'est pas exécuté par le faux Studio.
#[tokio::test]
async fn ecrire_relire_annuler_un_script() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let h = pop_link::start(config(port, "Place de test")).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["uefn"], "connected");
    let mut n = 0;

    // 1. Créer un Script dans ServerScriptService ; la source contient la fin de chaîne longue habituelle.
    let v1 = "print(\"Bonjour\")\nlocal s = [[a]=====]b]]\n";
    let r = commande(&mut ws, &mut n, "script_write", json!({ "class": "Script", "parent": "ServerScriptService", "name": "Jeu", "source": v1, "run_context": "Server" })).await;
    assert_eq!(r["ok"], true, "{r}");
    let d = &r["data"];
    assert_eq!(d["created"], true);
    let id = d["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("pop:"), "{id}");
    assert_eq!(d["created_ids"], json!([id]));
    assert_eq!(d["path"], "ServerScriptService.Jeu");
    assert_eq!(d["run_context"], "Server");
    assert_eq!(d["lines"], 2);
    assert_eq!(d["changed"][0]["type"], "script");

    // 2. Le relire.
    let r = commande(&mut ws, &mut n, "script_read", json!({ "id": id })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["source"], v1);

    // 3. Le remplacer par son chemin : l'ancienne source revient pour l'annulation.
    let r = commande(&mut ws, &mut n, "script_write", json!({ "class": "Script", "parent": "ServerScriptService", "name": "Jeu", "source": "print(2)" })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["created"], false);
    assert_eq!(r["data"]["id"], id.as_str());
    assert_eq!(r["data"]["old_source"], v1);

    // 4. Annuler comme POP : réécrire l'ancienne source par l'identifiant.
    let r = commande(
        &mut ws,
        &mut n,
        "script_write",
        json!({ "id": id, "source": v1 }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(&mut ws, &mut n, "script_read", json!({ "id": id })).await;
    assert_eq!(r["data"]["source"], v1, "ancienne source remise");

    // Liste des scripts, avec filtre.
    let r = commande(&mut ws, &mut n, "script_list", json!({ "query": "jeu" })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["scripts"][0]["path"], "ServerScriptService.Jeu");
    assert_eq!(r["data"]["scripts"][0]["class"], "Script");
    let r = commande(&mut ws, &mut n, "script_list", json!({ "query": "absent" })).await;
    assert_eq!(r["data"]["scripts"], json!([]));

    // Refus avant Studio : classe, taille, RunContext ; lecture d'une Part.
    let r = commande(
        &mut ws,
        &mut n,
        "script_write",
        json!({ "class": "Part", "parent": "Workspace", "name": "X", "source": "" }),
    )
    .await;
    assert!(
        r["error"].as_str().unwrap().contains("Classe de script"),
        "{r}"
    );
    let gros = "-".repeat(200_001);
    let r = commande(
        &mut ws,
        &mut n,
        "script_write",
        json!({ "id": id, "source": gros }),
    )
    .await;
    assert!(r["error"].as_str().unwrap().contains("trop longue"), "{r}");
    let r = commande(
        &mut ws,
        &mut n,
        "script_write",
        json!({ "id": id, "source": "", "run_context": "Plugin" }),
    )
    .await;
    assert_eq!(r["ok"], false, "{r}");
    let r = commande(
        &mut ws,
        &mut n,
        "script_read",
        json!({ "id": "Workspace.Baseplate" }),
    )
    .await;
    assert!(
        r["error"].as_str().unwrap().contains("pas un script"),
        "{r}"
    );

    // Extrait Luau : texte de Studio, ou son erreur.
    let r = commande(
        &mut ws,
        &mut n,
        "luau_run",
        json!({ "code": "return 1 + 1" }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["data"]["output"]
        .as_str()
        .unwrap()
        .contains("Luau simulé"));
    let r = commande(
        &mut ws,
        &mut n,
        "luau_run",
        json!({ "code": "error('non')" }),
    )
    .await;
    assert_eq!(r["ok"], false, "{r}");
    h.stop();
}

/// La place de la liaison n'est pas ouverte dans Studio : le relais le dit à POP (« closed ») et refuse d'agir.
#[tokio::test]
async fn place_pas_ouverte() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    // Deux Studios ouverts, aucun de cette place : rien n'est deviné.
    let mut c = config(port, "Une autre place");
    c.studio_mcp = vec![
        "env".into(),
        "FAUX_STUDIO_DEUX=1".into(),
        env!("CARGO_BIN_EXE_faux-studio-mcp").into(),
    ];
    let h = pop_link::start(c).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["uefn"], "closed");
    let mut n = 0;
    let r = commande(&mut ws, &mut n, "actor_spawn", json!({ "class": "Part" })).await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"].as_str().unwrap().contains("« Une autre place »"),
        "{r}"
    );
    h.stop();
}

/// Écran « Diagnostic » : Studio trouvé, MCP qui répond, place ouverte (avec le faux serveur).
#[tokio::test]
async fn diagnostic_avec_le_faux_studio() {
    let cmd = vec![env!("CARGO_BIN_EXE_faux-studio-mcp").to_string()];
    let d = pop_link::studio::diagnostic(cmd.clone(), "Place de test").await;
    assert_eq!(d["mcp"], true, "{d}");
    assert_eq!(d["place_ouverte"], true, "{d}");
    assert_eq!(d["places"], json!(["Place de test"]));
    assert!(d["etat"]
        .as_str()
        .unwrap()
        .contains("Current Studio Mode: Edit"));
    // Liaison sous un autre nom, un seul Studio ouvert : c'est lui (nom traduit ou renommé dans Studio).
    let d = pop_link::studio::diagnostic(cmd.clone(), "Absente").await;
    assert_eq!(d["place_ouverte"], true);
    assert_eq!(
        pop_link::studio::places_ouvertes(cmd).await,
        vec!["Place de test"]
    );
    // Programme introuvable : pas de MCP, avec la raison.
    let d = pop_link::studio::diagnostic(vec!["/introuvable/StudioMCP".into()], "").await;
    assert_eq!(d["mcp"], false);
    assert!(d["erreur"]
        .as_str()
        .unwrap()
        .contains("lancement du serveur MCP"));
}

/// Retours de l'agent de Kl1600 (Escape Bomb) : syntaxe vérifiée avant d'écrire ou d'exécuter (ligne, message, extrait),
/// refus de toute modification pendant un test de jeu, sortie du dernier test seulement, corbeille (taille, vidage).
#[tokio::test]
async fn garde_fous_des_agents() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let h = pop_link::start(config(port, "Place de test")).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["proto"], pop_link::PROTO);
    let mut n = 0;

    // Syntaxe : refus avant Studio, avec la ligne et son extrait ; rien n'est écrit ni exécuté.
    let r = commande(&mut ws, &mut n, "script_write", json!({ "class": "Script", "parent": "ServerScriptService", "name": "Jeu", "source": "local a = 1\nlocal b = @@\n" })).await;
    assert_eq!(r["ok"], false, "{r}");
    let e = r["error"].as_str().unwrap();
    assert!(
        e.contains("ligne 2") && e.contains("2 | local b = @@") && e.contains("rien n'est écrit"),
        "{e}"
    );
    let r = commande(&mut ws, &mut n, "script_list", json!({})).await;
    assert_eq!(r["data"]["scripts"], json!([]), "aucun script créé");
    let r = commande(&mut ws, &mut n, "script_write", json!({ "class": "Script", "parent": "ServerScriptService", "name": "Jeu", "source": "print(1)" })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["data"]["syntaxe"]
        .as_str()
        .unwrap()
        .starts_with("vérifiée"));
    let script = r["data"]["id"].as_str().unwrap().to_string();
    let r = commande(&mut ws, &mut n, "luau_run", json!({ "code": "@@" })).await;
    assert!(
        r["error"].as_str().unwrap().contains("ligne 1 : Expected"),
        "{r}"
    );
    let r = commande(
        &mut ws,
        &mut n,
        "luau_run",
        json!({ "code": "print('avant')" }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["data"]["syntaxe"]
        .as_str()
        .unwrap()
        .starts_with("vérifiée"));

    // Corbeille : une Part supprimée y est comptée, puis vidée.
    let r = commande(
        &mut ws,
        &mut n,
        "actor_spawn",
        json!({ "class": "Part", "name": "Vieux" }),
    )
    .await;
    let vieux = r["data"]["created_ids"][0].clone();
    commande(&mut ws, &mut n, "actor_delete", json!({ "ids": [vieux] })).await;
    let r = commande(&mut ws, &mut n, "studio_info", json!({})).await;
    assert_eq!(r["data"]["test_en_cours"], false, "{r}");
    assert_eq!(r["data"]["corbeille"]["elements"], 1, "{r}");

    // Test de jeu : toute modification est refusée tout de suite, la lecture de l'état marche.
    let r = commande(&mut ws, &mut n, "start_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    for (action, args) in [
        ("actor_spawn", json!({ "class": "Part" })),
        (
            "script_write",
            json!({ "id": script, "source": "print(2)" }),
        ),
        ("luau_run", json!({ "code": "return 1" })),
        ("trash_empty", json!({})),
    ] {
        let r = commande(&mut ws, &mut n, action, args).await;
        assert_eq!(r["ok"], false, "{action} : {r}");
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("arrêtez-le avec stop_playtest"),
            "{action} : {r}"
        );
    }
    let r = commande(&mut ws, &mut n, "studio_info", json!({})).await;
    assert_eq!(r["data"]["test_en_cours"], true, "{r}");
    // Sortie : seulement ce test (pas la ligne de run_luau d'avant) ; `tout` rend tout.
    let r = commande(&mut ws, &mut n, "session_output", json!({})).await;
    assert_eq!(
        r["data"]["output"]["lines"],
        json!(["Partie lancée"]),
        "{r}"
    );
    assert_eq!(
        r["data"]["output"]["portee"],
        "depuis le dernier start_playtest"
    );
    let r = commande(&mut ws, &mut n, "session_output", json!({ "tout": true })).await;
    assert_eq!(
        r["data"]["output"]["lines"].as_array().unwrap().len(),
        2,
        "{r}"
    );
    let r = commande(&mut ws, &mut n, "stop_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");

    // Après l'arrêt, on modifie de nouveau ; un second test ne montre que sa propre sortie.
    let r = commande(&mut ws, &mut n, "trash_empty", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["elements"], 1);
    let r = commande(&mut ws, &mut n, "studio_info", json!({})).await;
    assert_eq!(r["data"]["corbeille"]["elements"], 0, "{r}");
    commande(&mut ws, &mut n, "start_session", json!({})).await;
    let r = commande(&mut ws, &mut n, "session_output", json!({})).await;
    assert_eq!(
        r["data"]["output"]["lines"],
        json!(["Partie lancée"]),
        "{r}"
    );
    commande(&mut ws, &mut n, "stop_session", json!({})).await;
    h.stop();
}

/// Sans loadstring ni get_studio_state : l'extrait part quand même, la réponse dit que la syntaxe n'est pas vérifiée,
/// et « Failed to parse » est expliqué ; le refus pendant un test repose sur le suivi interne de POP.
#[tokio::test]
async fn sans_verification_possible() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let mut c = config(port, "Place de test");
    // Le faux Studio lit ces variables par un petit lanceur : on passe par `env`.
    c.studio_mcp = vec![
        "env".into(),
        "FAUX_STUDIO_SANS_LOADSTRING=1".into(),
        "FAUX_STUDIO_SANS_ETAT=1".into(),
        env!("CARGO_BIN_EXE_faux-studio-mcp").into(),
    ];
    let h = pop_link::start(c).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["uefn"], "connected");
    let mut n = 0;
    let r = commande(&mut ws, &mut n, "luau_run", json!({ "code": "return 1" })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(
        r["data"]["syntaxe"]
            .as_str()
            .unwrap()
            .contains("non vérifiée"),
        "{r}"
    );
    let r = commande(&mut ws, &mut n, "luau_run", json!({ "code": "@@" })).await;
    let e = r["error"].as_str().unwrap();
    assert!(
        e.contains("Failed to parse") && e.contains("vérification de syntaxe par POP impossible"),
        "{e}"
    );
    commande(&mut ws, &mut n, "start_session", json!({})).await;
    let r = commande(&mut ws, &mut n, "actor_spawn", json!({ "class": "Part" })).await;
    assert!(
        r["error"].as_str().unwrap().contains("stop_playtest"),
        "{r}"
    );
    commande(&mut ws, &mut n, "stop_session", json!({})).await;
    let r = commande(&mut ws, &mut n, "actor_spawn", json!({ "class": "Part" })).await;
    assert_eq!(r["ok"], true, "{r}");
    h.stop();
}

/// Voir et jouer : capture (image MCP de Studio, ou fichier nommé), outils de joueur refusés hors test puis relayés
/// pendant un test ; recherche d'assets (vignettes, scripts) ; insertion qui rend les scripts de l'asset, par
/// InsertService ou par l'outil insert_asset de Studio ; état de Blender.
#[tokio::test]
async fn voir_jouer_chercher_inserer() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let h = pop_link::start(config(port, "Place de test")).unwrap();
    let (tcp, _) = tokio::time::timeout(Duration::from_secs(10), l.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let outils = attendre(&mut ws, "tools").await;
    assert_eq!(outils["roles"]["screenshot"], "screen_capture");
    assert_eq!(outils["roles"]["play_navigate"], "character_navigation");
    assert_eq!(outils["roles"]["asset_search"], "search_asset");
    let hello = attendre(&mut ws, "hello").await;
    assert_eq!(hello["proto"], pop_link::PROTO);
    let mut n = 0;

    // 1. Capture : l'image de Studio est rendue telle quelle (contenu image MCP), capture_id ajouté.
    let r = commande(&mut ws, &mut n, "screen_capture", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    let img = &r["data"]["_images"][0];
    assert_eq!(img["type"], "image");
    assert_eq!(img["mimeType"], "image/png");
    assert!(img["data"].as_str().unwrap().starts_with("iVBOR"));
    assert!(
        r["data"]["message"]
            .as_str()
            .unwrap()
            .contains("POP_Capture_1"),
        "{r}"
    );
    // Caméra placée : les deux positions, au format du schéma (tableaux).
    let r = commande(
        &mut ws,
        &mut n,
        "screen_capture",
        json!({ "camera_position": [0, 50, 40], "look_at_position": [0, 0, 0] }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(
        r["data"]["message"]
            .as_str()
            .unwrap()
            .contains("camera=[0.0,50.0,40.0]"),
        "{r}"
    );
    let r = commande(
        &mut ws,
        &mut n,
        "screen_capture",
        json!({ "camera_position": [0, 50, 40] }),
    )
    .await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"].as_str().unwrap().contains("donnez les deux"),
        "{r}"
    );

    // 2. Jouer sans test : refus clair, rien n'est envoyé à Studio.
    let r = commande(
        &mut ws,
        &mut n,
        "play_navigate",
        json!({ "position": [10, 3, 0] }),
    )
    .await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("Aucun test de jeu ne tourne"),
        "{r}"
    );
    // Pendant un test : aller à une position, à une instance, sauter, cliquer.
    let r = commande(&mut ws, &mut n, "start_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(
        &mut ws,
        &mut n,
        "play_navigate",
        json!({ "position": [10, 3, 0], "speed": 50 }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["message"], "Personnage → 10.0,3.0,0.0");
    let r = commande(
        &mut ws,
        &mut n,
        "play_navigate",
        json!({ "instance": "game.Workspace.Baseplate" }),
    )
    .await;
    assert_eq!(
        r["data"]["message"], "Personnage → game.Workspace.Baseplate",
        "{r}"
    );
    let r = commande(&mut ws, &mut n, "play_keyboard", json!({ "actions": [{ "action": "keyPress", "key_code": "Space" }, { "action": "wait", "wait_time_ms": 200 }] })).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["data"]["message"], "user_keyboard_input : 2 actions");
    let r = commande(
        &mut ws,
        &mut n,
        "play_keyboard",
        json!({ "actions": [{ "action": "keyPress", "key_code": "Espace" }] }),
    )
    .await;
    assert_eq!(r["ok"], false);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("touche « Espace » inconnue"),
        "{r}"
    );
    let r = commande(&mut ws, &mut n, "play_mouse", json!({ "actions": [{ "action": "mouseButtonClick", "mouse_button": "left", "x": 400, "y": 300 }] })).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(&mut ws, &mut n, "play_mouse", json!({ "actions": [] })).await;
    assert_eq!(r["ok"], false);
    let r = commande(&mut ws, &mut n, "stop_session", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = commande(
        &mut ws,
        &mut n,
        "play_keyboard",
        json!({ "actions": [{ "action": "keyPress", "key_code": "Space" }] }),
    )
    .await;
    assert_eq!(r["ok"], false, "test arrêté : refus");

    // 3. Recherche : Creator Store par défaut, vignette de Studio gardée, sinon celle de l'API Thumbnails ; scripts
    // dits par Studio, sinon à vérifier après insertion. (Sans images : pas de réseau dans les tests.)
    let r = commande(
        &mut ws,
        &mut n,
        "asset_search",
        json!({ "query": "arbre", "max_results": 50 }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    let res = r["data"]["results"].as_array().unwrap();
    assert_eq!(res.len(), 3);
    assert_eq!(res[0]["asset_id"], "111");
    assert_eq!(res[0]["name"], "Arbre");
    assert!(res[0]["thumbnail_url"]
        .as_str()
        .unwrap()
        .contains("assetIds=111"));
    assert_eq!(res[1]["asset_id"], "222");
    assert_eq!(res[1]["thumbnail_url"], "https://thumbnails.roblox.com/v1/assets?assetIds=222&size=420x420&format=Png&isCircular=false");
    assert_eq!(res[1]["contient_scripts"], true);
    assert!(res[2]["contient_scripts"]
        .as_str()
        .unwrap()
        .contains("à vérifier après insertion"));
    let r = commande(
        &mut ws,
        &mut n,
        "asset_search",
        json!({ "query": "erreur" }),
    )
    .await;
    assert_eq!(r["ok"], false);

    // 4. Insertion : les scripts de l'instance insérée sont rendus, par InsertService…
    let r = commande(
        &mut ws,
        &mut n,
        "asset_insert",
        json!({ "asset_id": 556, "name": "Porte" }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(
        r["data"]["scripts"][0]["path"], "Workspace.Porte.Script",
        "{r}"
    );
    // … ou par l'outil insert_asset de Studio quand InsertService refuse (instance adoptée par POP).
    let r = commande(
        &mut ws,
        &mut n,
        "asset_insert",
        json!({ "asset_id": 405, "name": "Banc" }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["data"]["created_ids"][0]
        .as_str()
        .unwrap()
        .starts_with("pop:"));
    assert_eq!(r["data"]["changed"][0]["name"], "Banc");
    assert_eq!(
        r["data"]["scripts"][0]["path"], "Workspace.Banc.Script",
        "{r}"
    );
    let r = commande(&mut ws, &mut n, "asset_insert", json!({ "asset_id": 1 })).await;
    assert_eq!(r["data"]["scripts"], json!([]), "{r}");

    // 5. Blender : état lu sans réseau ni Studio.
    let r = commande(&mut ws, &mut n, "blender_etat", json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["data"]["installe"].is_boolean());
    h.stop();
}

/// Studio écrit la capture dans un fichier et en donne le chemin : le relais lit l'image et la rend en contenu image.
#[tokio::test]
async fn capture_dans_un_fichier() {
    let f = std::env::temp_dir().join(format!("pop-capture-{}.png", std::process::id()));
    let cmd = vec![
        "/usr/bin/env".to_string(),
        format!("FAUX_STUDIO_CAPTURE_FICHIER={}", f.display()),
        env!("CARGO_BIN_EXE_faux-studio-mcp").to_string(),
    ];
    if !std::path::Path::new("/usr/bin/env").exists() {
        return;
    }
    let mut s = pop_link::studio::Studio::new(cmd, "Place de test");
    s.connect().await.unwrap();
    let r = s.capture(&json!({})).await.unwrap();
    assert_eq!(r["_images"][0]["mimeType"], "image/png");
    assert!(r["_images"][0]["data"]
        .as_str()
        .unwrap()
        .starts_with("iVBOR"));
    assert!(r["source"].as_str().unwrap().starts_with("fichier "), "{r}");
    let _ = std::fs::remove_file(f);
}
