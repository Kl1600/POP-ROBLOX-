# Exemple POP (#965) : amas de rochers de 300 × 300 × 90 cm pour habiller un décor. Rochers répartis par un tirage
# de Poisson (distance minimale entre eux), nettoyés (fusion des sommets proches, faces dégénérées, sommets isolés)
# puis allégés par Decimate jusqu'au budget de triangles ; une collision par gros rocher (10 au plus).
# Adapté de EL4CTEO/blender-skills (MIT) : blender-environment-kits (scatter.py) et blender-game-optimization
# (make_lods.py, mesh_stats.py).
# ATTENDU dimensions_cm=300x300x90 triangles_max=2500
import bpy, bmesh, random, math
from mathutils import Vector

random.seed(11)  # même amas à chaque essai ; changez la graine pour une variante
ZONE, BUDGET = 1.5, 2400  # demi-côté de la zone (m), triangles visés (grand objet simple : 2 500 au plus)


def pop_poisson(n_max, rayon_zone, distance_min, essais=300):
    """Points (x, y) dans un disque, jamais plus proches que distance_min (tirage de Poisson par rejet)."""
    pts = []
    for _ in range(essais):
        a, r = random.uniform(0, 2 * math.pi), rayon_zone * math.sqrt(random.random())
        p = Vector((r * math.cos(a), r * math.sin(a)))
        if all((p - q).length >= distance_min for q in pts):
            pts.append(p)
            if len(pts) == n_max:
                break
    return pts


def pop_nettoyer(o, distance=1e-4):
    """Fusion des sommets à moins de `distance`, faces dégénérées dissoutes, sommets isolés supprimés."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=distance)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges[:], dist=distance)
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(o.data)
    bm.free()


def pop_alleger(o, budget):
    """Decimate (Collapse) jusqu'au budget de triangles, si besoin ; rend le nombre de triangles obtenu."""
    o.data.calc_loop_triangles()
    n = len(o.data.loop_triangles)
    if n > budget:
        d = o.modifiers.new("alleger", "DECIMATE")
        d.decimate_type, d.ratio, d.use_collapse_triangulate = "COLLAPSE", budget / n * 0.98, True
        bpy.context.view_layer.objects.active = o
        bpy.ops.object.modifier_apply(modifier=d.name)
        o.data.calc_loop_triangles()
        n = len(o.data.loop_triangles)
    return n


roche = pop_materiau("Roche", "#8C8C86", rugosite=0.95)  # roche : sRGB ≈ 140, diélectrique, rugueuse
mousse = pop_materiau("Mousse", "#4B6E2D", rugosite=0.8)  # herbe/mousse : sRGB ≈ (75, 110, 45)
rochers = []
for i, p in enumerate(pop_poisson(9, ZONE - 0.45, 0.7)):
    taille = random.uniform(0.35, 0.9)
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=3, radius=taille / 2, location=(p.x, p.y, 0))
    o = bpy.context.object
    for v in o.data.vertices:
        v.co *= random.uniform(0.8, 1.15)
        v.co.z = max(v.co.z * 0.75, -taille * 0.1)  # aplati, base enfoncée de 10 % : posé, pas flottant
    o.rotation_euler.z = random.uniform(0, 2 * math.pi)
    o.data.materials.append(roche)
    o.data.materials.append(mousse)
    for f in o.data.polygons:  # la mousse pousse sur les faces tournées vers le ciel
        f.material_index = 1 if f.normal.z > 0.8 else 0
    rochers.append(o)
# Mise à la taille exacte de l'amas : boîte englobante ramenée à 300 × 300 × 90 cm.
bpy.context.view_layer.update()
pts = [o.matrix_world @ v.co for o in rochers for v in o.data.vertices]
lo = Vector([min(p[i] for p in pts) for i in range(3)])
hi = Vector([max(p[i] for p in pts) for i in range(3)])
cible = Vector((2 * ZONE, 2 * ZONE, 0.9))
for o in rochers:
    for v in o.data.vertices:
        w = o.matrix_world @ v.co
        v.co = o.matrix_world.inverted() @ Vector([(w[i] - lo[i]) / (hi[i] - lo[i]) * cible[i] for i in range(3)])
gros = sorted(rochers, key=lambda o: -max(o.dimensions))[:10]
boites = []
for o in gros:  # collision : une boîte par rocher (convexe), mesurée avant la jonction
    ws = [o.matrix_world @ v.co for v in o.data.vertices]
    a = Vector([min(w[i] for w in ws) for i in range(3)])
    b = Vector([max(w[i] for w in ws) for i in range(3)])
    boites.append((a, b))
amas = pop_finaliser("Amas_rochers", lissage=None)
pop_nettoyer(amas)
pop_alleger(amas, BUDGET)
# pop_finaliser a recentré l'amas (pivot au centre de la base) : on recentre les boîtes de la même façon.
pop_collision(amas, [(((a + b) / 2) - Vector((ZONE, ZONE, 0)), b - a) for a, b in boites])
