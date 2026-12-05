# Modéliser avec Blender pour Roblox

L'humain vous demande un objet 3D. Vous écrivez un **script Python pour Blender 5.2 LTS** (bpy) et l'envoyez avec
`blender_build` (name : nom court, script : le code). POP Roblox l'exécute sur le PC de l'humain (Blender installé
par Outils → Blender), garde le modèle dans la galerie (`gallery_id`) et vous rend de quoi vérifier : dimensions,
triangles, matériaux, avertissements et une **planche de 4 vues**. Ensuite, si l'humain le veut :
`blender_vers_roblox` (`gallery_id`) l'envoie sur Roblox et rend `asset_id`, puis `inserer_asset` (`asset_id`) le met
dans la place ouverte dans Studio (journalisé, annulable).

Selon la demande, lisez aussi la **compétence détaillée** qui y correspond (`blender:hardsurface`,
`blender:decor`, `blender:stylise`… : tableau du §8).

## 0. Ce qui existe déjà

Avant de modéliser, regardez si la place a déjà l'objet (`list_instances`) : une copie (`duplicate_instances`) vaut
mieux qu'un nouveau modèle. Puis partez d'un **exemple vérifié** (§6) plutôt que d'une page blanche.

## 1. Échelle Roblox (doc de Roblox, « Roblox units »)

- Roblox compte en **studs** : **1 stud = 28 cm**, axe vertical Y. Dans votre script, **1 unité Blender = 1 m**
  (taille réelle) ; `blender_build` rend `dimensions_cm` et `dimensions_studs` [X, Y (haut), Z].
- À l'insertion, POP mesure le modèle dans Studio et le **remet à la taille attendue en studs** si Roblox l'a importé
  à une autre échelle (`echelle` dans la réponse de `inserer_asset`).
- Avatar : environ **5,5 studs** de haut (ordre de grandeur) ; la vue de face de la planche montre un cylindre gris de
  154 cm à côté de l'objet.
- Repères (ordres de grandeur, pas des règles de Roblox) : grille de Studio de 1 ou 4 studs ; porte de 4 × 8 studs
  (112 × 224 cm) ; marche de 1 stud ; table à 3 studs ; caisse de 4 studs ; arbre de 15 à 35 studs.

## 2. Méthode, dans l'ordre

1. **Référence** : dimensions en studs (et en m) de l'objet et de ses parties, couleurs (3 au plus), niveau de
   détail (§3).
2. **Blockout** : des boîtes et cylindres aux bonnes dimensions ; envoyez-le une première fois et regardez la planche.
3. **Détail** : biseaux légers (Bevel 1 segment), Array, Mirror, Solidify ; **pas de booléen** si des boîtes juxtaposées
   suffisent (un booléen laisse des n-gones et des faces abîmées).
4. **UV** : `pop_finaliser` déplie (Smart UV Project, îlots espacés). Sans UV, une texture ne peut pas s'appliquer.
5. **Matériaux** : `pop_materiau(nom, "#RRGGBB", rugosite, metal)` ; une MeshPart Roblox n'a **qu'une texture de
   couleur** : un seul matériau par objet de préférence. Une texture image (cuite) part en `T_*.png`, envoyée en asset
   Image et posée en `TextureID` à l'insertion (`blender:cuisson`).
6. **Finition** : `pop_finaliser(nom)` ; POP exporte le FBX lui-même. Pas de collision dans le fichier : Roblox la
   calcule (`CollisionFidelity` de la MeshPart, réglable avec `update_instances`).

## 3. Budget de triangles

Limite de Roblox : **20 000 triangles au plus par maillage** (chaque objet du FBX devient une MeshPart) ; au-delà,
`blender_vers_roblox` refuse le modèle. Budgets conseillés pour garder la place fluide (ordres de grandeur) :

| Complexité | Petit (≤ demi-avatar) | Moyen (≤ avatar) | Grand (> avatar) |
|---|---|---|---|
| Simple | 400 | 900 | 2 500 |
| Moyen | 700 | 2 000 | 6 000 |
| Complexe | 1 200 | 4 000 | 9 000 |

`blender_build` rend `triangles` et `too_heavy` (au-delà de 20 000).

## 4. Règles d'un bon asset pour Roblox

- **Un objet = une MeshPart** dans un Model. `pop_finaliser` joint tout en un objet, applique modificateurs, rotation et
  échelle, et met le **pivot au centre de la base, au sol** (z min = 0, centré en X et Y), objet à l'origine. Gardez
  des objets séparés seulement si une partie doit bouger à part ou dépasse 20 000 triangles.
- **Normales** : faces plates (`lissage=None`) pour un style low poly ; `lissage=30` pour des formes rondes.
- **Pas de faces superposées** (elles scintillent et sortent noires sur la planche), pas de n-gone (remplissez les
  fonds de cylindre et de cône en `TRIFAN`), pas d'objet caché ni d'objet inutile (POP n'exporte que les meshes).
- **Textures** : 4096 px au plus (1024 suffit le plus souvent), puissance de deux, normales en **OpenGL** (seul format
  lu par Roblox).
- **Nommage** : nom de l'objet en ASCII, sans espace (`Caisse_bois`, `Mur_porte`) : c'est le nom de la MeshPart.
- **Isolation** : ni Internet ni fichiers de l'humain ; seulement le dossier `TRAVAIL`. Arrêt après **120 s**.
- **API de Blender 5** : matériaux et mondes ont toujours leurs nœuds (`use_nodes` est déprécié, retiré en 6.0 :
  ne le posez pas, `pop_materiau` s'en charge) ; `mesh.use_auto_smooth` n'existe plus (`lissage` de `pop_finaliser`) ;
  le moteur temps réel s'appelle `BLENDER_EEVEE` (l'aperçu de POP rend en Cycles).

## 5. Les outils de POP dans le script (déjà définis, sans import)

- `pop_materiau(nom, couleur, rugosite=0.6, metal=0.0)` : matériau PBR ; couleur `"#RRGGBB"` ou `(r, g, b)` de 0 à 1.
- `pop_finaliser(nom, objets=None, lissage=None, uv=True)` : joint (tous les meshes par défaut), applique tout, pivot
  au sol, normales, UV ; rend l'objet final.

## 6. Exemples vérifiés à adapter

Lisez-les avec `get_skill` et le nom `blender:<exemple>`. Chacun a tourné dans Blender 5.2 avec l'enveloppe de
POP (dimensions, triangles, glTF relu : `tools/blender_exemples.py`), avant leur passage à Roblox : dimensions en cm,
à convertir en studs (÷ 28).

- `blender:caisse` : caisse de 100 cm, cadre de poutres biseautées, 2 matériaux.
- `blender:barriere` : barrière de 200 × 100 cm, poteaux et lisses.
- `blender:rocher` : rocher low poly de 120 × 100 × 80 cm, forme aléatoire reproductible, mise à la taille exacte.
- `blender:arbre` : sapin stylisé de 450 cm.
- `blender:mur_modulaire` : mur de 512 × 24 × 384 cm avec porte.
- `blender:caisse_munitions` : caisse en métal de 80 cm en mid-poly (biseaux, normales pondérées, poignées par
  booléen), fonction `pile_midpoly`.
- `blender:table_controlee` : table de 160 cm, UV à la main et contrôle qualité qui arrête le script sur un défaut,
  fonctions `pop_uv_coutures`, `pop_densite_texels`, `pop_controle`.
- `blender:amas_rochers` : amas de rochers de 300 cm (tirage de Poisson, nettoyage, allègement au budget),
  fonctions `pop_poisson`, `pop_nettoyer`, `pop_alleger`.
- `blender:sol_modulaire` : dalle de sol de 512 × 512 × 24 cm et vérification d'une pièce de kit, fonction
  `pop_verifier_kit`.
- `blender:champignon_toon` : champignon cartoon avec contour en coque inversée, fonction `pop_contour`.

## 7. Vérifier avant de proposer

`blender_build` rend `dimensions_cm` [X, Y, Z], `min_cm`, `triangles`, `objets`, `materiaux`,
`dimensions_studs`, `avertissements` et l'image : **3/4 en haut à gauche, face (depuis -Y) en haut à droite, côté (depuis +X) en bas à
gauche, dessus en bas à droite** ; face, côté et dessus sont orthographiques (proportions exactes).

1. **Regardez la planche** : silhouette, proportions face à l'avatar de 154 cm, pièces qui flottent ou se traversent,
   faces noires (faces superposées ou retournées), couleurs.
2. Comparez `dimensions_cm` à votre référence (à 1 cm près), `triangles` au budget, et corrigez chaque avertissement.
3. Erreur Python : le message commence par `script.py, ligne N : <code>` puis l'erreur ; corrigez et renvoyez.
4. Recommencez jusqu'à une planche propre et zéro avertissement, **puis seulement** décrivez le modèle à l'humain
   (taille en studs, triangles, matériaux) et demandez-lui s'il veut l'envoyer sur Roblox
   (`blender_vers_roblox` puis `inserer_asset`).

## 8. Compétences détaillées : laquelle lire

Lisez **en plus** de celle-ci la compétence qui correspond à la demande (`get_skill` avec son nom). Elles sont
adaptées de EL4CTEO/blender-skills (MIT, © 2026 EL4CTEO ; licence : `server/skills/blender/LICENSE-blender-skills.md`)
pour POP Roblox.

| La demande parle de… | Lisez |
|---|---|
| code bpy qui échoue, API de Blender 5.x, opérateurs sans fenêtre, signaler une erreur | `blender:bases` |
| unités, tailles réelles, noms, pivot, objets en trop | `blender:scene` |
| objet dur : caisse, arme, machine, meuble, véhicule ; biseaux, booléens, normales | `blender:hardsurface` |
| mesh trop dense, Decimate, UV, coutures, densité de texels | `blender:retopo-uv` |
| couleurs justes, métal, bois, béton, valeurs PBR | `blender:materiaux` |
| usure, saleté, rouille, décalques, trim sheet | `blender:texturage` |
| cuisson, carte de normales, high poly → low poly | `blender:cuisson` |
| trop de triangles, `too_heavy`, matériaux en trop, collisions | `blender:optimisation` |
| vérifier un modèle, faces noires, pièces qui flottent, normales retournées | `blender:controle` |
| FBX, envoi sur Roblox, limites, insertion dans Studio | `blender:export` |
| mur, sol, kit modulaire, grille, rochers, buissons, décor | `blender:decor` |
| cartoon, toon, contour noir, couleurs plates | `blender:stylise` |
| un asset de A à Z (prop, nettoyage, kit, amas) | `blender:recettes` |

Hors périmètre de POP : animation, squelette, cheveux, vêtements, vidéo, météo (assets statiques seulement).
