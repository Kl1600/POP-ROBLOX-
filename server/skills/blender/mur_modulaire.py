# Exemple POP (#956) : mur modulaire de 512 × 24 × 384 cm (environ 18 × 1 × 14 studs) avec une porte de
# 128 × 256 cm, plinthe et linteau.
# ATTENDU dimensions_cm=512x24x384 triangles_max=1000
import bpy

L, E, H = 5.12, 0.24, 3.84  # largeur, épaisseur, hauteur (mètres) : un mur de 18 × 1 × 14 studs environ
PL, PH = 1.28, 2.56  # porte : un quart de la largeur, deux tiers de la hauteur
crepi = pop_materiau("Crepi", "#D8D2C4", rugosite=0.9)
pierre = pop_materiau("Pierre_plinthe", "#7D776E", rugosite=0.95)

def boite(nom, x0, x1, z0, z1, mat, e=E - 0.04):
    bpy.ops.mesh.primitive_cube_add(size=1, location=((x0 + x1) / 2, 0, (z0 + z1) / 2))
    o = bpy.context.object
    o.name = nom
    o.scale = (x1 - x0, e, z1 - z0)
    o.data.materials.append(mat)
    return o

# Le mur en trois blocs autour de la porte (pas de booléen : pas de n-gones ni de faces abîmées).
boite("gauche", -L / 2, -PL / 2, 0, H, crepi)
boite("droite", PL / 2, L / 2, 0, H, crepi)
boite("dessus", -PL / 2, PL / 2, PH, H, crepi)
# Plinthe et linteau : 2 cm de débord de chaque côté du crépi (épaisseur totale 24 cm).
# Rien d'aligné sur une face du crépi (faces superposées = scintillement) : plinthe en retrait de 1 cm aux bouts,
# linteau qui descend de 2 cm sous le haut de la porte.
boite("plinthe_g", -L / 2 + 0.01, -PL / 2 - 0.01, 0, 0.3, pierre, E)
boite("plinthe_d", PL / 2 + 0.01, L / 2 - 0.01, 0, 0.3, pierre, E)
boite("linteau", -PL / 2 - 0.15, PL / 2 + 0.15, PH - 0.02, PH + 0.2, pierre, E)

mur = pop_finaliser("Mur_porte", lissage=None)
