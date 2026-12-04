"""Prototype d'étude AutoVAT (#326) : cuit l'animation d'un FBX en Vertex Animation Texture.

Lancement (Blender 5.2 LTS, celui de Forge ; vérifié aussi avec 4.5) :
    blender -b --factory-startup -P tools/autovat_bake.py -- animation.fbx dossier_sortie [images_max]

Produit dans dossier_sortie :
- `vat_mesh.fbx` : le mesh au repos (première image), avec un second jeu d'UV « VAT » : U = (indice du sommet + 0,5)
  / largeur, V = 0,5 / hauteur ; une ligne de texture par image d'animation.
- `vat_pos.exr` : décalage de chaque sommet par rapport au repos, en centimètres et dans les axes d'Unreal
  (x, -y, z) × 100, flottants 16 bits (RGBA half), à lire sans filtrage, sans mips, sans sRGB.
- `vat_nrm.exr` : normale de chaque sommet à chaque image, mêmes axes, mêmes réglages.
- `vat.json` : sommets, images, largeur, hauteur, images par seconde, plus grand décalage.

Largeur et hauteur sont arrondies à la puissance de deux supérieure (règle de streaming d'UEFN au-delà de
1024 texels) ; 4096 au plus (limite d'UEFN), donc 4096 sommets au plus.
Écrit pour POP, pas repris d'OpenVAT (GPL-3) ni des outils VAT de SideFX.
"""
import bpy, sys, os, json

args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
if len(args) < 2:
    raise SystemExit("usage : -- animation.fbx dossier_sortie [images_max]")
entree, sortie = args[0], args[1]
images_max = int(args[2]) if len(args) > 2 else 128
MAX = 4096
os.makedirs(sortie, exist_ok=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.fbx(filepath=entree)
sc = bpy.context.scene
objets = [o for o in sc.objects if o.type == "MESH"]
if not objets:
    raise SystemExit("Le fichier ne contient aucun mesh.")

# Plage de l'animation : celle des actions importées, sinon celle de la scène.
plages = [a.frame_range for a in bpy.data.actions]
debut = int(min(p[0] for p in plages)) if plages else sc.frame_start
fin = int(max(p[1] for p in plages)) if plages else sc.frame_end
images = list(range(debut, fin + 1))
if len(images) > images_max:
    pas = len(images) / images_max
    images = [images[int(i * pas)] for i in range(images_max)]
fps = sc.render.fps / sc.render.fps_base * len(images) / max(1, fin - debut + 1)


def p2(n):
    v = 1
    while v < n:
        v *= 2
    return v


def releve():
    """Positions (monde) et normales de tous les sommets, objet après objet, à l'image courante."""
    dg = bpy.context.evaluated_depsgraph_get()
    pos, nrm = [], []
    for o in objets:
        e = o.evaluated_get(dg)
        m = e.to_mesh()
        mw = e.matrix_world
        rot = mw.to_3x3().inverted().transposed()
        for v in m.vertices:
            pos.append(mw @ v.co)
            nrm.append((rot @ v.normal).normalized())
        e.to_mesh_clear()
    return pos, nrm


sc.frame_set(images[0])
repos, _ = releve()
n = len(repos)
L, H = p2(n), p2(len(images))
if L > MAX or H > MAX:
    raise SystemExit(f"Trop de sommets ({n}) ou d'images ({len(images)}) : {MAX} au plus.")

px_pos = [0.0] * (L * H * 4)
px_nrm = [0.0] * (L * H * 4)
plus_grand = 0.0
for ligne, f in enumerate(images):
    sc.frame_set(f)
    pos, nrm = releve()
    if len(pos) != n:
        raise SystemExit("Le nombre de sommets change pendant l'animation : pas de VAT possible.")
    # Blender écrit les images de bas en haut : la ligne 0 (V = 0 côté Unreal) est la dernière du tableau.
    base = (H - 1 - ligne) * L * 4
    for i in range(n):
        d = (pos[i] - repos[i]) * 100.0
        k = base + i * 4
        px_pos[k:k + 4] = (d.x, -d.y, d.z, 1.0)
        px_nrm[k:k + 4] = (nrm[i].x, -nrm[i].y, nrm[i].z, 1.0)
        plus_grand = max(plus_grand, d.length)


def ecrire(nom, px):
    img = bpy.data.images.new(nom, L, H, alpha=True, float_buffer=True)
    img.colorspace_settings.name = "Non-Color"
    img.pixels.foreach_set(px)
    img.filepath_raw = os.path.join(sortie, nom + ".exr")
    img.file_format = "OPEN_EXR"
    sc.render.image_settings.file_format = "OPEN_EXR"
    sc.render.image_settings.color_depth = "16"
    sc.render.image_settings.exr_codec = "ZIP"
    img.save_render(img.filepath_raw, scene=sc)


ecrire("vat_pos", px_pos)
ecrire("vat_nrm", px_nrm)

# Mesh au repos : les objets figés à la première image, réunis, avec le jeu d'UV « VAT ».
sc.frame_set(images[0])
dg = bpy.context.evaluated_depsgraph_get()
statiques = []
for o in objets:
    m = bpy.data.meshes.new_from_object(o.evaluated_get(dg), depsgraph=dg)
    m.transform(o.matrix_world)
    s = bpy.data.objects.new(o.name + "_vat", m)
    sc.collection.objects.link(s)
    statiques.append(s)
for o in list(sc.objects):
    if o not in statiques:
        bpy.data.objects.remove(o)
for s in statiques:
    s.select_set(True)
bpy.context.view_layer.objects.active = statiques[0]
if len(statiques) > 1:
    bpy.ops.object.join()
mesh_vat = bpy.context.view_layer.objects.active
me = mesh_vat.data
if not me.uv_layers:
    me.uv_layers.new(name="UVMap")
uv = me.uv_layers.new(name="VAT")
for boucle in me.loops:
    uv.data[boucle.index].uv = ((boucle.vertex_index + 0.5) / L, 1.0 - 0.5 / H)
mesh_vat.name = "VAT"
bpy.ops.export_scene.fbx(filepath=os.path.join(sortie, "vat_mesh.fbx"), use_selection=False,
                         object_types={"MESH"}, mesh_smooth_type="FACE", bake_anim=False)
json.dump({"sommets": n, "images": len(images), "largeur": L, "hauteur": H, "fps": round(fps, 3),
           "decalage_max_cm": round(plus_grand, 2)}, open(os.path.join(sortie, "vat.json"), "w"))
print("AutoVAT :", json.load(open(os.path.join(sortie, "vat.json"))))
