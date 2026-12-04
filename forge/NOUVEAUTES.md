# Nouveautés de POP Forge

Une entrée par version de `forge/tauri.conf.json` (#437) : `## version · date`, puis 1 à 5 lignes en français.
Le workflow « relais Windows » en tire les notes de la mise à jour ; le CI refuse une version sans entrée.

## 0.3.80 · 02/12/2026
- Blender : les textures cuites ou peintes d'un modèle (T_*.png) restent avec lui dans la galerie, sont importées dans UEFN dans le même dossier que le mesh et publiées avec lui dans la bibliothèque.

## 0.3.79 · 02/12/2026
- Blender passe à la version 5.2 LTS : Outils → Blender propose la mise à jour sur le même disque si Blender 4.5 est installé (l'ancienne version n'est pas effacée).

## 0.3.78 · 01/12/2026
- Blender : un modèle de la galerie importé dans UEFN (par vous ou par un agent) est publié dans la bibliothèque publique, avec son aperçu, une seule fois ; la galerie montre « Publié dans la bibliothèque ».

## 0.3.77 · 01/12/2026
- Blender : les scripts des IA disposent d'outils de finition pour UEFN (matériau, pivot au sol, UV, collision), et Forge mesure le modèle (dimensions en cm, matériaux, avertissements) et le montre sous 4 angles ; une erreur de script indique sa ligne.

## 0.3.76 · 01/12/2026
- Outils → Blender : galerie des modèles faits dans Blender (essai, ou agent avec blender_build) : vignette, nom, date, triangles, objets, taille et créateur ; clic pour l'aperçu 3D qu'on tourne à la souris, « Importer dans UEFN » (journalisé et annulable) et « Supprimer ».
- L'essai Blender prend un nom et garde un FBX prêt à importer.

## 0.3.75 · 01/12/2026
- Version gratuite : « Créer les maps et relier » avec plusieurs projets relie la première map et dit pourquoi les autres projets ne sont pas reliés, au lieu d'échouer au milieu.

## 0.3.74 · 30/11/2026
- Notes de version complétées (aucun changement visible).

## 0.3.73 · 30/11/2026
- « Ouvrir dans UEFN » juste après avoir fermé UEFN : Forge attend qu'UEFN ait fini de se fermer au lieu de lancer un UEFN qui s'arrêtait aussitôt.
- Forge ne reste plus bloqué sur « UEFN démarre… » quand UEFN ne s'est pas lancé : les boutons reviennent et Forge le dit.

## 0.3.71 · 30/11/2026
- Page de connexion de Forge : « Retour au studio » et un code d'appairage sans renvoi à l'ancien Organiseur du site.
- Les consignes données à vos IA disent « POP Forge » ; plus de bouton « Télécharger Forge » dans Forge.

## 0.3.70 · 30/11/2026
- Terrain : votre IA peut peindre le sol de votre terrain d'après le plan (gravier sur la place, terre sur les chemins…), en une action annulable qui remet le terrain à l'identique.

## 0.3.69 · 30/11/2026
- Correction interne des tests du relais (aucun changement visible).

## 0.3.68 · 30/11/2026
- Level design : nouvelles méthodes pour les IA (compétences « level-design » et « habillage ») ; outils d'essai du relais seulement, rien ne change pour vous.

## 0.3.67 · 30/11/2026
- Après chaque action d'une IA sur le niveau, Forge vérifie qu'UEFN a bien marqué les acteurs comme modifiés ; sinon l'action est notée en échec, au lieu d'être perdue à la fermeture d'UEFN.
- Bandeau « N changements non enregistrés depuis X min » au-delà de 15 min sans Ctrl+S ni check-in Lore, et rappel aux IA.

## 0.3.66 · 30/11/2026
- Habillage par zones : les IA habillent une zone du plan selon son usage (place, rue, bureau…), en groupes, sans rien poser sur les chemins ni les portes. Les plantes se traversent.

## 0.3.65 · 30/11/2026
- Plan 2D : chaque zone a un usage (place, jardin, rue…) et peut être un repère ; « Valider le plan » et l'image de chaque étage. Les IA ne construisent le blockout que d'après un plan que vous avez validé.

## 0.3.64 · 30/11/2026
- Kits modulaires : les IA peuvent remplacer un blockout par de vraies pièces de Fortnite (murs, sols, portes, escaliers, garde-corps, immeubles), en une seule action annulable. Le blockout est masqué, pas supprimé.

## 0.3.63 · 30/11/2026
- Catalogue des assets de Fortnite : les IA peuvent mesurer de nouveaux props (avec une vignette) et, si vous le demandez, les faire valider par un envoi en session. Rien ne reste dans le niveau.

## 0.3.62 · 30/11/2026
- « Reprendre là où j’en étais » et « Ouvrir UEFN » : plus d’erreur « UEFN est déjà ouvert » pendant qu’UEFN démarre ; les boutons attendent qu’il soit relié.

## 0.3.61 · 29/11/2026
- Session de test lancée par un agent : jamais deux lancements à la fois, rien d’autre n’est envoyé à UEFN pendant le lancement, et un message clair si UEFN se ferme pendant ce temps.

## 0.3.60 · 29/11/2026
- Blender : le script d’essai démarre de nouveau dans son isolation (plus de « os error 203 »), sur C: comme sur un autre disque.

## 0.3.59 · 29/11/2026
- Bibliothèque : l’envoi d’un asset passe par POP (plus de « Failed to fetch ») ; on peut envoyer un dossier entier (mesh et textures) avec un titre.
- « Ajouter au projet » d’un asset en dossier importe tous ses fichiers dans UEFN.

## 0.3.58 · 29/11/2026
- Outils → Blender : choisissez le disque d’installation (C:, D:…), avec sa place libre ; Blender va dans `<disque>:\POP Forge\blender` et les outils 3D l’y retrouvent. Un disque trop plein est refusé avec un message clair.

## 0.3.57 · 29/11/2026
- Après un plantage de Forge, la page Agents propose « Reprendre » : l’agent revient avec sa conversation et sa tâche.

## 0.3.56 · 29/11/2026
- Réglages → « Vérifier les mises à jour » marche aussi sans adresse de POP enregistrée (plus de « Forge n’est relié à aucun POP »).

## 0.3.55 · 29/11/2026
- Dictée vocale : plus de délai à l’appui, juste un micro qui grossit avec votre voix, et une voix normale ou basse suffit (volume ajusté automatiquement avant la transcription). La dictée suit la langue de Forge ; « Écouter la dernière dictée » est retiré (moins de mémoire utilisée).

## 0.3.54 · 29/11/2026
- Correctif important : un acteur déplacé, tourné ou redimensionné par une IA est maintenant enregistré. Avant, il bougeait dans l'éditeur mais n'était ni sauvegardé, ni archivé, ni envoyé en session, et revenait à sa place à la fermeture d'UEFN.

## 0.3.53 · 29/11/2026
- Agents : cliquer sur un agent met le curseur dans sa barre d’écriture ; on peut ranger les agents en les glissant (ou Alt+← / Alt+→), « Disposition par défaut » remet l’ordre d’origine.

## 0.3.52 · 29/11/2026
- Dictée vocale : le premier mot n’est plus coupé. Quand vous cliquez dans un champ de texte, Forge prépare le micro (20 secondes) et garde la demi-seconde d’avant l’appui. Réglages → « Écouter la dernière dictée » : le son reçu et ce que Whisper a compris. Transcription plus juste (amorce en français, silences retirés), langue de la dictée réglable (français par défaut, même avec l’interface en anglais), et « Retranscrire sans la carte graphique » pour savoir si la carte est en cause.

## 0.3.51 · 29/11/2026
- Agents : les jetons de Codex s’affichent à la fin de chaque tour et dans le total de la session, comme ceux de Claude.

## 0.3.50 · 29/11/2026
- Blockout en couleurs : les IA posent des blocs colorés selon leur rôle (sol, murs, chemins, couvertures, équipes, objectifs, danger…) au lieu de blocs tout blancs.

## 0.3.49 · 29/11/2026
- Au lancement, plus de fenêtre blanche : le logo POP s'anime avec un indicateur de chargement et de petites phrases sur ce qui se passe, jusqu'à l'ouverture du studio.

## 0.3.48 · 29/11/2026
- Blender : Forge vérifie la place libre sur le disque avant de l’installer et dit combien il en faut ; un échec ne laisse plus de fichiers à moitié installés.

## 0.3.47 · 29/11/2026
- Photos de l’île pour la miniature : elles marchent même si la vue 3D d’UEFN n’est pas active (photo de secours), sinon Forge dit quoi faire.

## 0.3.46 · 29/11/2026
- Dictée vocale : elle écrit ce que vous dites, au lieu de phrases inventées comme « Merci. » sur un mot court ; son du micro mieux préparé pour la transcription.

## 0.3.45 · 29/11/2026
- Blockouts et dispersions bien plus rapides : tous les éléments sont posés en une seule fois dans UEFN, et POP ne relit plus tout le niveau après chaque action.

## 0.3.44 · 29/11/2026
- Dictée vocale bien plus rapide : la transcription utilise la carte graphique (NVIDIA, AMD ou Intel) et ne refait plus les phrases déjà transcrites. Toujours sur votre PC : aucun son ne part sur Internet.

## 0.3.43 · 28/11/2026
- Terminal Claude : « Mode auto », au choix dans « + Terminal » ou dans l'en-tête du terminal. Claude modifie les fichiers et lance les commandes sans vous demander à chaque fois ; il ne demande que ce qui lui paraît risqué, et les suppressions dans UEFN attendent toujours votre validation.

## 0.3.42 · 28/11/2026
- Agents : « + Terminal » → Gemini crée un agent Gemini (Antigravity CLI) à qui vous parlez tout de suite, avec votre compte Google ; si l'outil manque, Forge l'installe (installateur officiel) et ouvre la connexion.

## 0.3.41 · 28/11/2026
- Agents : « + Terminal » → Cursor crée un agent Cursor à qui vous parlez tout de suite, avec votre compte Cursor ; si Cursor Agent manque, Forge l'installe (installateur officiel) et ouvre la connexion.

## 0.3.40 · 28/11/2026
- Journal de Forge : les échecs du relais (liaison refusée, connexion perdue, commande UEFN en erreur) sont notés ERREUR.

## 0.3.39 · 28/11/2026
- Terminal Claude : quand Claude veut modifier un fichier ou lancer une commande, il vous le demande ; « Autoriser », « Toujours » (pour cette session) ou « Refuser », d'un clic. Avant, c'était refusé sans rien dire.
- Collez (Ctrl+V) ou glissez une capture d'écran dans le terminal : Claude la voit.

## 0.3.38 · 28/11/2026
- Si Codex n'est pas encore sur votre PC, Forge l'installe (installateur officiel d'OpenAI) et ouvre la connexion à votre compte ChatGPT ; « Connecter Codex (ChatGPT) » quand aucune IA n'est connectée.

## 0.3.37 · 28/11/2026
- Relais sur une ancienne adresse de POP : Forge le dit et le corrige en un clic (« Utiliser … »), sans perdre vos projets reliés.
- Relais hors ligne : Forge dit pourquoi (ancienne adresse, liaison refusée, réseau) au lieu de « POP injoignable ».

## 0.3.36 · 28/11/2026
- Agents : « + Terminal » → Codex crée un agent Codex à qui vous parlez tout de suite, avec votre compte ChatGPT (Codex installé et connecté sur ce PC).

## 0.3.35 · 28/11/2026
- Réglages → Diagnostic : « Copier les dernières lignes » et « Ouvrir le dossier des journaux » fonctionnent (ils étaient refusés).

## 0.3.34 · 28/11/2026
- Agents : « + Terminal » → Claude crée un agent à qui vous parlez tout de suite ; plusieurs agents Claude possibles.
- Si Claude n'est pas encore sur votre PC, Forge l'installe (installateur officiel d'Anthropic) et ouvre la connexion à votre compte Claude.

## 0.3.33 · 28/11/2026
- Aucune nouveauté visible : remise en forme du code du journal (0.3.32).

## 0.3.32 · 28/11/2026
- Forge garde un journal sur votre PC (relais, erreurs, plantages), qui survit à une fermeture ; aucun jeton ni code n'y est écrit.
- Réglages → Diagnostic : « Ouvrir le dossier des journaux » et « Copier les dernières lignes » pour une demande d'aide.

## 0.3.31 · 28/11/2026
- Léo, l'assistant, arrive dans Forge : bouton en bas à droite, récap du jour, tâches, pages et écrans de Forge (« ouvre les agents »), toujours avec votre accord avant d'agir.

## 0.3.30 · 28/11/2026
- Barre du haut plus compacte, comme sur le site.
- Lien vers le Discord de POP en bas de la barre latérale (il s'ouvre dans votre navigateur).
- Didacticiels : une fenêtre « Bienvenue dans … » avant la visite, et une visite qui présente toutes les parties de chaque écran.

## 0.3.29 · 28/11/2026
- Import GLB/glTF préparé (désactivé tant qu'il n'est pas vérifié dans UEFN) ; en attendant, un message clair conseille le FBX.

## 0.3.28 · 28/11/2026
- Pendant qu'un script Blender tourne, Forge continue de piloter UEFN (les autres commandes ne l'attendent plus).

## 0.3.27 · 28/11/2026
- Texte 2D sans Blender : l'image est dessinée dans Forge, avec un aperçu en direct (police, couleur, contour, taille), puis importée dans UEFN.

## 0.3.26 · 28/11/2026
- Rester connecté : Forge rouvre votre session au lancement, même après une fermeture ou une mise à jour, sans redemander vos identifiants (jeton chiffré pour votre compte Windows).

## 0.3.25 · 28/11/2026
- Le sélecteur de map et le menu du compte s'ouvrent à droite de la barre latérale, comme sur le site ; glissez une map vers un autre groupe pour la déplacer.

## 0.3.24 · 28/11/2026
- « Ouvrir UEFN » présélectionne toujours le bon projet, même juste après en avoir ouvert un autre.
- Quand UEFN est ouvert sur une autre map, Forge le dit (« UEFN est ouvert sur TestPopHub, pas sur GrassCutter ») et propose d'y passer.

## 0.3.23 · 28/11/2026
- Didacticiel comme sur le site : zone entourée à 8 px, reste flouté, défilement automatique ; ← → et Échap marchent toujours.
- Réglages : « Revoir les didacticiels » relance les bulles des écrans de Forge.

## 0.3.22 · 28/11/2026
- Assistant de liaison : le démarrage automatique du serveur MCP d'UEFN, actif par défaut, n'est plus signalé comme manquant.

## 0.3.21 · 28/11/2026
- Même thème que le site : barre latérale avec catégories repliables, onglets à réordonner en tenant ⋮⋮.
- Didacticiel à la première visite de chaque écran de Forge (Accueil, Agents, Terminal, Outils, Vérifications, Plan 2D, Bibliothèque).
- Offre Pro présentée comme sur le site : prix par jour, choix annuel, réassurance.

## 0.3.20 · 28/11/2026
- Outils → Texte 3D : une vraie 3D qu'on tourne à la souris ; épaisseur, biseau, hauteur, couleur et police changent en direct, puis import dans UEFN aux mêmes réglages.
- Outils → Texte 2D : à part, en image transparente. Nouvelle police libre : Anton.
- 3D Studio retiré des Outils : demandez un modèle 3D directement aux agents du projet.

## 0.3.19 · 28/11/2026
- Sécurité : la décompression de Blender utilise une version corrigée de la bibliothèque zip.

## 0.3.18 · 28/11/2026
- Outils → 3D Studio : décrivez un objet à votre IA ; elle le construit avec Blender sur votre PC, vous voyez l'aperçu et vous l'acceptez avant tout import dans UEFN.

## 0.3.17 · 28/11/2026
- Outils → Low Mesh : allégez un modèle 3D (FBX, OBJ, GLB) avant import, avec aperçu et nombre de triangles avant et après ; Forge prévient au-delà de 30 000 sommets.

## 0.3.16 · 28/11/2026
- Outils → Texte 3D et 2D : un titre, un panneau ou un logo en mesh 3D (FBX) ou en image transparente (PNG), fait par Blender sur votre PC, avec aperçu, puis importé dans UEFN en un clic.

## 0.3.15 · 28/11/2026
- Outils → Blender : installez Blender (logiciel libre) une seule fois, si vous le voulez ; il servira aux outils 3D. Ses scripts tournent isolés : sans Internet, sans accès à vos fichiers, 2 minutes au plus.

## 0.3.14 · 28/11/2026
- Dictée : le texte n'est plus perdu (la transcription rendait souvent un texte vide) ; le texte provisoire est gardé.
- Dictée : niveau et nom du micro affichés pendant qu'on parle ; si le micro ne capte rien, Forge dit quoi régler dans Windows.

## 0.3.13 · 28/11/2026
- Terminal en direct : si Claude Code n'est pas connecté à votre compte, Forge le dit et vous aide à le connecter, puis à le relancer.

## 0.3.12 · 28/11/2026
- Dictée bien plus rapide : le texte suit la voix et le texte final arrive dès le relâchement.

## 0.3.11 · 27/11/2026
- La dictée vocale ne ferme plus Forge : reconnaissance vocale compilée pour tous les PC récents.

## 0.3.10 · 27/11/2026
- Dictée en temps réel : le texte s'écrit pendant que vous parlez ; au relâchement de Ctrl+Espace, le texte final reste.

## 0.3.9 · 27/11/2026
- Terminal en direct : « + Terminal » → Claude Code tourne dans Forge ; votre message lui arrive tout de suite et sa réponse s'écrit en direct.

## 0.3.8 · 27/11/2026
- Installateur et désinstalleur aux couleurs de POP (logo, images, en français).
- L'outil Miniature et le terminal de l'agent ont chacun leur discussion.

## 0.3.7 · 27/11/2026
- « Fenêtre à part » d'un terminal ne bloque plus Forge.
- « + Terminal » propose seulement les IA connectées à la map.

## 0.3.6 · 27/11/2026
- « + Terminal » ouvre une IA sans choisir de tâche : donnez-lui vos instructions dans son terminal.

## 0.3.5 · 27/11/2026
- Agents : les terminaux ouverts remplissent la page (plein écran, moitiés, quarts) ; × en ferme un.
- Chaque terminal peut s'ouvrir dans une fenêtre à part.
- « + Terminal » en haut à gauche ouvre une IA connectée ou en lance une sur votre PC.

## 0.3.4 · 27/11/2026
- Dictée vocale : gardez Ctrl+Espace appuyé dans un champ pour dicter, transcrit sur votre PC (aucun son ne quitte l'ordinateur).
- Le modèle de reconnaissance (547 Mio) se télécharge au premier usage, après votre accord ; raccourci modifiable dans Réglages.

## 0.3.3 · 27/11/2026
- La version de Forge est visible dans le menu du profil et dans Réglages.
- Réglages → « Vérifier les mises à jour » et liste des nouveautés de chaque version.
- Le diagnostic à copier contient la version de Forge.

## 0.3.2 · 27/11/2026
- Un nouveau projet UEFN est détecté et relié tout seul, sans toucher aux autres liens.

## 0.3.1 · 26/11/2026
- En reliant UEFN, chaque projet va dans son espace : en solo, ou dans le studio de son équipe Creator.

## 0.3.0 · 26/11/2026
- Mises à jour de Forge proposées dans Forge et installées en un clic.
- Plan 2D et agents en mini-terminaux dans Forge.
