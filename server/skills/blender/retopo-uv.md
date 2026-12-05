# Retopologie et UV

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-retopology-uv` ; licence : `LICENSE-blender-skills.md`
> (© 2026 EL4CTEO). Exemple vérifié : `blender:table_controlee` (fonctions `pop_uv_coutures`, `pop_densite_texels`).

## Retopologie (réduire un mesh trop dense)

Dans POP, un mesh dense vient d'un modificateur (Subdivision, Remesh, sphère très découpée) ou d'une forme
générée. Réduisez-le **dans le script**, avant `pop_finaliser`, ou juste après :

| Méthode | Pour | Notes |
|---|---|---|
| `DECIMATE` `COLLAPSE` (ratio) | rochers, formes organiques, décor | garde UV et silhouette, donne des triangles ; `pop_alleger` de `blender:amas_rochers` vise un budget |
| `DECIMATE` `DISSOLVE` (planaire, angle 1 à 5°) | hard-surface, résultats de booléens | dissout les faces coplanaires ; délimiter `{"SEAM", "SHARP", "MATERIAL", "UV"}` ; laisse des n-gones → Triangulate |
| `DECIMATE` `UNSUBDIV` | mesh fait en subdivisant des quads | retrouve la grille de quads |
| `bpy.ops.object.quadriflow_remesh` | forme organique fermée | quads propres, UV perdues (redépliez) ; lent : gardez une cible basse |

Pas de retopologie à la main (pas d'interface) ; pas de squelette ni de déformation (hors périmètre).

## UV

`pop_finaliser` déplie par défaut (Smart UV Project, angle 66°, îlots espacés) : suffisant pour des couleurs unies.
Dépliez vous-même (`pop_finaliser(..., uv=False)` puis `pop_uv_coutures`) quand l'humain veut texturer l'asset dans
Roblox ou qu'il faut des îlots propres :

1. **Coutures** : sur chaque arête vive (> 60°) et chaque bord ouvert (règle des meshes de jeu : une arête dure est
   toujours une couture, sinon la carte de normales montre des défauts). Cachez-les (dessous, arrière, intérieur).
2. **Dépliage** : `bpy.ops.uv.unwrap(method="ANGLE_BASED")` avec les coutures ; `MINIMUM_STRETCH` (4.3+) pour les
   formes organiques ; `smart_project` pour un hard-surface sans coutures.
3. **Échelle des îlots égalisée** (`uv.average_islands_scale`) puis **rangement** (`uv.pack_islands`) avec une marge
   en pixels : 8 px en 1K, 16 px en 2K. `shape_method="AABB"` est immédiat ; `CONCAVE` est plus serré mais peut
   prendre 2 à 25 s sans fenêtre (limite de 120 s).
4. **Densité de texels** (`pop_densite_texels`) : la même sur tout l'asset, et sur tous les assets d'une map.

### Densité de texels visée (px/m, repères de studio, pas des lois)

| Contexte | px/m |
|---|---|
| Objet tenu en main, vue à la 1re personne | 1 024 à 2 048 |
| Décor en vue à la 3e personne (Roblox) | 512 (256 sur mobile) |
| Vue de dessus | 128 à 256 |

Roblox : textures en puissance de 2, **4096 px au plus** (doc de Roblox, « Texture specifications ») ; 1024 suffit le plus souvent. Un mur de 512 cm à 512 px/m
demande donc une texture qui se répète, ou un *trim sheet* (`blender:texturage`).

## Cas particuliers

- **UV miroir ou empilées** : économisent la place mais cassent une cuisson unique.
- **Second jeu d'UV (lightmap)** : Unreal sait le générer à l'import ; n'en faites un que si on vous le demande
  (`bpy.ops.uv.lightmap_pack`, sans chevauchement, tout dans 0–1). Gardez l'UV 0 active.
- Pas d'UDIM : les moteurs de jeu ne les gèrent pas.

## Pièges

- 5.0+ : la sélection UV est partagée entre cartes (`.uv_select_*`) ; l'ancien code `BMLoopUV.select` échoue.
- Les opérateurs `uv.*` agissent en mode Édition sur les faces sélectionnées : tout sélectionner avant.
- « Failed to solve island » : îlot fermé sans couture ; ajoutez des coutures.
- Appliquez l'échelle avant de mesurer la densité (les fonctions de POP mesurent dans l'espace du monde).
