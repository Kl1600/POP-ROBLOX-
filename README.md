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

Les installateurs **non signés** sont construits par le CI (onglet *Actions*, artefacts `pop-roblox-Windows`,
`pop-roblox-macOS`, `pop-roblox-Linux`).

- Windows : lancer le `.exe` (« Informations complémentaires » → « Exécuter quand même » si SmartScreen s'affiche).
- macOS : ouvrir le `.dmg`, glisser l'application, puis clic droit → « Ouvrir » la première fois.
- Linux : `.AppImage` ou `.deb`. **Roblox Studio n'existe pas sous Linux** : tout marche sauf ce qui passe par Studio.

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
