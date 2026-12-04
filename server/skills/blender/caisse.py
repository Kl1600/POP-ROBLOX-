# Exemple POP (#956) : caisse en bois de 100 × 100 × 100 cm, cadre de poutres et panneaux, une collision boîte.
# ATTENDU dimensions_cm=100x100x100 triangles_max=900
import bpy

T = 1.0  # côté de la caisse, en mètres (1 unité Blender = 1 m = 100 cm dans UEFN)
P = 0.09  # section des poutres du cadre
clair = pop_materiau("Bois_clair", "#B9894F", rugosite=0.8)
fonce = pop_materiau("Bois_fonce", "#6E4A2A", rugosite=0.85)

def boite(nom, centre, taille, mat, biseau=0.0):
    bpy.ops.mesh.primitive_cube_add(size=1, location=centre)
    o = bpy.context.object
    o.name = nom
    o.scale = taille
    o.data.materials.append(mat)
    if biseau:
        bpy.ops.object.transform_apply(scale=True)
        b = o.modifiers.new("biseau", "BEVEL")
        b.width, b.segments = biseau, 1
    return o

# Panneau central, légèrement en retrait du cadre.
boite("panneaux", (0, 0, T / 2), (T - 0.03, T - 0.03, T - 0.03), fonce)
# 12 poutres sur les arêtes : les verticales de toute la hauteur, les autres entre elles (aucune face superposée :
# deux faces au même endroit scintillent dans UEFN et sortent noires à l'aperçu).
h, c = T / 2 - P / 2, T - 2 * P - 0.002
for i, (sx, sy) in enumerate([(1, 1), (1, -1), (-1, 1), (-1, -1)]):
    boite("poutre_z%d" % i, (sx * h, sy * h, T / 2), (P, P, T), clair, 0.01)
    boite("poutre_x%d" % i, (0, sx * h, T / 2 + sy * h), (c, P, P), clair, 0.01)
    boite("poutre_y%d" % i, (sx * h, 0, T / 2 + sy * h), (P, c, P), clair, 0.01)

caisse = pop_finaliser("Caisse", lissage=None)
pop_collision(caisse)
