# Domaine relais

Entrées sur le modèle de `KB/README.md`, la plus récente en haut. Seul l'agent de ce domaine écrit ici.

```
FAIT | #972 Blender : garder et importer dans UEFN les textures cuites ou peintes avec le modèle | 02/12
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : T_*.png gardées (enveloppe, galerie, bibliothèque), importées avec le mesh + consigne ; test bpy 5.2 (cuisson)
Reste : vérifier sur le vrai UEFN le lien matériau → texture (benybens, KB/UEFN.md)
Bloque : rien
```

```
FAIT | #956 Agents : être excellents en Blender (relais : enveloppe) | 01/12
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : enveloppe Blender : pop_materiau/finaliser/collision, mesures en cm, avertissements, 4 vues, erreur avec ligne
Reste : essai dans Forge (Windows) ; suite dans #958 (compétence, blender_build) et #959 (exemples)
Bloque : rien
```

```
EN COURS | #326 Forge · Outils : AutoVAT (animation FBX en Vertex Animation Texture), étude puis réalisation | 01/12
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : étude dans KB/UEFN.md, prototype tools/autovat_bake.py testé en local (écart 0,6 mm)
Reste : 5 vérifications sur le vrai UEFN (benybens), puis outil Forge, import, matériau
Bloque : bogue Epic FORT-1113646 (VAT noir depuis 41.00) à vérifier
```

```
FAIT | #785 UEFN : vérifier après chaque action que les fichiers sont marqués modifiés, et prévenir des changements non enregistrés | 30/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : PY_SALE après chaque action modifiante (échec si non marqué), message dirty toutes les 30 s, bandeau Forge et map, rappel MCP
Reste : test avec le vrai UEFN (benybens)
Bloque : rien
```

```
FAIT | #803 Relais : lancer une session de test UEFN par un agent (start_session) fait planter UEFN | 29/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : start_session jamais deux fois, aucune requête vers UEFN pendant le lancement, délai 290 s, message si UEFN tombe
Reste : test avec le vrai UEFN (GrassCutter)
Bloque : rien
```

```
EN COURS | #81 Forge F7 · Relais et serveur : poser un appareil classique | 21/11 01:30
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : action actor_spawn (asset ou modèle du niveau), MCP place_device, annulation par IA soumise à validation
Reste : test avec le vrai UEFN (chemin d'asset d'un appareil, spawn_actor_from_object)
EN COURS | #82 Forge F8 · Session de test pilotable par les IA (démarrer, arrêter, lire la sortie) | 21/11 02:00
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : actions relais start/stop_session et session_output (GetVerseOutput), outils MCP, aide du moteur sur compile_verse
Reste : test avec le vrai UEFN (noms d'arguments de StartSession à confirmer)
EN COURS | #90 Forge F16 · Relais : importer un fichier dans le projet UEFN | 21/11 01:50
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : actions asset_import (fichier du PC ou URL du serveur POP) et asset_delete, MCP import_asset, tests
Reste : test avec le vrai UEFN (AssetImportTask, dossier par défaut /<projet>/POP)
Bloque : rien
```

```
EN COURS | #77 Forge F3 · UEFN Link intégré à Forge | 20/11 23:30
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : relais dans Forge (config de pop-link), menu UEFN Link, état dans le titre, conflit pop-link.exe
Reste : test avec le vrai UEFN sur Windows
Bloque : rien
```

```
FAIT | #76 Forge F2 · Squelette de l'application Windows (Tauri 2) qui ouvre POP | 20/11 22:58
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : forge/ Tauri 2, page d'adresse, job CI Windows ; validé par Kl1600 sur Windows
Reste : rien
Bloque : rien
```

```
FAIT | #75 Forge F1 · Relais : faire de pop-link une bibliothèque réutilisable | 20/11 22:00
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : lib.rs (start → Handle), validé sur Mac par Kl1600
Reste : test avec le vrai UEFN, repris dans #77
Bloque : rien
```

```
INFO | PR #1 pop-link : piloter le vrai UEFN via ses toolsets MCP | 17/11 03:00
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : toolsets + call_tool, options, compilation, suppression annulable (T3D), testés sur VaultRush
Reste : tester CheckIn, PushChanges en session, réglages @editable
Bloque : rien
```

```
FAIT | #404 Forge remplace UEFN Link : une seule application, gratuite en mode relais | 26/11 18:30
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : Forge sans Pro = relais (écrans Pro en carte), « Créer les maps et relier », hello.app → bandeau ancien pop-link ; pop-link.exe retiré ; testé avec le vrai UEFN
Reste : rien
Bloque : rien
```

```
FAIT | #410 Forge : une console noire s'ouvre et se ferme toutes les 5 s (tasklist) | 26/11 19:30
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : pop_link::commande() = CREATE_NO_WINDOW (tasklist, lore_cmd) ; tasklist en CSV (nom coupé à 25 car.) ; 5 fenêtres → 0 mesuré sur le PC
Reste : rien
Bloque : rien
```

```
FAIT | #413 Forge : lancer Claude Code sur une tâche échoue (consigne lue comme --mcp-config) | 26/11 20:30
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : consigne avant --mcp-config (option à plusieurs valeurs) ; vrai Claude Code : ancien ordre = erreur, nouveau = list_maps OK
Reste : rien
Bloque : rien
```

```
FAIT | #79 Forge F5 · Mises à jour automatiques de Forge | 26/11 22:00
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : module updater Tauri (https seulement), /api/forge/latest, bandeau ; signé avec secrets ; CI : version de Forge à augmenter ; testé 0.2.90→0.2.91 et signature fausse refusée
Reste : signature Authenticode (#422)
Bloque : rien
```

```
FAIT | #153 Relais : détecter un nouveau projet UEFN et le relier tout seul, sans écraser les autres liens | 27/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : Forge relit les projets toutes les 30 s, /api/relay/discover, ajout à chaud, Accueil « Nouveaux projets » (Relier, Créer, Ignorer), pair garde les liens ; testé avec une Forge isolée
Reste : rien
Bloque : rien
```

```
EN REVUE | #351 Forge · Blender : installation au premier usage et lancement isolé | 28/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : link/src/blender.rs (4.5.11 LTS, SHA-256 publiée, zip dans %LOCALAPPDATA%\POP Forge\blender, AppContainer sans capacité + icacls, Job Object 4 Gio, arrêt à 120 s), enveloppe Python (scène vide, export GLB, triangles, aperçu Cycles CPU), action du relais blender_run, Forge → Outils → Blender (installer, essai)
Reste : critères (Forge) et (UEFN) à tester sur le PC Windows de benybens ; import GLB à vérifier (KB/UEFN.md)
Bloque : rien
```

```
EN REVUE | #324 Forge · Outils : texte 3D et texte 2D importés dans le projet UEFN | 28/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : link/src/texte3d.rs (réglages en JSON hors du script, Poppins ou Inter, OFL), Blender rend FBX (3D) ou PNG transparent (2D) ; Forge garde le fichier et sa licence dans « POP Forge\creations » ; Outils → Texte 3D et 2D (aperçu, import par asset_import, journalisé et annulable)
Reste : critères (UEFN) à tester sur le PC de benybens
Bloque : rien
```

```
EN REVUE | #325 Forge · Outils : Low Mesh (réduire les polygones avant import) | 28/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : link/src/lowmesh.rs (FBX/OBJ/GLB, Decimate de Blender, comptes et aperçus avant/après, export FBX) ; commande lowmesh_reduire (5 min au plus) ; Outils → Low Mesh (alerte au-delà de 30 000 sommets, import par asset_import)
Reste : critère (UEFN) à tester sur le PC de benybens
Bloque : rien
```

```
EN REVUE | #327 Forge · Outils : 3D Studio (modèle 3D depuis un texte ou une image) | 28/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : outil MCP blender_build (script de l'IA + export FBX, exécuté par le relais blender_run keep=true, FBX gardé dans « POP Forge\creations »), table studio3d_modeles (0069), routes liste/aperçu/accepter (asset_import, journalisé)/refuser/demandes (fil « studio3d »), compétence « studio3d », Outils → 3D Studio
Reste : critère (UEFN) à tester sur le PC de benybens ; image en entrée (seulement le texte pour l'instant)
Bloque : rien
```

```
FAIT | #538 Forge : UEFN s'ouvre sur un autre projet (heure UTC au lieu de locale) et états contradictoires | 28/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : LastOpenedTime = max(maintenant, plus récente des autres + 1 s) ; badge et bandeau « UEFN ouvert sur X » ; testé avec le vrai UEFN (GrassCutter présélectionné)
Piège : UEFN écrit LastOpenedTime dans VK_Projects en heure locale ; ne pas comparer avec une heure UTC
```

```
FAIT | #597 Forge · Journaux sur le disque : relais, erreurs et plantages, avec rotation et accès depuis Diagnostic | 28/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : link/src/journal.rs (forge.log, rotation 5 Mo × 3, secrets masqués) ; Forge 0.3.32 ; Diagnostic : dossier et dernières lignes
Reste : rien (critères 1 à 5 testés avec le vrai Forge, après #604 et #619 ; 6 par lecture du code)
Piège : compiler forge/ en local demande libclang (whisper-rs-sys) ; sinon, le workflow relais Windows
```

```
FAIT | #602 Forge · relais « hors ligne (POP injoignable) » à cause d'une ancienne adresse de POP | 28/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : link Cause (certificat / refusee / reseau) dans Ui.cause et le journal ; voyant selon la cause ; commande corriger_adresse_relais (server seul, liens gardés) ; bandeau Accueil/Réglages ; Forge 0.3.37
Piège : le bandeau vit dans le site (web/) : il n'apparaît dans Forge qu'une fois le serveur déployé
```

```
FAIT | #627 Forge · Journal : les erreurs du relais sont notées INFO au lieu d'ERREUR | 28/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : log_erreur / log_resultat dans link/src/lib.rs ; échecs en ERREUR dans forge.log ; testé avec le vrai Forge (0.3.37 → 0.3.40)
Piège : plusieurs agents sortent des versions de Forge en même temps : vérifier la version de main juste avant review et done
```

```
FAIT | #663 Forge · Terminal Claude : « Mode auto » au choix | 28/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : direct.rs `--permission-mode auto` (garde `--permission-prompt-tool stdio`) ; commande direct_mode (relance avec `--resume` de la session) ; mode réel lu dans le message `init` (permissionMode) ; repli en « Demander » si Claude Code refuse ; choix dans « + Terminal » et l'en-tête (localStorage pop.forge.claude.auto) ; Forge 0.3.43
Piège : les tests du terminal en direct sont #[cfg(unix)] (faux outil /bin/sh) : sous Windows, les lancer dans WSL (crate de test avec direct.rs + link/ + server/assets/polices)
```

```
FAIT | #690 Forge · écran de démarrage animé au lieu d'une fenêtre blanche | 29/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : fenêtre principale `.background_color(tauri::window::Color(0,0,0,255))` ; forge/ui : écran #demarrage (logo, roue, phrases PHRASES.connexion puis PHRASES.ouverture) ; carte() le remplace pour injoignable / changer / relier ; Forge 0.3.49
Piège : forge/ui se teste dans le navigateur avec un faux window.__TAURI__ (invoke('start') retardé) servi en http (le panneau n'agit pas sur un file://)
```

```
FAIT | #667 Forge · Blockout en couleurs : place_mesh accepte une couleur et une compétence « blockout » guide les IA | 29/11
Owner : benybens | Sur la tâche : Claude Code, pour benybens
Fait : color (13 rôles ou #RRGGBB) → MI_Blockout_<nom> dans /<projet>/POP/Blockout, réutilisée ; skills/blockout.md ; Forge 0.3.50 ; couleur vérifiée dans le vrai UEFN (PY_MESH lancé par execute_python)
Piège : un message de commit qui commence par « #667 » perd cette ligne quand git ouvre un éditeur (rebase) : git -c core.commentChar=';'
```

```
FAIT | #733 Forge · Agents : jetons de Codex et Gemini (Forge les jette en traduisant leur flux) | 29/11
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : direct.rs jetons_du_tour : `codex exec resume` donne dans turn.completed le CUMUL de la conversation (codex-cli 0.166 : 14 650 puis 29 320) ; CumulCodex par agent → usage du tour (entrée hors cache) dans result ; Forge 0.3.51
Reste : Gemini (#745), agy absent ici, rien relevé
```

```
FAIT | #770 Forge · Blender : choisir le disque d'installation | 29/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : blender::disques() (GetLogicalDrives + DRIVE_FIXED + place libre), installer(Some("D:")) → D:\POP Forge\blender, chemin gardé dans <Forge>\blender\emplacement.txt (installation()) ; dossier de travail des scripts inchangé ; Forge 0.3.58
Reste : installer sur D: avec le vrai Forge (pas de Windows ici)
```

```
FAIT | #802 Forge · Blender : script d'essai en échec « os error 203 » (isolation) | 29/11
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : cause = bloc d'environnement trop réduit passé à CreateProcessW pour l'AppContainer (ni USERPROFILE, ni LOCALAPPDATA, ni windir…) → ERROR_ENVVAR_NOT_FOUND ; variables_isolees() reprend les variables système (défauts sinon, sans PATH ni secrets), bloc_environnement() testé ; erreur lue juste après CreateProcessW ; RX sans héritage sur le dossier d'installation choisi ; Forge 0.3.60
Piège Windows : un processus AppContainer a besoin des variables système dans son environnement ; GetLastError se lit avant tout autre appel
Reste : script d'essai sur C: et sur D: avec le vrai Forge (pas de Windows ici)
```

```
FAIT | #815 Level design : catalogue d'assets Fortnite | 30/11
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : table fortnite_assets + graine Escape (395) ; search_assets, catalog_scan (mesure + vignette), catalog_validate (envoi en session, refus lus dans le journal, fenêtre fermée) ; refus et avertissements dans scatter_props/place_mesh/place_device ; PROTO 3 ; Forge 0.3.63
Piège : registre = BlueprintGeneratedClass ; Git Bash déforme « /Game/… » dans une variable d'environnement (MSYS_NO_PATHCONV=1)
```

```
FAIT | #817 Level design : kits modulaires (build_modular) | 30/11
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : fortnite_kit_pieces (ArtDeco_Bank, HLOD_City) ; modulaire.rs calcule murs, portes, fenêtres, dalles, escaliers à leur taille, garde-corps, immeubles ; refus avant envoi ; relais : un script, blockout masqué, modular_undo ; Forge 0.3.64
Reste : kit d'extérieur, rôles pilier et mur-fenêtre
```


```
FAIT | #854 UEFN : terrain peint d'après le plan (paint_terrain) | 30/11
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : serveur terrain.rs (zones du rez-de-chaussée → couche de l'usage, chemins devant, bords adoucis ; une PNG par couche : RVB = couche choisie, alpha = intensité) ; relais terrain_info / terrain_paint (sauvegarde PNG de chaque couche dans %LOCALAPPDATA%\POP Forge\terrain\<jeton>, mélange BLEND_TRANSLUCENT sur le GPU, import) / terrain_restore ; annulation journalisée ; refus sans terrain → aide « Créer un terrain » ; Forge 0.3.70
Piège : la sauvegarde reste sur le PC qui a peint : l'annulation depuis un autre PC est refusée
Reste : carte de hauteur (option du périmètre, non faite) ; aide Forge et ask_user (#855)
```

```
FAIT | #893 Passer en revue tous les kits Fortnite | 30/11
Owner : benybens | Sur la tâche : Claude Code, pour Yassine
Fait : 38 ensembles sondés, 2 701 pièces mesurées sur le vrai UEFN ; choix des pièces par taille ; 16 nouveaux kits (18 au total) dont toutes les pièces sont validées par envoi en session (3 tours de remplacement des pièces refusées) ; bâtiment témoin posé, capturé (trois quarts, face) et retiré pour chaque kit ; palettes tirées des captures ; list_kits rend preview {title, mood, palette, images}
Piège : des ensembles entiers sont refusés par Epic (Explorer) : toujours valider avant de proposer un kit
Reste : galerie dans Forge (#894)
```

```
FAIT | #954 Forge · Outils → Blender : galerie des modèles créés | 01/12
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : link/src/galerie.rs : chaque modèle (essai de Forge, blender_build) gardé dans « POP Forge\creations\blender\<id> » (modele.glb, apercu.png, FBX, infos.json avec nom, créateur, date, triangles, objets, taille) ; blender_run keep écrit là (local_path = le FBX de la galerie, gallery_id) ; le serveur passe le nom de l'agent (creator) ; commandes Forge blender_galerie / blender_fichier / blender_supprimer ; ForgeBlender : galerie relue toutes les 10 s, fiche avec aperçu 3D three.js (GLTFLoader, chargé à part), import par l'action asset_import ; Forge 0.3.76
Piège : un glTF sans matériau est « métal » par défaut : noir dans three.js sans reflets, l'aperçu le rend mat
Reste : rien ; publication dans la bibliothèque (#955)
```

```
FAIT | #964 Forge : passer Blender à la version 5.2 LTS (installation, isolation, export, exemples) | 02/12
Owner : Kl1600 | Sur la tâche : Claude Code, pour Kl1600
Fait : blender.rs en 5.2.5 (zip et .sha256 officiels), 4.5 installé → « Mettre à jour » sur le même disque, ancienne gardée ; enveloppe 5.x (use_nodes, fond du monde) ; banc 5/5 identique ; Forge 0.3.79
Reste : essai sur le vrai Windows (AppContainer + 5.2)
```
