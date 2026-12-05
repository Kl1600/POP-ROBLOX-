# POP Roblox

L'atelier de Kl1600 pour créer des expériences Roblox avec ses IA : tâches, planning, pages, tableau blanc, agents,
et le lien avec Roblox Studio. Copie de POP Forge (outil des créateurs UEFN), convertie pour Roblox, **pour un seul
utilisateur, entièrement sur son PC** : pas de site, pas de compte en ligne, pas d'abonnement.

| Dossier | Rôle | Techno |
|---|---|---|
| `server/` | Le serveur POP (bibliothèque `pop_server`) : tâches, planning, pages, tableau blanc, agents, serveur MCP de POP pour les IA. Lancé **dans** l'application, sur `127.0.0.1:8190` | Rust, Axum, SQLite |
| `web/` | L'interface | React, TypeScript, Vite |
| `link/` | Le relais (hérité d'UEFN Link), branché sur Roblox Studio à l'étape 2 | Rust |
| `forge/` | L'application de bureau « POP Roblox » | Tauri 2 |
| `KB/` | Décisions et savoir hérité | Markdown |

Règles de travail : `CLAUDE.md` et `BRIEF.md`. Fonctionnalités prévues : les issues du dépôt.

## Installer

Les installateurs **non signés** sont construits par le CI (onglet *Actions*, dernier passage vert sur `main`,
section *Artifacts*) : `pop-roblox-Windows`, `pop-roblox-macOS` (Apple Silicon), `pop-roblox-macOS-Intel`,
`pop-roblox-Linux`. Chaque artefact est un `.zip` à décompresser.

**Windows 10 ou 11**
- Lancer `POP Roblox_…_x64-setup.exe` (installation pour l'utilisateur, sans droits d'administrateur).
- SmartScreen : « Informations complémentaires » → « Exécuter quand même » (installateur non signé).

**macOS 10.15 ou plus récent** (Mac Apple Silicon : artefact `macOS` ; Mac Intel : `macOS-Intel`)
- Ouvrir le `.dmg`, glisser « POP Roblox » dans *Applications*.
- Première ouverture : clic droit sur l'application → « Ouvrir » → « Ouvrir » (application non signée). Si macOS dit
  que l'application est « endommagée » : `xattr -dr com.apple.quarantine "/Applications/POP Roblox.app"` dans le
  Terminal, puis l'ouvrir.
- macOS demande ensuite, au premier usage : le micro (dictée) et l'« Enregistrement de l'écran » (capture du jeu).
- La barre de la fenêtre garde les boutons de macOS, à gauche ; Cmd remplace Ctrl dans les raccourcis.

**Linux** (Ubuntu 22.04 ou plus récent, ou équivalent)
- `.deb` : `sudo apt install ./pop-roblox_…_amd64.deb`.
- `.AppImage` : `chmod +x POP*.AppImage` puis le lancer (il demande `libfuse2` sur certaines distributions).
- **Roblox Studio ne tourne pas sous Linux** (Roblox ne le prend pas en charge, Wine compris) : les écrans qui
  demandent Studio disent pourquoi ils sont absents. Tâches, planning, pages, tableau blanc, agents et Open Cloud
  marchent.

Ce qui dépend du système :

| | Windows | macOS | Linux |
|---|---|---|---|
| Roblox Studio (écrans Studio, tests dans Studio) | oui | oui | non (Roblox ne le permet pas) |
| Capture d'écran du jeu | oui | oui (autorisation demandée) | non |
| Blender (Texte 3D, Low Mesh) | oui, isolé | non : pas encore d'isolation propre | non : pas encore d'isolation propre |
| Agents IA : terminal intégré | oui | oui | oui |
| Agents IA : console externe | oui | Terminal, sans clé d'agent | terminal du bureau, sans clé d'agent |
| Dictée locale | oui | oui (autorisation du micro) | oui |

POP Roblox ne touche pas à POP Forge installé sur le même PC : autre identifiant (`app.pop.roblox`), autre dossier de
données, autres ports (8190 pour le serveur, 47900 pour le relais).

## Où sont les données

- Base : `pop-roblox.db` dans le dossier de données de l'application (Windows `%LOCALAPPDATA%\app.pop.roblox`,
  macOS `~/Library/Application Support/app.pop.roblox`, Linux `~/.local/share/app.pop.roblox`).
- Sauvegarde automatique chaque jour dans `sauvegardes/` à côté (14 jours gardés).

## Développer

```sh
cd web && npm ci && npm run build          # interface → web/dist
cd ../server && POP_JETON_LOCAL=essai cargo run   # serveur seul, affiche l'adresse d'entrée du compte local
cd ../forge && cargo run                    # l'application complète (serveur intégré)
```

Contrôles du CI : `cargo fmt --check && cargo test` dans `server/`, `link/`, `forge/` ; `npx tsc -b && npx vite build`
dans `web/`.
