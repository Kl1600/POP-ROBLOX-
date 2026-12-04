# Exemple POP (#956) : barrière en bois de 200 cm de long, 100 cm de haut (2 poteaux, 3 lisses), collision boîte.
# ATTENDU dimensions_cm=200x10x100 triangles_max=400
import bpy

L, H = 2.0, 1.0  # longueur et hauteur en mètres
bois = pop_materiau("Bois_barriere", "#8A5A33", rugosite=0.9)
peinture = pop_materiau("Peinture_blanche", "#E8E4DA", rugosite=0.6)

def boite(nom, centre, taille, mat):
    bpy.ops.mesh.primitive_cube_add(size=1, location=centre)
    o = bpy.context.object
    o.name = nom
    o.scale = taille
    o.data.materials.append(mat)
    return o

for i, x in enumerate((-L / 2 + 0.05, L / 2 - 0.05)):
    boite("poteau%d" % i, (x, 0, (H - 0.06) / 2), (0.1, 0.1, H - 0.06), bois)
    boite("chapeau%d" % i, (x, 0, H - 0.03), (0.1, 0.1, 0.06), peinture)
for i, z in enumerate((0.25, 0.55, 0.85)):
    boite("lisse%d" % i, (0, 0.02, z), (L - 0.2, 0.04, 0.12), peinture)

barriere = pop_finaliser("Barriere", lissage=None)
pop_collision(barriere)
