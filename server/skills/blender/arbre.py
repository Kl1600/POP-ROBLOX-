# Exemple POP (#956) : sapin stylisé de 450 cm (tronc à 8 côtés, 3 cônes de feuillage), collision sur le tronc.
# ATTENDU dimensions_cm=260x260x450 triangles_max=1500
import bpy

tronc_m = pop_materiau("Ecorce", "#5B3A22", rugosite=0.9)
feuilles = pop_materiau("Feuillage", "#2F7A3A", rugosite=0.8)

bpy.ops.mesh.primitive_cone_add(vertices=8, radius1=0.2, radius2=0.12, depth=1.4, end_fill_type="TRIFAN", location=(0, 0, 0.7))
tronc = bpy.context.object
tronc.data.materials.append(tronc_m)
# Étages de feuillage (cônes à 12 côtés, fond en triangles : pas de n-gone) : (rayon, hauteur, z de la base), du bas vers le haut.
for i, (r, h, z) in enumerate([(1.3, 1.6, 1.0), (1.0, 1.4, 1.9), (0.7, 1.4, 3.1)]):
    bpy.ops.mesh.primitive_cone_add(vertices=12, radius1=r, depth=h, end_fill_type="TRIFAN", location=(0, 0, z + h / 2))
    bpy.context.object.data.materials.append(feuilles)

arbre = pop_finaliser("Sapin", lissage=None)
# Collision : le tronc seulement (on passe sous les branches), boîte de 40 × 40 × 140 cm.
pop_collision(arbre, [((0, 0, 0.7), (0.4, 0.4, 1.4))])
