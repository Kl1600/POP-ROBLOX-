# Exemple POP (#965) : caisse de munitions en métal de 80 × 40 × 40 cm, en « mid-poly » (biseaux qui durcissent les
# normales + Weighted Normal, sans cuisson de texture), poignées creusées par booléen, valeurs PBR mesurées.
# Adapté de EL4CTEO/blender-skills (MIT) : blender-hardsurface-modeling (apply_stack.py) et blender-pbr-materials.
# ATTENDU dimensions_cm=80x40x40 triangles_max=2000
import bpy, math

L, P, H = 0.8, 0.4, 0.4  # mètres (1 unité Blender = 1 m = 100 cm dans UEFN)

# Valeurs mesurées (blender:materiaux) : peinture = diélectrique (metal 0), acier brut = metal 1, clair (F0 ≥ sRGB 180).
peinture = pop_materiau("Peinture_kaki", "#4E5B31", rugosite=0.5)
acier = pop_materiau("Acier", "#C4C7C7", rugosite=0.45, metal=1.0)


def boite(nom, centre, taille, mat):
    bpy.ops.mesh.primitive_cube_add(size=1, location=centre)
    o = bpy.context.object
    o.name = nom
    o.scale = taille
    bpy.ops.object.transform_apply(scale=True)  # échelle appliquée AVANT biseaux et booléens
    if mat:
        o.data.materials.append(mat)
    return o


def pile_midpoly(o, largeur=None, segments=3, angle=30, coupeurs=()):
    """Pile hard-surface « mid-poly » : booléens (EXACT) → Bevel (angle, normales durcies) → Weighted Normal →
    Triangulate des n-gones."""
    for p in o.data.polygons:
        p.use_smooth = True  # Weighted Normal et harden_normals demandent un lissage
    for c in coupeurs:
        b = o.modifiers.new("bool_" + c.name, "BOOLEAN")
        b.object, b.operation, b.solver = c, "DIFFERENCE", "EXACT"
    bev = o.modifiers.new("biseau", "BEVEL")
    bev.width = largeur or max(o.dimensions) * 0.01  # 0,5 à 2 % de la pièce, le même sur tout l'asset
    bev.segments = segments
    bev.limit_method = "ANGLE"
    bev.angle_limit = math.radians(angle)
    bev.use_clamp_overlap = True
    bev.harden_normals = True
    wn = o.modifiers.new("normales", "WEIGHTED_NORMAL")
    wn.mode, wn.weight, wn.keep_sharp = "FACE_AREA", 50, True
    # Les booléens laissent des n-gones : on ne triangule qu'eux (5 côtés et plus), normales gardées.
    tri = o.modifiers.new("ngones", "TRIANGULATE")
    tri.min_vertices, tri.keep_custom_normals = 5, True
    return o


# Coupeurs des poignées : ils dépassent nettement de la paroi (pas de face coplanaire), puis on les supprime.
coupeurs = [boite("coupe_%d" % i, (s * L / 2, 0, H * 0.72), (0.08, 0.16, 0.05), None) for i, s in enumerate((-1, 1))]
corps = pile_midpoly(boite("corps", (0, 0, H * 0.44), (L, P, H * 0.88), peinture), coupeurs=coupeurs)
# Couvercle un peu plus large que le corps, posé dessus (contact franc, pas de faces superposées).
couvercle = pile_midpoly(boite("couvercle", (0, 0, H * 0.94), (L - 0.01, P - 0.01, H * 0.12), acier))
# Les booléens sont appliqués par pop_finaliser (conversion en mesh) : les coupeurs ne servent plus.
for c in coupeurs:
    c.hide_set(True)
    c.hide_render = True
objets = [corps, couvercle]
caisse = pop_finaliser("Caisse_munitions", objets=objets, lissage=180)  # 180 : garde les normales pondérées
for c in coupeurs:
    bpy.data.objects.remove(c)  # aucun objet caché ni inutile dans l'export
pop_collision(caisse)
