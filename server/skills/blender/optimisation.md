# Optimiser pour Roblox : triangles, matériaux, nettoyage

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-game-optimization` ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemple vérifié : `blender:amas_rochers` (fonctions `pop_nettoyer`,
> `pop_alleger`). Budgets : compétence `blender` §3 (Roblox : 20 000 triangles au plus par maillage).

## Méthode

1. **Mesurer** : `blender_build` rend `triangles`, `too_heavy`, `materiaux` et le détail par objet. Comparez au budget
   de la compétence `blender` (§3 : de 400 triangles pour un petit objet simple à 9 000 pour un grand objet
   complexe ; au plus 1 000 / 3 000 / 5 000 sommets selon la taille).
2. **Nettoyer** : fusion des sommets à moins de 0,1 mm, faces dégénérées, sommets isolés (`pop_nettoyer`) ; faces
   cachées (dos à dos, sous une autre pièce : `pop_controle` les signale comme faces superposées ou dos à dos).
3. **Réduire, du moins visible au plus visible** : géométrie cachée ou intérieure → boucles inutiles sur les faces
   plates (Decimate `DISSOLVE`, 1 à 5°) → cylindres trop découpés → Decimate `COLLAPSE` (`pop_alleger`) → détails
   en couleur plutôt qu'en géométrie.
4. **Matériaux** : 1 ou 2 par asset (chaque emplacement de matériau ≈ un appel de rendu ; Roblox : un par MeshPart
   idéalement, surtout pour Switch et mobile).
5. **Remesurer**, contrôle qualité (`blender:controle`), puis seulement proposer l'import.

## Modes de Decimate

| Mode | Pour | Notes |
|---|---|---|
| `COLLAPSE` (ratio) | organique, rochers, scans | triangule ; `use_symmetry` pour un objet symétrique |
| `UNSUBDIV` (itérations) | meshes faits en subdivisant | retrouve la grille de quads |
| `DISSOLVE` (planaire, angle) | hard-surface | délimiter `{"SEAM", "SHARP", "MATERIAL", "UV"}` ; laisse des n-gones → Triangulate |

Décimez une copie et comparez la planche : si la silhouette ou les UV se déchirent, le ratio est trop fort.

## Le coût caché : les sommets dédoublés

Le GPU compte un sommet par combinaison unique (position, normale, UV, couleur) : **chaque couture UV et chaque
arête dure dédouble des sommets**, et le compte dans le moteur dépasse souvent 1,5 à 3 fois celui de Blender. Pas de
couture ni d'arête dure inutile ; faites coïncider arêtes dures et coutures (le dédoublement n'a lieu qu'une fois) ;
pas de couleurs par sommet ni de second jeu d'UV inutiles.

## LOD

Le FBX de POP ne contient qu'un **LOD0** (`pop_finaliser` joint tous les meshes, des `_LOD1` seraient fusionnés au
modèle). Restez dans le budget : Roblox règle lui-même le détail affiché selon la distance (`RenderFidelity` de la
MeshPart). Non vérifié par POP.

## Appels de rendu et regroupement

- **Joindre** ce qui partage un matériau et se voit toujours ensemble (un amas de rochers, une pile de caisses).
- **Ne pas joindre** à travers une grande zone : on perd l'élimination de ce qui est hors champ ; placez plutôt
  plusieurs fois le même asset dans Studio.
- Un objet répété (planche, boulon) : un seul asset placé plusieurs fois dans Studio vaut mieux qu'un gros mesh.

## Collision

Dans Roblox, la collision se règle sur la MeshPart dans Studio (`CollisionFidelity` : Box, Hull, Default, PreciseConvexDecomposition) : Box ou Hull pour un objet simple, jamais Precise sans raison.
Bloquez seulement ce qui doit bloquer (le tronc d'un arbre, pas ses feuilles).

## Pièges

- Joindre (`pop_finaliser`) fusionne matériaux et cartes UV **par nom** : donnez le même nom aux cartes UV, sinon
  des UV se perdent.
- Decimate sur un mesh qui a encore des modificateurs : appliquez-les d'abord (ou décimez après `pop_finaliser`).
- Le compte de triangles de POP compte déjà un quad pour 2 triangles.
