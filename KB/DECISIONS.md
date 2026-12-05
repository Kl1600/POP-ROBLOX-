# Décisions de POP Roblox

Une ligne par décision, ajoutée en bas : date, décision, raison.

- 05/12/2026 · Le serveur POP tourne **dans** l'application (bibliothèque `pop-server` appelée par Forge), sur `127.0.0.1:8190`, base dans `%LOCALAPPDATA%\app.pop.roblox`. Raison : outil perso, tout en local (BRIEF §2.4).
- 05/12/2026 · Compte local unique créé et ouvert automatiquement : l'application donne au serveur un jeton à usage unique, aucun mot de passe à saisir. Raison : pas d'inscription, un seul utilisateur.
- 05/12/2026 · Identifiant `app.pop.roblox`, schéma de lien `pop-roblox://`, relais sur `127.0.0.1:47900`, réglages du relais dans `%APPDATA%\pop-roblox-link`. Raison : ne jamais toucher POP Forge installé sur le même PC.
- 05/12/2026 · `web/dist` n'est plus versionné : le CI construit l'interface puis l'installateur. Raison : moins de fichiers générés dans les commits.
- 05/12/2026 · Menu réduit pour le moment : Pages, Tableau blanc, Équipe, Documentation, Plan 2D et Bibliothèque masqués (code gardé). Raison : Kl1600 veut aller à l'essentiel (Studio, Open Cloud, Blender).
