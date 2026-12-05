# Modélisation hard-surface (objets durs : caisses, armes, machines, mobilier)

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-hardsurface-modeling` ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemple vérifié : `blender:caisse_munitions` (fonction
> `pile_midpoly`).

## Choisir la méthode

| Méthode | Quand | Dans POP |
|---|---|---|
| **Mid-poly** (biseaux + normales pondérées, sans cuisson) | props vus de près, itération rapide | **la méthode par défaut** : elle sort directement un mesh de jeu |
| Low poly à faces plates | style Roblox simple, décor lointain | `pop_finaliser(..., lissage=None)`, voir `blender:caisse` |
| High → low avec cuisson de normales | asset « héros » à texture unique | possible, cuisson courte (120 s) : les textures partent avec le FBX (`blender:cuisson`) |
| Subdivision (boucles de soutien) | rendu film | inutile pour Roblox (trop de triangles) |

## Méthode

1. **Blockout** à la vraie taille avec des primitives ; silhouette et proportions d'abord (planche de 4 vues avec
   le l'avatar de 154 cm (environ 5,5 studs)).
2. **Appliquez l'échelle** avant biseaux, booléens et Solidify : leurs distances sont dans l'espace de l'objet.
3. Formes primaires → secondaires → tertiaires. Booléens pour les découpes, puis biseaux. Les tout petits détails
   ne se modélisent pas pour Roblox : ils coûtent des triangles pour rien.
4. Pile de modificateurs dans cet ordre : Mirror → Booleans → Bevel → Weighted Normal → Triangulate (n-gones
   seulement). `pile_midpoly` de `blender:caisse_munitions` la construit.
5. **Ombrage** : lissage + Weighted Normal, finalisé avec `pop_finaliser(nom, lissage=180)` pour garder les normales
   pondérées (avec `lissage=None` tout redevient plat). Aucun dégradé sur une face plane dans la planche.
6. Contrôle qualité (`blender:controle`), puis budget de triangles (`blender` §3).

## Règles de la pile

- **Booléens** : coupeurs fermés, qui **dépassent nettement** de la surface (pas de face coplanaire : sinon trous
  ou faces superposées) ; solveur `EXACT` (sûr), `MANIFOLD` (rapide, entrées fermées seulement), `FLOAT` (fragile).
  Masquez puis **supprimez les coupeurs** après la finition (un objet caché est exporté quand même).
- **Bevel** : `limit_method="ANGLE"` (30°), `use_clamp_overlap=True`, `harden_normals=True`. Largeur 0,5 à 2 % de la
  pièce, la même sur tout l'asset. 1 segment pour un style simple, 2 ou 3 pour un mid-poly.
- **Weighted Normal** après le Bevel : `mode="FACE_AREA"`, `keep_sharp=True`, poids 50 ; il faut des faces lissées.
- **N-gones** : un booléen en laisse ; POP les signale. Ajoutez un Triangulate limité aux n-gones
  (`min_vertices=5`, `keep_custom_normals=True`).
- **Mirror** : `use_clip=True`, `use_mirror_merge=True`, ne modélisez que la moitié x ≥ 0.
- Pas de *crease* ni de subdivision pour un asset de jeu.

## Topologie

- Pôles (sommets à 5 arêtes et plus) sur les zones plates, jamais sur un biseau.
- **Segments d'un cylindre selon sa taille à l'écran** : boulon 6 à 8, poignée 12 à 16, tonneau 24 à 32 ; des
  multiples de 4 ou 8 pour que miroirs et booléens tombent sur des boucles existantes. Pour Roblox, restez bas.
- Pas de longs triangles fins sur une surface courbe visible (artefacts d'ombrage et de LOD).
- Densité là où la silhouette en a besoin, pas sur les faces plates.

## Attributs d'arêtes depuis Python (noms 4.0+)

```python
me = o.data
bw = me.attributes.get("bevel_weight_edge") or me.attributes.new("bevel_weight_edge", "FLOAT", "EDGE")
sh = me.attributes.get("sharp_edge") or me.attributes.new("sharp_edge", "BOOLEAN", "EDGE")
bw.data[i].value = 1.0; sh.data[i].value = True   # biseau à la main : Bevel avec limit_method="WEIGHT"
me.edges[i].use_seam = True                         # les coutures UV restent une propriété d'arête
```

## Pièges

- Biseau gonflé ou retourné : échelle non appliquée ou non uniforme, ou géométrie qui se chevauche (activez clamp).
- Booléen vide ou abîmé : coupeur pas fermé, ou normales retournées.
- Weighted Normal sans effet : faces plates, ou `pop_finaliser` appelé avec `lissage=None`.
