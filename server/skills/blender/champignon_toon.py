# Exemple POP (#965) : champignon stylisé de 92 cm contour compris (style cartoon), couleurs plates saturées et contour noir par
# « coque inversée » : une copie gonflée aux normales retournées, avec son propre matériau. Elle s'exporte en FBX
# (c'est de la géométrie) ; dans UEFN, le matériau du contour doit rester une seule face (pas « Two Sided »).
# Adapté de EL4CTEO/blender-skills (MIT) : blender-stylized-npr (toon_setup.py, contour par coque inversée).
# ATTENDU dimensions_cm=101.3x101.3x91.6 triangles_max=1500
import bpy, bmesh, math


def pop_contour(objet, epaisseur=0.012, couleur="#111111"):
    """Ajoute à `objet` (échelle appliquée) un contour en coque inversée : Solidify vers l'extérieur, normales
    retournées, faces du contour sur un matériau à part. Épaisseur en mètres : 0,5 à 1,5 % de la taille de l'objet.
    Dans l'aperçu de POP (Cycles), la face avant de la coque est transparente, comme dans un moteur de jeu."""
    m = bpy.data.materials.get("Contour") or pop_materiau("Contour", couleur, rugosite=1.0)
    if not any(n.type == "MIX_SHADER" for n in m.node_tree.nodes):
        nt = m.node_tree
        sortie = next(n for n in nt.nodes if n.type == "OUTPUT_MATERIAL")
        bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
        mix, transp, geo = nt.nodes.new("ShaderNodeMixShader"), nt.nodes.new("ShaderNodeBsdfTransparent"), nt.nodes.new("ShaderNodeNewGeometry")
        # Transparent si la face est vue de dos OU si ce n'est pas un rayon de caméra (sinon la coque fait de
        # l'ombre à l'objet qu'elle entoure et tout sort noir).
        cam, inv, ou = nt.nodes.new("ShaderNodeLightPath"), nt.nodes.new("ShaderNodeMath"), nt.nodes.new("ShaderNodeMath")
        inv.operation, ou.operation = "SUBTRACT", "MAXIMUM"
        inv.inputs[0].default_value = 1.0
        nt.links.new(cam.outputs["Is Camera Ray"], inv.inputs[1])
        nt.links.new(geo.outputs["Backfacing"], ou.inputs[0])
        nt.links.new(inv.outputs[0], ou.inputs[1])
        nt.links.new(ou.outputs[0], mix.inputs[0])
        nt.links.new(bsdf.outputs[0], mix.inputs[1])
        nt.links.new(transp.outputs[0], mix.inputs[2])
        nt.links.new(mix.outputs[0], sortie.inputs["Surface"])
    objet.data.materials.append(m)
    s = objet.modifiers.new("contour", "SOLIDIFY")
    s.thickness, s.offset = epaisseur, 1.0
    s.use_flip_normals, s.use_rim, s.use_quality_normals = True, False, True
    s.material_offset = len(objet.data.materials) - 1
    return s


# Couleurs plates de style cartoon : saturées, ombres jamais grises (on choisit des teintes, pas du noir).
rouge = pop_materiau("Chapeau_rouge", "#D63A2F", rugosite=0.6)
creme = pop_materiau("Pied_creme", "#F2E3C2", rugosite=0.7)
pois = pop_materiau("Pois_blancs", "#FFFFFF", rugosite=0.6)
bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.16, depth=0.5, location=(0, 0, 0.25), end_fill_type="TRIFAN")
pied = bpy.context.object
pied.data.materials.append(creme)
bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=8, radius=0.5, location=(0, 0, 0.45))
chapeau = bpy.context.object
chapeau.scale = (1, 1, 0.9)
chapeau.data.materials.append(rouge)
bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)  # échelle seulement : centre gardé
# Demi-sphère : on retire la moitié basse et on ferme le trou en triangles (pas de n-gone).
bm = bmesh.new()
bm.from_mesh(chapeau.data)
bmesh.ops.delete(bm, geom=[v for v in bm.verts if v.co.z < -1e-4], context="VERTS")
trou = bmesh.ops.holes_fill(bm, edges=[e for e in bm.edges if e.is_boundary])["faces"]
bmesh.ops.triangulate(bm, faces=trou)
bm.to_mesh(chapeau.data)
bm.free()
objets = [pied, chapeau]
for x, y in [(0.0, -0.2), (0.18, 0.06), (-0.17, 0.08), (0.02, 0.22)]:
    # Pois posés sur le dessus du chapeau (pente faible), enfoncés de 1 cm dans sa surface.
    z = 0.45 + 0.45 * math.sqrt(1 - (x * x + y * y) / 0.25) - 0.01
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1, radius=0.07, location=(x, y, z))
    p = bpy.context.object
    p.scale = (1, 1, 0.35)
    bpy.ops.object.transform_apply(scale=True)
    p.data.materials.append(pois)
    objets.append(p)
for o in objets:
    pop_contour(o, epaisseur=0.008)
champignon = pop_finaliser("Champignon_toon", objets=objets, lissage=60)
pop_collision(champignon, [((0, 0, 0.25), (0.34, 0.34, 0.5)), ((0, 0, 0.7), (1.0, 1.0, 0.5))])
