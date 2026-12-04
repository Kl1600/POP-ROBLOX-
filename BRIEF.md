# Brief : POP Roblox, une copie de POP Forge convertie pour Roblox Studio

À donner tel quel à l'agent qui fera le projet. Rédigé le 04/12/2026 pour Kl1600.

## 1. Le but en une phrase

Faire **POP Roblox** : une copie de POP Forge (outil pour les créateurs Fortnite/UEFN) convertie pour **Roblox Studio**,
pour **Kl1600 seul**, sur **son PC Windows**, dans un dépôt GitHub **séparé et privé**.

## 2. Règles absolues

1. **Ne jamais toucher à POP Forge, même en lecture.** Le dépôt `Kl1600/SaaS-POP-UEFN` est **interdit** à l'agent :
   pas de clone, pas d'`add_repo`, pas de `gh` ni d'API GitHub dessus, pas d'issue, pas de commentaire. La copie est
   **déjà faite** dans ce dépôt (commit d'origine `1641b131`, sans historique) : tout ce qu'il faut est ici.
2. **Aucun lien entre les deux projets** après la copie : pas de sous-module, pas de dépendance, pas d'appel au serveur
   pop-uefn.com, pas de compte POP, pas de secrets de POP, pas de workflow qui touche l'autre dépôt.
3. Le nouveau dépôt : **`Kl1600/POP-ROBLOX-`** (privé, vide au départ, branche `main`).
4. **Pour Kl1600 seul** : pas de vente, pas de Stripe, pas d'inscription publique, pas d'hébergement, pas de vitrine.
   Tout tourne en local sur son PC.
5. **Tout en français** (interface, messages, commentaires), comme POP Forge. Style identique : noir et blanc,
   barre latérale noire, thèmes clair et sombre, **pas de violet**.
6. **Pas de données de démo** : tout ce qui s'affiche est réel.
7. **Jamais de secret** (jeton, mot de passe, clé) dans un fichier, un commit ou une issue.
8. **Ne pas toucher aux tâches ni aux branches de benybens** (co-auteur de POP Forge). Kl1600 le prévient lui-même que
   le code est réutilisé pour un projet perso.
9. Réponses à Kl1600 : très courtes, en français, en listes simples.

## 3. Ce qu'est POP Forge (le code source à copier)

Copié dans ce dépôt depuis POP Forge (commit `1641b131`, 04/12/2026), environ 670 fichiers. Les workflows GitHub de
POP ont été retirés et son `AGENTS.md` est rangé dans `KB/AGENTS-POP-FORGE-origine.md` (pour information seulement).

| Dossier | Rôle | Techno |
|---|---|---|
| `server/` | Serveur : comptes, studios, maps, tâches, planning, pages, tableau blanc, IA locale (`engine.rs`), serveur MCP de POP pour les agents (`mcp.rs`, `mcp_sse.rs`), relevés Epic, Stripe… 87 migrations SQL | Rust, Axum, SQLite (sqlx) |
| `web/` | Interface (toutes les pages), `web/dist` versionné, traductions `tr()` + `web/src/i18n/app-en.ts` | React, TypeScript, Vite |
| `link/` | Relais : pilote UEFN par son serveur MCP local (`127.0.0.1:8000/mcp`), Lore, fichiers Verse, Blender, journal annulable | Rust |
| `forge/` | Application Windows « POP Forge » (embarque `link/`, terminal des agents, dictée, mises à jour auto) | Tauri (Rust) |
| `tools/` | `task.py` (circuit des issues de POP), i18n, hooks git | Python |
| `deploy/`, `Dockerfile`, `.github/workflows/` | Mise en ligne sur le serveur Hetzner, Discord, garde de `main`, construction de l'installateur | Bash, GitHub Actions |
| `KB/` | Base de connaissances (décisions, savoir UEFN, journaux d'agents) | Markdown |

Lire d'abord : `CLAUDE.md`, `README.md`, `KB/AGENTS-POP-FORGE-origine.md` (pour comprendre, pas pour l'appliquer), `KB/UEFN.md`, `link/src/mcpdriver.rs`, `server/src/uefn.rs`, `server/src/verse.rs`.

## 4. Correspondances UEFN → Roblox

| POP Forge (UEFN) | POP Roblox |
|---|---|
| Serveur MCP d'UEFN `127.0.0.1:8000/mcp` (HTTP) | **Serveur MCP intégré à Roblox Studio** (Assistant → … → Gérer les serveurs MCP → « Activer Studio comme serveur MCP »). Il fonctionne en **stdio** : le client lance un processus local. Outils connus : `list_roblox_studios`, `set_active_studio`, exécution de Luau, lecture/écriture de la place, tests de jeu, `generate_procedural_model`. Doc : https://create.roblox.com/docs/studio/mcp |
| Verse (fichiers `.verse`, compilation) | **Luau** (Scripts, LocalScripts, ModuleScripts dans l'arbre de la place) |
| Acteurs, appareils (devices) UEFN | Instances Roblox (Parts, Models, Scripts, services) |
| Lore (réservation de fichiers, check-in) | Team Create / Collaborative Editing de Roblox (à étudier) ; sinon retirer |
| Session de test UEFN | Play / Run de Studio via le MCP |
| Revenus Epic (engagement), Discover, Creator Portal | Statistiques et revenus Roblox (DevEx, Creator Hub), **plus tard** |
| Règles Epic (Vérification avant publication) | Règles Roblox (Community Standards, âge, publication) |
| Bibliothèque d'assets, Blender → UEFN | On garde : Blender → import FBX/OBJ dans Roblox (MeshPart) |
| Tâches, planning, calendrier, plan 2D, pages, tableau blanc, agents, Orchestrateur | **On garde tel quel** |

## 5. À retirer (inutile pour un outil perso en local)

- Stripe, abonnements, codes promo, offre gratuite/Pro, limites de maps (`billing.rs`, `stripe.rs`, `promos.rs`, `money.rs` côté abonnement).
- Vitrine, landing, pages légales, `/docs` public, admin du site, inscription, demandes de bêta, e-mails.
- Mise en ligne : `deploy/`, `Dockerfile`, workflows `deployer`, `docker`, `publier-image`, `discord-issues`, `garde-main`, `regles-taches`.
- Relevés Fortnite (`analytics.rs`, `discover.rs`) et tout ce qui appelle `api.fortnite.com` ou pop-uefn.com.
- Mise à jour automatique de Forge vers pop-uefn.com (`forge/src/maj.rs`) : à couper.
- `tools/task.py`, ses hooks et les règles d'issues de POP (propres au dépôt POP).
- Contenu de `KB/` propre à POP et à UEFN : garder seulement ce qui sert, réécrire `AGENTS.md` / `CLAUDE.md` pour ce dépôt.
- Les binaires de `web/public/downloads/` (installateur de POP Forge).

Les **migrations SQL** : repartir d'une base propre est permis (nouveau projet), mais ne pas modifier une migration une
fois publiée dans le nouveau dépôt.

## 6. Étapes (une PR par étape dans le nouveau dépôt, petites et testées)

**Étape 1, rendre la copie autonome (environ 1 jour)**
- La copie est déjà sur `main` (premier commit « Copie de POP Forge (1641b131) »). Ne rien recopier depuis POP Forge.
- Renommer partout POP Forge → **POP Roblox** (titre, identifiant Tauri `identifier` différent pour ne pas écraser
  POP Forge installé chez Kl1600, dossier `%LOCALAPPDATA%` différent, ports locaux différents de ceux de POP Forge).
- Retirer ce que liste le §5 ; le serveur tourne en local dans l'application (compte local unique pour Kl1600).
- CI simple (GitHub Actions) : `cargo fmt --check && cargo test` (server, link, forge), `npx tsc -b && npx vite build`,
  et construction de l'installateur Windows **non signé** (artefact téléchargeable).
- Critère : l'application s'installe et s'ouvre sur le PC de Kl1600 ; tâches, planning, pages, tableau blanc marchent.

**Étape 2, connexion à Roblox Studio (environ 2 jours)**
- Remplacer le pilote MCP d'UEFN (`link/src/mcpdriver.rs` et ses appelants) par un pilote du MCP de Roblox Studio (stdio).
- Écran « Diagnostic » : Studio trouvé ? MCP activé ? place ouverte ?
- Garder : journal de chaque action, annulation, validation humaine avant toute suppression demandée par une IA.
- Outils MCP de POP pour les agents : adapter ceux de UEFN (lister, placer, modifier, supprimer, lancer un test)
  aux instances Roblox.
- Critère : un agent connecté à POP Roblox crée une Part dans une place ouverte, la déplace, l'annule.

**Étape 3, Luau et vérifications (1 à 2 jours)**
- Éditeur Verse → éditeur **Luau** (lecture/écriture des scripts de la place via le MCP, coloration Luau).
- Compétences des agents (`get_skill`) : remplacer les compétences UEFN/Verse par Roblox/Luau.
- « Lancer et suivre » / Vérification : règles Roblox à la place des règles Epic.
- Critère : un agent écrit un script Luau, lance un test de jeu, lit la sortie.

**Étape 4, plus tard** : Blender → Roblox, revenus et statistiques Roblox, Team Create.

## 7. Vérifier avant de dire « fini »

- Lancer soi-même compilation et tests ; dire pour chaque critère le genre de preuve : *compilé*, *testé en local*,
  *testé avec le vrai Roblox Studio*, *lecture du code seulement*.
- Le vrai Roblox Studio n'est que sur le PC Windows de Kl1600 : ce qui demande Studio se teste avec lui, ne jamais
  inventer de preuve.
- Rien d'irréversible sur une vraie place de Kl1600 sans son accord : tester sur une place de test.

## 8. Ce que Kl1600 doit faire de son côté

- Roblox Studio à jour, MCP activé (Assistant → … → Gérer les serveurs MCP).
- Une place de test vide pour les essais.
- Installer l'application de chaque étape et dire ce qui marche ou pas.
