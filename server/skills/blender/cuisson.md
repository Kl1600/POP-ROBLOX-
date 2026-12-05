# Cuisson de textures (baking)

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-texture-baking` ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO).

## Dans POP : les textures partent avec le modèle (#972)

Toute image d'un nœud **Image Texture** d'un matériau du modèle est gardée par POP : à l'export, elle est
enregistrée en `T_<nom de l'image>.png` à côté du FBX (le FBX la cite, le glTF l'embarque), la création de la
galerie la garde, et `blender_vers_roblox` l'envoie sur Roblox en asset Image avec le modèle.
`blender_build` rend `textures` (fichier, taille, matériau) et avertit si une image n'est pas une puissance de deux
ou dépasse 4096 px (réduite d'office). Dans Roblox, POP envoie chaque `T_*.png` en asset Image et pose la texture de couleur en `TextureID` des MeshPart (à tester sur le vrai Roblox) : l'insertion
ne pose que la texture de couleur ; les autres cartes se règlent dans Studio (SurfaceAppearance).

Règles :
- Cuisez sur le processeur, en peu d'échantillons (Cycles, `samples` 16 à 64) et en 512 ou 1024 px : la limite est
  de 120 s pour tout le script. Une carte de normales ou d'AO de 2048 px dépasse souvent ce temps.
- Nommez l'image comme la carte (`Caisse_BaseColor`, `Caisse_Normal`, `Caisse_ORM`) : elle devient
  `T_Caisse_BaseColor.png`. Pas besoin de `img.save()` : POP l'enregistre.
- Après la cuisson, **branchez l'image dans le matériau** (couleur → Base Color ; normale par un nœud Normal Map),
  sinon elle n'est ni exportée ni gardée. Une image cuite mais non utilisée est perdue.
- Un seul matériau par mesh de préférence, 2048 px au plus (Roblox accepte jusqu'à 4096 px), puissances de deux.

```python
im = bpy.data.images.new("Caisse_BaseColor", 512, 512)
t = m.node_tree.nodes.new("ShaderNodeTexImage"); t.image = im; m.node_tree.nodes.active = t
sc = bpy.context.scene; sc.render.engine = "CYCLES"; sc.cycles.samples = 16
sc.render.bake.use_pass_direct = sc.render.bake.use_pass_indirect = False
bpy.context.view_layer.objects.active = o; o.select_set(True)
bpy.ops.object.bake(type="DIFFUSE")
b = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
m.node_tree.links.new(t.outputs["Color"], b.inputs["Base Color"])
```

## Méthode

### Préparation (la plupart des défauts viennent d'ici)

1. Low poly : UV dépliées sans chevauchement, marge ≥ 8 px à la résolution de cuisson, échelle appliquée.
2. **Arêtes dures = coutures UV** sur le low poly ; jamais d'arête dure au milieu d'un îlot.
3. Triangulez le low poly comme le fera le moteur (export triangulé) : sinon coutures d'ombrage.
4. Le high poly couvre tout le low et ne dépasse que de peu ; paires nommées `X_low` / `X_high`, pièces écartées
   les unes des autres pendant la cuisson pour qu'elles ne se projettent pas entre elles.
5. Contrôle qualité des deux (`blender:controle`) : normales retournées et morceaux flottants font les déchets.

### Rayons

- `extrusion` (m) : doit dépasser la plus grande distance dont le high sort du low ; trop petit = trous, trop grand
  = détails des pièces voisines.
- **Cage** : copie du low gonflée, quand l'extrusion uniforme échoue (coins creux, pièces fines).

### Cartes

| Carte | Espace | Notes |
|---|---|---|
| normales | Non-Color, tangente ; **DirectX pour Unreal** (vert inversé) | 8 bits suffisent pour un jeu |
| occlusion (AO) | Non-Color | 64 à 256 échantillons |
| couleur de base | sRGB | par surcharge en émission des entrées du Principled |
| rugosité, métal | Non-Color | à ranger dans l'ORM |

ORM = R occlusion, V rugosité, B métal (standard Unreal et glTF). L'image cible doit être le nœud Image **actif**
dans **chaque** matériau du low ; POP enregistre les images branchées dans les matériaux (`T_*.png`).

### Défauts fréquents

| Symptôme | Cause | Remède |
|---|---|---|
| Lignes ondulées sur un cylindre | low trop pauvre | plus de segments, ou une cage |
| Détails penchés | normales moyennées du low | arêtes dures + coutures, ou cage |
| Zones noires | rayons qui ratent, normales retournées | plus d'extrusion, contrôle qualité |
| Coutures visibles dans le moteur | marge trop petite, arête dure sans couture | marge ≥ 16 px en 2K |
| Relief inversé dans Roblox | DirectX au lieu d'OpenGL | Roblox ne lit que l'OpenGL (espace tangent) : cuire en OpenGL (défaut de Blender) |
