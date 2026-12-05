# Décor : kits modulaires, amas et éléments de décor

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-environment-kits` (kit_check.py, scatter.py) ;
> licence : `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemples vérifiés : `blender:sol_modulaire` (fonction
> `pop_verifier_kit`), `blender:mur_modulaire`, `blender:amas_rochers` (fonction `pop_poisson`).

## Ce qui se fait dans Blender, ce qui se fait dans Roblox Studio

- **Dans Blender (`blender_build`)** : les **pièces** du décor, une par asset : mur, sol, escalier, rambarde, amas de
  rochers, buisson, ruine.
- **Dans Roblox Studio** : le terrain (Terrain de Roblox : l'humain le crée dans Studio, et
  `paint_terrain`), la disposition des pièces (`build_modular`, `place_mesh`) et la dispersion à grande échelle
  (copies avec `duplicate_instances`, `place_instance`). Ne faites pas un terrain ni une forêt entière en un seul mesh : trop lourd (20 000 triangles par maillage), et Roblox
  ne pourrait plus éliminer ce qui est hors champ.

## Kits modulaires

- **Les cotes d'abord**, et partout les mêmes : grille de **4 studs** (112 cm) ou un multiple, comme les pièces de Studio. Exemple
  de kit : mur de 16 × 1 × 12 studs (448 × 28 × 336 cm), sol de 16 × 16 × 1 studs, porte de 4 × 8 studs (112 × 224 cm).
- **Pivot** : centre de la base au sol (`pop_finaliser`), pour toutes les pièces du kit. L'emprise X et Y est un
  multiple de la grille ; une dimension plus fine qu'un pas (épaisseur d'un mur, moulure) peut être hors grille.
- **Bords ouverts** seulement sur les faces extérieures de la pièce (raccords) ; un trou à l'intérieur est une
  erreur. Les sommets des raccords tombent sur un pas régulier (16 cm dans l'exemple) pour que les voisines se
  raccordent visuellement.
- **Densité de texels** égale sur tout le kit (à 25 % près, `blender:retopo-uv`).
- `pop_verifier_kit(objet, grille=5.12)` de `blender:sol_modulaire` vérifie emprise, pivot, trous et raccords, et
  arrête le script s'il trouve un défaut. Pour un demi-mur : `grille=2.56`.
- Casser la répétition : variantes (porte, fenêtre, abîmé), moulures et décalques en géométrie posés sur les
  joints (`blender:texturage`), pièces tournées. Un miroir retourne les normales : contrôle qualité après.

## Amas et éléments dispersés (dans un seul asset)

- Répartition par **tirage de Poisson** (distance minimale entre éléments) : `pop_poisson(n, rayon, distance_min)`
  de `blender:amas_rochers`, avec une graine fixe (`random.seed`) pour retrouver le même résultat à chaque essai.
- Densités de repère : arbres 0,01 à 0,05 par m² (4 à 8 m entre eux), buissons 0,05 à 0,2, rochers 0,01 à 0,1.
  Du plus grand au plus petit : arbres, puis buissons loin des troncs, puis détails.
- Chaque élément **posé** : base enfoncée de quelques cm dans le sol, sinon il flotte (le contrôle qualité le voit).
- Variation : taille (0,8 à 1,2), rotation autour de Z, une ou deux formes de base.
- Zones de matériau selon la pente : mousse ou neige sur les faces tournées vers le ciel (`normal.z > 0,8`), roche
  sur les pentes ; c'est la version « matériaux unis » des masques de pente du terrain.
- Collision : réglée dans Studio sur la MeshPart (`CollisionFidelity` : Box pour un petit détail, Hull ou Default pour un gros élément) ; `CanCollide` désactivé sur les détails décoratifs.
- Geometry Nodes marche sans fenêtre, mais ses instances doivent être **réalisées** avant l'export FBX ; une boucle
  Python comme `pop_poisson` est plus simple et plus sûre.

## Pièges

- Appliquez l'échelle avant de disperser : densités et distances sont en mètres du monde.
- Trop d'éléments : le budget de triangles explose ; allégez chaque élément (`blender:optimisation`) ou faites
  plusieurs assets plus petits.
- Contrôlez amas et kits avec `blender:controle` (éléments flottants, faces superposées des joints).
