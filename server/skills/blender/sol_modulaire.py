# Exemple POP (#965) : dalle de sol modulaire à la grille de Fortnite (512 × 512 × 24 cm), 4 carreaux séparés par
# des joints creux, avec la vérification d'un kit modulaire : emprise multiple de la grille, pivot au centre de la
# base, aucun trou à l'intérieur de la pièce, sommets des bords sur la grille (les pièces voisines se raccordent).
# Adapté de EL4CTEO/blender-skills (MIT) : blender-environment-kits (kit_check.py).
# ATTENDU dimensions_cm=512x512x24 triangles_max=700
import bpy, bmesh

G, E = 5.12, 0.24  # grille de construction (m) et épaisseur d'un sol de Fortnite
J = 0.02  # largeur des joints entre carreaux


def pop_verifier_kit(o, grille=5.12, pas=0.16, tol=0.001):
    """Vérifie une pièce de kit modulaire (après pop_finaliser) ; lève une erreur avec la liste des défauts.
    grille : l'emprise X et Y doit en être un multiple (512, ou 256 / 128 pour une demi / un quart de pièce) ;
    pas : les sommets des bords ouverts doivent tomber sur ce pas pour se raccorder aux voisines."""
    sur = lambda x, g: abs(x / g - round(x / g)) * g <= tol
    vs = [o.matrix_world @ v.co for v in o.data.vertices]
    lo = [min(v[i] for v in vs) for i in range(3)]
    hi = [max(v[i] for v in vs) for i in range(3)]
    pb = []
    for i, axe in enumerate("XY"):
        d = hi[i] - lo[i]
        if d >= grille / 4 - tol and not sur(d, grille / 4):
            pb.append("emprise %s de %.1f cm : pas un multiple de %g cm" % (axe, d * 100, grille * 25))
    if abs(lo[2]) > tol or abs(lo[0] + hi[0]) > 2 * tol or abs(lo[1] + hi[1]) > 2 * tol:
        pb.append("pivot pas au centre de la base (z min = 0, centré en X et Y)")
    bm = bmesh.new()
    bm.from_mesh(o.data)
    ouverts = {v for e in bm.edges if e.is_boundary for v in e.verts}
    au_bord = lambda c: any(abs(c[i] - b[i]) <= tol for b in (lo, hi) for i in range(3) if hi[i] - lo[i] > tol)
    trous = [v for v in ouverts if not au_bord(o.matrix_world @ v.co)]
    hors_pas = [v for v in ouverts if au_bord(o.matrix_world @ v.co)
                and not all(sur((o.matrix_world @ v.co)[i], pas) for i in range(2))]
    bm.free()
    if trous:
        pb.append("%d sommets de bord ouvert à l'intérieur de la pièce (trous)" % len(trous))
    if hors_pas:
        pb.append("%d sommets de raccord hors du pas de %g cm" % (len(hors_pas), pas * 100))
    if pb:
        raise ValueError("Kit modulaire, %s : %s" % (o.name, " ; ".join(pb)))


beton = pop_materiau("Beton", "#86837C", rugosite=0.9)  # béton : sRGB 130 à 150, diélectrique
joint = pop_materiau("Joint", "#4A4844", rugosite=0.95)
# Sous-couche pleine (les joints la laissent voir), puis 4 carreaux de 256 cm moins les joints, posés dessus.
bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, (E - 0.02) / 2))
base = bpy.context.object
base.scale = (G, G, E - 0.02)
base.data.materials.append(joint)
for sx in (-1, 1):
    for sy in (-1, 1):
        bpy.ops.mesh.primitive_cube_add(size=1, location=(sx * G / 4, sy * G / 4, E - 0.0125))
        c = bpy.context.object
        c.scale = (G / 2 - J, G / 2 - J, 0.025)  # enfoncé de 5 mm : pas de faces dos à dos
        bpy.ops.object.transform_apply(scale=True)
        c.data.materials.append(beton)
        b = c.modifiers.new("biseau", "BEVEL")
        b.width, b.segments = 0.008, 1
sol = pop_finaliser("Sol_512", lissage=None)
pop_verifier_kit(sol, grille=G)
pop_collision(sol)
