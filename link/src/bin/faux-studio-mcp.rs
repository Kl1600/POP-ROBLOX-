//! Faux serveur MCP de Roblox Studio, pour les tests (aucun lien avec Roblox) : il parle MCP en stdio comme le vrai
//! (`StudioMCP` / `mcp.bat`), annonce les outils documentés par Roblox et simule une place en mémoire.
//!
//! `execute_luau` n'exécute pas de Luau : il reconnaît les scripts de POP par leur repère `-- POP:op=…`, lit leurs
//! paramètres JSON et applique l'opération à la place simulée, puis répond `POPJSON:{…}` comme le ferait le script.
//! Ce faux serveur prouve donc le chemin côté POP (protocole, `studio_id`, identifiants, annulation), pas le Luau
//! lui-même, qui reste à tester avec le vrai Roblox Studio.
//!
//! Variables : `FAUX_STUDIO_PLACE` (nom de la place, « Place de test » par défaut), `FAUX_STUDIO_SANS_STUDIO=1`
//! (aucun Studio ouvert).
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

const STUDIO_ID: &str = "studio-1";

#[derive(Clone)]
struct Inst {
    nom: String,
    classe: String,
    /// Chemin du parent (`Workspace`, `ServerStorage.POP_Corbeille`…).
    parent: String,
    pop: Option<String>,
    pos: [f64; 3],
    rot: [f64; 3],
    taille: [f64; 3],
    props: serde_json::Map<String, Value>,
}

struct Place {
    /// Clé : numéro de création (ordre stable).
    inst: BTreeMap<u64, Inst>,
    n: u64,
    guid: u64,
    sortie: Vec<String>,
    en_jeu: bool,
}

impl Place {
    fn chemin(&self, i: &Inst) -> String {
        format!("{}.{}", i.parent, i.nom)
    }
    fn ident(&self, i: &Inst) -> String {
        match &i.pop {
            Some(g) => format!("pop:{g}"),
            None => self.chemin(i),
        }
    }
    fn dans_corbeille(i: &Inst) -> bool {
        i.parent.starts_with("ServerStorage.POP_Corbeille")
    }
    fn trouver(&self, id: &str) -> Option<u64> {
        self.inst
            .iter()
            .find(|(_, i)| {
                !Self::dans_corbeille(i) && (self.ident(i) == id || self.chemin(i) == id)
            })
            .map(|(k, _)| *k)
    }
    fn nouveau_guid(&mut self) -> String {
        self.guid += 1;
        format!("g{}", self.guid)
    }
    fn fiche(&self, i: &Inst) -> Value {
        let part = i.classe != "Model" && i.classe != "Folder";
        let mut f = json!({ "id": self.ident(i), "name": i.nom, "type": if part { "part" } else { "model" }, "class": i.classe,
            "folder": i.parent, "hidden": false, "tags": [], "options": [], "props": i.props, "events": [] });
        if part {
            f["transform"] = json!({ "location": i.pos, "rotation": i.rot, "scale": i.taille });
        }
        f
    }
    fn ajouter(&mut self, i: Inst) -> u64 {
        self.n += 1;
        self.inst.insert(self.n, i);
        self.n
    }
}

fn vec3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ])
}

fn op(place: &mut Place, op: &str, a: &Value) -> Result<Value, String> {
    let ids: Vec<String> = a["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let mut r = json!({});
    match op {
        "lister" => {
            r["actors"] = json!(place
                .inst
                .values()
                .filter(|i| !Place::dans_corbeille(i))
                .map(|i| place.fiche(i))
                .collect::<Vec<_>>());
        }
        "fiches" => {
            let (mut f, mut m) = (vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => f.push(place.fiche(&place.inst[&k])),
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "actors": f, "missing": m });
        }
        "modifier" => {
            let (mut f, mut m, mut renames) = (vec![], vec![], serde_json::Map::new());
            let mut echecs: Vec<String> = vec![];
            for p in a["patches"].as_array().into_iter().flatten() {
                let id = p["id"].as_str().unwrap_or("");
                let Some(k) = place.trouver(id) else {
                    m.push(id.to_string());
                    continue;
                };
                if place.inst[&k].pop.is_none() {
                    let avant = place.chemin(&place.inst[&k]);
                    let g = place.nouveau_guid();
                    place.inst.get_mut(&k).unwrap().pop = Some(g.clone());
                    renames.insert(avant, json!(format!("pop:{g}")));
                }
                let ch = &p["changes"];
                let i = place.inst.get_mut(&k).unwrap();
                if let Some(n) = ch["name"].as_str() {
                    i.nom = n.into();
                }
                if let Some(t) = ch["transform"].as_object() {
                    if let Some(v) = t.get("location").and_then(vec3) {
                        i.pos = v;
                    }
                    if let Some(v) = t.get("rotation").and_then(vec3) {
                        i.rot = v;
                    }
                    if let Some(v) = t.get("scale").and_then(vec3) {
                        i.taille = v;
                    }
                }
                for (k2, v) in ch["props"].as_object().into_iter().flatten() {
                    if k2 == "Inconnue" {
                        echecs.push(format!("{} · {k2} : propriété inconnue", i.nom));
                    } else {
                        i.props.insert(k2.clone(), v.clone());
                    }
                }
                f.push(k);
            }
            let fiches: Vec<Value> = if echecs.is_empty() {
                f.iter().map(|k| place.fiche(&place.inst[k])).collect()
            } else {
                vec![]
            };
            r = json!({ "actors": fiches, "missing": m, "echecs": echecs, "renames": renames });
        }
        // Blender → Roblox : InsertService:LoadAsset simulé ; l'asset 404 n'appartient pas au créateur.
        "inserer" => {
            let id = a["asset_id"].as_i64().unwrap_or(0);
            if id == 404 {
                return Err(format!(
                    "POP_LOADASSET:User is not authorized to access Asset {id}"
                ));
            }
            let attendu = vec3(&a["attendu"]).unwrap_or([4.0, 4.0, 4.0]);
            let mut props = serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]);
            if let Some(t) = a["texture"].as_str() {
                props.insert("TextureID".into(), json!(t));
            }
            let i = Inst {
                nom: a["name"].as_str().unwrap_or("Model").into(),
                classe: "Model".into(),
                parent: a["folder"]
                    .as_str()
                    .filter(|f| !f.is_empty())
                    .unwrap_or("Workspace")
                    .into(),
                pop: Some(place.nouveau_guid()),
                pos: vec3(&a["location"]).unwrap_or([0.0; 3]),
                rot: [0.0; 3],
                taille: attendu,
                props,
            };
            let ident = place.ident(&i);
            let f = place.fiche(&i);
            place.ajouter(i);
            // Importé 3,57 fois trop grand (mètres lus comme studs), remis à la taille attendue.
            r = json!({ "id": ident, "actors": [f], "echelle": 0.28, "textures": if a["texture"].is_null() { 0 } else { 1 }, "meshparts": 1, "taille": attendu });
        }
        "poser" => {
            let mut i = if let Some(like) = a["like"].as_str().filter(|l| !l.is_empty()) {
                let k = place
                    .trouver(like)
                    .ok_or_else(|| format!("instance modèle introuvable : {like}"))?;
                place.inst[&k].clone()
            } else {
                Inst {
                    nom: a["class"].as_str().unwrap_or("Part").into(),
                    classe: a["class"].as_str().unwrap_or("Part").into(),
                    parent: "Workspace".into(),
                    pop: None,
                    pos: [0.0; 3],
                    rot: [0.0; 3],
                    taille: [4.0, 1.0, 2.0],
                    props: serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]),
                }
            };
            i.pop = Some(place.nouveau_guid());
            if let Some(n) = a["name"].as_str() {
                i.nom = n.into();
            }
            if let Some(f) = a["folder"].as_str().filter(|f| !f.is_empty()) {
                i.parent = f.into();
            }
            if let Some(v) = vec3(&a["location"]) {
                i.pos = v;
            }
            if let Some(v) = vec3(&a["rotation"]) {
                i.rot = v;
            }
            if let Some(v) = vec3(&a["size"]) {
                i.taille = v;
            }
            let id = place.ident(&i);
            let f = place.fiche(&i);
            place.ajouter(i);
            r = json!({ "id": id, "actors": [f] });
        }
        "dupliquer" => {
            let (mut nouveaux, mut fiches, mut m) = (vec![], vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => {
                        let mut i = place.inst[&k].clone();
                        i.pop = Some(place.nouveau_guid());
                        nouveaux.push(place.ident(&i));
                        fiches.push(place.fiche(&i));
                        place.ajouter(i);
                    }
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "ids": nouveaux, "actors": fiches, "missing": m });
        }
        "supprimer" => {
            let (mut saved, mut m) = (vec![], vec![]);
            for id in &ids {
                match place.trouver(id) {
                    Some(k) => {
                        if place.inst[&k].pop.is_none() {
                            let g = place.nouveau_guid();
                            place.inst.get_mut(&k).unwrap().pop = Some(g);
                        }
                        let i = place.inst.get_mut(&k).unwrap();
                        saved.push(json!({ "id": id, "pop": i.pop, "parent": i.parent, "parent_chemin": i.parent }));
                        i.parent = "ServerStorage.POP_Corbeille".into();
                    }
                    None => m.push(id.clone()),
                }
            }
            r = json!({ "saved": saved, "missing": m });
        }
        "restaurer" => {
            let (mut ids2, mut fiches, mut m) = (vec![], vec![], vec![]);
            for s in a["saved"].as_array().into_iter().flatten() {
                let k = place
                    .inst
                    .iter()
                    .find(|(_, i)| {
                        Place::dans_corbeille(i) && i.pop.as_deref() == s["pop"].as_str()
                    })
                    .map(|(k, _)| *k);
                match k {
                    Some(k) => {
                        let i = place.inst.get_mut(&k).unwrap();
                        i.parent = s["parent"].as_str().unwrap_or("Workspace").into();
                        let i = place.inst[&k].clone();
                        ids2.push(place.ident(&i));
                        fiches.push(place.fiche(&i));
                    }
                    None => m.push(s["id"].clone()),
                }
            }
            r = json!({ "ids": ids2, "actors": fiches, "missing": m });
        }
        "selectionner" => {
            r["n"] = json!(ids.iter().filter(|i| place.trouver(i).is_some()).count());
        }
        _ => return Err(format!("script inconnu : {op}")),
    }
    Ok(r)
}

fn outil(nom: &str, desc: &str, props: Value) -> Value {
    json!({ "name": nom, "description": desc, "inputSchema": { "type": "object", "properties": props } })
}

fn outils() -> Vec<Value> {
    let sid = json!({ "type": "string", "description": "Studio instance ID" });
    vec![
        outil(
            "list_roblox_studios",
            "Lists connected Studio instances",
            json!({}),
        ),
        outil(
            "execute_luau",
            "Runs Luau code",
            json!({ "studio_id": sid, "datamodel_type": { "type": "string", "enum": ["Edit", "Client", "Server"] }, "code": { "type": "string" } }),
        ),
        outil(
            "script_read",
            "Reads a script",
            json!({ "studio_id": sid, "path": { "type": "string" } }),
        ),
        outil(
            "start_stop_play",
            "Starts or stops a playtest",
            json!({ "studio_id": sid, "mode": { "type": "string", "enum": ["start_play", "run_server", "stop"] } }),
        ),
        outil(
            "get_console_output",
            "Output log",
            json!({ "studio_id": sid }),
        ),
        outil(
            "get_studio_state",
            "Play state",
            json!({ "studio_id": sid }),
        ),
        outil("save_place", "Saves the place", json!({ "studio_id": sid })),
        outil(
            "search_game_tree",
            "Instance hierarchy",
            json!({ "studio_id": sid }),
        ),
    ]
}

fn texte(t: impl Into<String>, erreur: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": erreur })
}

fn appel(place: &mut Place, nom: &str, a: &Value) -> Value {
    if nom != "list_roblox_studios" && a["studio_id"] != STUDIO_ID {
        return texte(
            format!("studio_id manquant ou inconnu : {}", a["studio_id"]),
            true,
        );
    }
    match nom {
        "list_roblox_studios" => {
            if std::env::var("FAUX_STUDIO_SANS_STUDIO").as_deref() == Ok("1") {
                return texte("[]", false);
            }
            let p = std::env::var("FAUX_STUDIO_PLACE").unwrap_or_else(|_| "Place de test".into());
            texte(
                json!({ "studios": [{ "studio_id": STUDIO_ID, "name": p, "place_id": 0 }] })
                    .to_string(),
                false,
            )
        }
        "execute_luau" => {
            if a["datamodel_type"] != "Edit" {
                return texte("datamodel_type requis", true);
            }
            let code = a["code"].as_str().unwrap_or("");
            let Some(o) = code
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("-- POP:op="))
            else {
                return texte("Luau non simulé par le faux serveur", true);
            };
            let args = code
                .split_once("[=====[")
                .and_then(|(_, r)| r.split_once("]=====]"))
                .and_then(|(j, _)| serde_json::from_str::<Value>(j).ok())
                .unwrap_or(Value::Null);
            match op(place, o, &args) {
                Ok(r) => texte(format!("POPJSON:{r}"), false),
                Err(e) => texte(e, true),
            }
        }
        "start_stop_play" => {
            let start = a["mode"] == "start_play";
            place.en_jeu = start;
            place.sortie.push(if start {
                "Partie lancée".into()
            } else {
                "Partie arrêtée".to_string()
            });
            texte(
                if start {
                    "Playtest started"
                } else {
                    "Playtest stopped"
                },
                false,
            )
        }
        "get_console_output" => texte(place.sortie.join("\n"), false),
        "get_studio_state" => texte(
            json!({ "mode": if place.en_jeu { "play" } else { "edit" } }).to_string(),
            false,
        ),
        "save_place" => texte("Place saved", false),
        _ => texte("outil non simulé", true),
    }
}

fn main() {
    let mut place = Place {
        inst: BTreeMap::new(),
        n: 0,
        guid: 0,
        sortie: vec![],
        en_jeu: false,
    };
    place.ajouter(Inst {
        nom: "Baseplate".into(),
        classe: "Part".into(),
        parent: "Workspace".into(),
        pop: None,
        pos: [0.0, -10.0, 0.0],
        rot: [0.0; 3],
        taille: [512.0, 20.0, 512.0],
        props: serde_json::Map::from_iter([("Anchored".to_string(), json!(true))]),
    });
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    // Comme un vrai programme, il peut écrire autre chose que du JSON : le client doit l'ignorer.
    writeln!(out, "Faux Studio MCP prêt").ok();
    out.flush().ok();
    let mut ping_envoye = false;
    for ligne in stdin.lock().lines() {
        let Ok(ligne) = ligne else { break };
        let Ok(v) = serde_json::from_str::<Value>(&ligne) else {
            continue;
        };
        let Some(id) = v.get("id").cloned() else {
            continue; // notification
        };
        if v.get("method").is_none() {
            continue; // réponse du client (à notre ping)
        }
        let p = &v["params"];
        let res = match v["method"].as_str().unwrap_or("") {
            "initialize" => {
                json!({ "protocolVersion": "2025-06-18", "capabilities": { "tools": {} }, "serverInfo": { "name": "faux-studio", "version": "0" } })
            }
            "ping" => json!({}),
            "tools/list" => {
                // Une requête du serveur au client avant la réponse : le client doit y répondre et continuer.
                if !ping_envoye {
                    ping_envoye = true;
                    writeln!(
                        out,
                        "{}",
                        json!({ "jsonrpc": "2.0", "id": "srv-1", "method": "ping" })
                    )
                    .ok();
                }
                // Deux pages : le client doit suivre `nextCursor`.
                let t = outils();
                if p["cursor"] == "2" {
                    json!({ "tools": t[4..] })
                } else {
                    json!({ "tools": t[..4], "nextCursor": "2" })
                }
            }
            "tools/call" => appel(
                &mut place,
                p["name"].as_str().unwrap_or(""),
                &p["arguments"],
            ),
            m => {
                writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("méthode inconnue : {m}") } })).ok();
                out.flush().ok();
                continue;
            }
        };
        writeln!(
            out,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "result": res })
        )
        .ok();
        out.flush().ok();
    }
}
