# Texturage : usure, saleté, décalques, trim sheets

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-texturing` ; licence : `LICENSE-blender-skills.md`
> (© 2026 EL4CTEO). Valeurs de base : `blender:materiaux` ; cuisson : `blender:cuisson`.

## Ce qui est possible dans POP

Les nœuds procéduraux de Blender (bruit, courbure, masques) **ne s'exportent pas** : pour qu'ils arrivent dans Roblox,
il faut les **cuire** dans une image (`blender:cuisson`). Toute image branchée dans un matériau (nœud Image Texture)
part avec le modèle (#972) : `T_<nom>.png` à côté du FBX, importée dans le même dossier que le mesh. Le lien
texture de couleur est posée par `inserer_asset` sur les MeshPart (`TextureID`) ; les autres cartes (normales, rugosité) demandent une SurfaceAppearance réglée dans Studio.

Sans texture, « l'histoire de la surface » se raconte aussi **par la géométrie et les matériaux unis** (plus léger,
souvent suffisant pour Roblox) :

- **Zones de matériau** : un matériau par zone, choisi face par face (`polygon.material_index`). Exemple : la
  mousse sur les faces tournées vers le ciel dans `blender:amas_rochers` (`f.normal.z > 0.8`). Deux ou trois
  matériaux au plus par asset.
- **Usure des arêtes** : un biseau d'une autre couleur (le métal nu sous la peinture) en mid-poly
  (`blender:hardsurface`).
- **Décalques en géométrie** : un plan posé **2 à 5 mm au-dessus** de la surface (jamais à 0 : scintillement
  garanti), orienté selon la normale, avec son matériau. Chaque décalque coûte des triangles ; regroupez-les.
- **Couleurs par sommet** : possibles (`mesh.color_attributes`), mais leur lecture par Roblox n'est pas
  vérifiée ; cuisez-les dans une image si elles portent la couleur.

## Comment les pros empilent les couches (à garder en tête)

De l'intérieur vers l'extérieur : **base → usure des arêtes → rouille → saleté → poussière**, chaque couche ayant
une cause physique :

| Couche | Où (cause) | Aspect |
|---|---|---|
| Usure | arêtes saillantes (elles prennent les coups) + bruit | révèle le dessous : métal nu, apprêt, bois brut |
| Rouille | creux et arêtes usées + taches | brun orangé, métal 0, rugosité ~0,85 |
| Saleté | creux (là où on ne nettoie pas) | sombre, plus rugueux, non métallique |
| Poussière | faces tournées vers le haut (elle tombe) | claire, rugosité ~0,9 |

Moins, c'est mieux : une usure de 0,2 à 0,4 se lit « utilisé », au-delà de 0,7 « abandonné ». Une courbure pure
fait procédural et uniforme : il faut toujours un bruit qui la casse.

## Trim sheets (kits de décor, architecture)

- Une texture faite de **bandes horizontales** (moulures, panneaux, bords, tuyaux) qui se répètent en U : beaucoup
  de meshes partagent un seul matériau (peu d'appels de rendu, densité de texels élevée).
- Bandes de 32 à 512 px (puissances de 2), 4 à 8 px de marge entre elles ; les plus utilisées les plus hautes.
- Chaque face va dans une seule bande, U dans le sens de la longueur, la même densité de texels sur tout le kit
  (`blender:retopo-uv`) ; U peut dépasser 0–1 pour répéter.
- Placer un îlot dans une bande (`v0`, `v1` : bornes de la bande de 0 à 1 depuis le bas) :

```python
import numpy as np
uv = me.uv_layers.active.uv; a = np.empty(len(uv) * 2, np.float32); uv.foreach_get("vector", a)
a = a.reshape(-1, 2); sel = ...  # indices des boucles de l'îlot
a[sel, 1] = v0 + (a[sel, 1] - a[sel, 1].min()) / np.ptp(a[sel, 1]) * (v1 - v0)
uv.foreach_set("vector", a.ravel())
```

Un kit dont les UV suivent un trim sheet partage une seule texture `T_*.png` (branchée dans le matériau commun).

## Peinture de texture

Demande l'interface de Blender (pinceaux, vue 3D) : **impossible dans POP**. Pour une image calculée (masque, ID),
écrivez les pixels avec numpy (`img.pixels.foreach_set(...)`) et branchez l'image dans le matériau : POP l'emporte
en `T_<nom>.png` avec le modèle.
