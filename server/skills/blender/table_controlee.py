# Exemple POP (#965) : table de 160 × 80 × 75 cm, UV dépliées à la main (coutures sur les arêtes vives, densité de
# texels mesurée) et contrôle qualité qui arrête le script s'il trouve un défaut (faces superposées, pièces qui
# flottent, normales retournées, géométrie dégénérée). Les fonctions `pop_uv_coutures`, `pop_densite_texels` et
# `pop_controle` se recopient telles quelles dans un autre script.
# Adapté de EL4CTEO/blender-skills (MIT) : blender-asset-qa (qa_check.py), blender-retopology-uv (uv_pack.py,
# texel_density.py).
# ATTENDU dimensions_cm=160x80x75 triangles_max=900
import bpy, bmesh, math
from collections import Counter
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def pop_uv_coutures(o, angle=60, marge_px=8, resolution=1024):
    """Coutures sur chaque arête vive (> angle) et chaque bord ouvert, dépliage Angle Based, échelle des îlots
    égalisée, rangement avec une marge en pixels (8 px en 1K, 16 px en 2K)."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    for e in bm.edges:
        e.seam = len(e.link_faces) != 2 or e.calc_face_angle(0) > math.radians(angle)
    bm.to_mesh(o.data)
    bm.free()
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.unwrap(method="ANGLE_BASED", margin=marge_px / resolution)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(rotate=True, margin=marge_px / resolution)
    bpy.ops.object.mode_set(mode="OBJECT")


def pop_densite_texels(o, resolution=1024):
    """Densité moyenne en pixels par mètre pour une texture de `resolution` px (UEFN : 512 px/m en vue à la 3e
    personne ; textures en puissance de 2, 2K au plus)."""
    me = o.data
    me.calc_loop_triangles()
    uv = me.uv_layers.active.data
    a3 = a2 = 0.0
    for t in me.loop_triangles:
        p = [o.matrix_world @ me.vertices[v].co for v in t.vertices]
        q = [Vector((*uv[i].uv, 0)) for i in t.loops]
        a3 += (p[1] - p[0]).cross(p[2] - p[0]).length / 2
        a2 += (q[1] - q[0]).cross(q[2] - q[0]).length / 2
    return math.sqrt(a2 / a3) * resolution if a3 and a2 else 0.0


def pop_controle(o, eps=0.001, contact=0.002, dos_a_dos=True):
    """Contrôle d'un objet fini : lève une erreur avec la liste des défauts (le message revient à l'IA).
    Faces superposées (scintillent dans UEFN), faces dos à dos (triangles cachés ; dos_a_dos=False pour l'ignorer),
    pièces qui ne touchent rien, pièces fermées retournées, arêtes à plus de 2 faces, faces dégénérées, n-gones."""
    bm = bmesh.new()
    bm.from_object(o, bpy.context.evaluated_depsgraph_get())
    bm.transform(o.matrix_world)
    bmesh.ops.triangulate(bm, faces=bm.faces[:])
    bm.verts.ensure_lookup_table()
    pb = []
    # Îlots (pièces) : sommets reliés par des arêtes.
    parent = list(range(len(bm.verts)))
    def racine(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i
    for e in bm.edges:
        parent[racine(e.verts[0].index)] = racine(e.verts[1].index)
    ilot = [racine(i) for i in range(len(bm.verts))]
    aretes = Counter(len(e.link_faces) for e in bm.edges)
    if sum(n for k, n in aretes.items() if k > 2):
        pb.append("%d arêtes à plus de 2 faces" % sum(n for k, n in aretes.items() if k > 2))
    deg = sum(1 for f in bm.faces if f.calc_area() < 1e-10)
    if deg:
        pb.append("%d faces dégénérées (surface nulle)" % deg)
    # Pièce fermée retournée : volume signé négatif.
    volume, ferme = Counter(), {}
    for e in bm.edges:
        if len(e.link_faces) != 2:
            ferme[ilot[e.verts[0].index]] = False
    ref = {}
    for v in bm.verts:
        ref.setdefault(ilot[v.index], v.co.copy())
    for f in bm.faces:
        g = ilot[f.verts[0].index]
        a, b, c = (v.co - ref[g] for v in f.verts)
        volume[g] += a.dot(b.cross(c)) / 6
    retournees = [g for g in volume if ferme.get(g, True) and volume[g] < -1e-9]
    if retournees:
        pb.append("%d pièces fermées aux normales vers l'intérieur" % len(retournees))
    # Faces superposées : triangles parallèles à moins de eps qui se recouvrent, même sens = scintillement.
    pts = [v.co.copy() for v in bm.verts]
    tris = [[v.index for v in f.verts] for f in bm.faces]
    arbre = BVHTree.FromPolygons(pts, tris, epsilon=0.0)
    normales = [f.normal.copy() for f in bm.faces]
    superposees, dos = set(), set()
    for i, t in enumerate(tris):
        c = sum((pts[k] for k in t), Vector()) / 3
        for _, _, j, _ in arbre.find_nearest_range(c, eps):
            if j is None or j == i or set(t) & set(tris[j]) or abs(normales[i].dot(normales[j])) < 0.999:
                continue
            (superposees if normales[i].dot(normales[j]) > 0 else dos).add((min(i, j), max(i, j)))
    if superposees:
        pb.append("%d paires de faces superposées (décalez de 2 à 5 mm ou supprimez la face cachée)" % len(superposees))
    if dos and dos_a_dos:
        pb.append("%d paires de faces dos à dos (faces cachées : enfoncez une pièce dans l'autre)" % len(dos))
    # Pièces qui flottent : aucune autre pièce à moins de `contact`.
    groupes = {}
    for i, g in enumerate(ilot):
        groupes.setdefault(g, []).append(i)
    tri_ilot = [ilot[t[0]] for t in tris]
    if len(groupes) > 1:
        for g, vs in groupes.items():
            if any(j is not None and tri_ilot[j] != g for v in vs[:: max(1, len(vs) // 200)]
                   for _, _, j, _ in arbre.find_nearest_range(pts[v], contact)):
                continue
            # Pas de sommet proche : la pièce peut encore en traverser une autre (pied enfoncé dans un plateau).
            sous = BVHTree.FromPolygons(pts, [t for t, k in zip(tris, tri_ilot) if k == g], epsilon=0.0)
            if not any(tri_ilot[j] != g for _, j in sous.overlap(arbre)):
                pb.append("pièce de %d sommets qui ne touche rien vers %s m" % (len(vs), tuple(round(x, 2) for x in pts[vs[0]])))
    bm.free()
    ngones = sum(1 for p in o.data.polygons if len(p.vertices) > 4)
    if ngones:
        pb.append("%d n-gones" % ngones)
    if pb:
        raise ValueError("Contrôle qualité de %s : %s" % (o.name, " ; ".join(pb[:10])))


bois = pop_materiau("Bois_chene", "#A0784F", rugosite=0.7)  # chêne brut, sRGB ≈ (160, 120, 80)
L, P, H, E = 1.6, 0.8, 0.75, 0.05  # mètres ; plateau de 5 cm
bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, H - E / 2))
plateau = bpy.context.object
plateau.scale = (L, P, E)
pieds = []
for sx in (-1, 1):
    for sy in (-1, 1):
        # Pieds de 6 cm, qui rentrent de 1 cm dans le plateau : contact franc, aucune face superposée.
        bpy.ops.mesh.primitive_cube_add(size=1, location=(sx * (L / 2 - 0.08), sy * (P / 2 - 0.08), (H - E + 0.01) / 2))
        pied = bpy.context.object
        pied.scale = (0.06, 0.06, H - E + 0.01)
        pieds.append(pied)
for o in [plateau] + pieds:
    o.data.materials.append(bois)
table = pop_finaliser("Table_chene", lissage=None, uv=False)  # UV faites ci-dessous, à la main
pop_uv_coutures(table, angle=60, marge_px=8, resolution=1024)
densite = pop_densite_texels(table, 1024)
if not 100 <= densite <= 2048:
    raise ValueError("Densité de texels de %d px/m : hors plage" % densite)
pop_controle(table)
pop_collision(table)
