# Exemple POP (#956) : rocher low poly de 120 × 100 × 80 cm (icosphère déformée, faces plates), collision boîte.
# ATTENDU dimensions_cm=120x100x80 triangles_max=600
import bpy, random
from mathutils import Vector

random.seed(7)  # même rocher à chaque essai ; changez la graine pour une variante
DIM = Vector((1.2, 1.0, 0.8))  # taille voulue en mètres
bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=3, radius=0.5)
o = bpy.context.object
for v in o.data.vertices:
    v.co *= random.uniform(0.82, 1.12)
for v in o.data.vertices:  # base aplatie : le rocher tient au sol
    v.co.z = max(v.co.z, -0.32)
# Mise à la taille exacte : on ramène la boîte englobante à DIM.
lo = Vector([min(v.co[i] for v in o.data.vertices) for i in range(3)])
hi = Vector([max(v.co[i] for v in o.data.vertices) for i in range(3)])
for v in o.data.vertices:
    v.co = Vector([(v.co[i] - lo[i]) / (hi[i] - lo[i]) * DIM[i] for i in range(3)])
o.data.materials.append(pop_materiau("Roche", "#8C8C86", rugosite=0.95))

rocher = pop_finaliser("Rocher", lissage=None)
pop_collision(rocher)
