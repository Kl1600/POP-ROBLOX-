# Recettes de bout en bout pour Roblox

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-workflow-recipes` ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Recettes gardées : prop de jeu, nettoyage, décor. Retirées : cuisson
> high → low (voir `blender:cuisson`), personnage, Roblox, web, rendu produit, météo.

Chaque recette se fait en plusieurs `blender_build` : à chaque **étape de contrôle**, arrêtez-vous et corrigez avant
de continuer. Partez toujours de `search_library` puis d'un exemple vérifié (compétence `blender` §0 et §6).

## 1. Prop de jeu mid-poly (rapide, sans cuisson)

1. Référence : dimensions en cm, couleurs, budget (compétence `blender` §1 et §3).
2. Blockout à la vraie taille (`blender:hardsurface`). Contrôle : `dimensions_cm` à 1 cm près, planche.
3. Pile mid-poly (`pile_midpoly` de `blender:caisse_munitions`) : booléens → biseau → normales pondérées → n-gones
   triangulés ; `pop_finaliser(nom, lissage=180)`.
4. Matériaux mesurés (`blender:materiaux`), 1 ou 2.
5. Contrôle : `pop_controle` (`blender:controle`) sans défaut, zéro avertissement, planche propre.
6. Budget (`blender:optimisation`) .
7. Décrire à l'humain (taille, triangles, matériaux) ; `blender_vers_roblox` puis `inserer_asset` seulement s'il le veut.

## 2. Prop low poly stylisé

1. Formes simples, couleurs plates (`blender:stylise`), `lissage=None` (facettes) ou `60` (formes rondes).
2. Contour en coque inversée si le style le demande (`pop_contour` de `blender:champignon_toon`) ; budget × 2.
3. Contrôle et proposition comme la recette 1 (étapes 5 à 7).

## 3. Nettoyer une forme générée ou trop dense

1. Mise à la taille réelle (boîte englobante ramenée aux cotes, comme `blender:rocher`), pivot au sol.
2. `pop_nettoyer` (sommets en double, faces dégénérées, sommets isolés), normales recalculées
   (`bmesh.ops.recalc_face_normals`), débris flottants supprimés.
3. `pop_alleger` jusqu'au budget (`blender:amas_rochers`, `blender:retopo-uv`).
4. UV refaites si elles sont en miettes (`pop_uv_coutures` de `blender:table_controlee`).
5. Contrôle : `pop_controle` et planche. Jamais d'asset généré livré sans être regardé.

## 4. Pièces d'un kit de décor modulaire

1. Cotes de la grille de 512 cm (`blender:decor`) ; une pièce par `blender_build`.
2. Chaque pièce : `pop_finaliser` puis `pop_verifier_kit` (`blender:sol_modulaire`) et `pop_controle`.
3. Collisions qui laissent passer (porte : 3 boîtes, `blender:mur_modulaire`).
4. Après `blender_vers_roblox` puis `inserer_asset`, assemblage dans Studio avec `duplicate_instances` et `update_instances` sur la grille.

## 5. Élément de décor dispersé (amas, buisson, ruine)

1. Tirage de Poisson avec une graine fixe, éléments posés (base enfoncée), variations de taille et de rotation
   (`blender:amas_rochers`, `blender:decor`).
2. Zones de matériau par pente (mousse vers le ciel).
3. Allègement au budget (20 000 triangles par maillage au plus).
4. Contrôle (éléments flottants), planche ; la dispersion à grande échelle se fait ensuite dans Studio
   (`scatter_props`, `dress_zone`).
