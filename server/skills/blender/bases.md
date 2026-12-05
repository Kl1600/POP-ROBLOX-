# Blender dans POP Forge : bases du code bpy

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-core` ; licence : `LICENSE-blender-skills.md`
> (© 2026 EL4CTEO). La méthode de POP (échelle en studs, budgets, vérification) est dans la compétence `blender`.

## Comment votre script tourne

- Un seul script Python, envoyé par `blender_build`. Forge le lance dans Blender **sans fenêtre** (mode arrière-plan),
  isolé : **pas d'Internet, pas de fichiers de l'humain, pas d'extension à installer, pas de serveur MCP Blender**.
  Seul le dossier `TRAVAIL` est accessible. Arrêt après 120 s.
- La scène est vide au départ. `pop_materiau` et `pop_finaliser` sont déjà définis (sans import).
- On ne vous rend pas ce que le script affiche (`print`) : seulement les mesures (dimensions, triangles,
  matériaux, avertissements) et la planche de 4 vues. Pour signaler un problème depuis le script, **levez une
  erreur** (`raise ValueError("...")`) : son message vous revient avec la ligne (`script.py, ligne N`).
- Les fonctions des exemples vérifiés (`blender:table_controlee`, `blender:amas_rochers`…) se recopient dans votre
  script : il ne peut rien importer d'autre que les modules de Blender (`bpy`, `bmesh`, `mathutils`, `numpy`…).

## Règles de code

- **L'API des données plutôt que les opérateurs** : `bpy.data`, `bmesh`, `mesh.attributes`, `foreach_get/set`
  avec numpy. Les opérateurs (`bpy.ops`) dépendent du contexte et de la sélection, et beaucoup demandent une vue 3D
  qui n'existe pas sans fenêtre (`uv.smart_project`, `uv.unwrap`, `mesh.*` en mode Édition marchent).
- Opérateur inévitable : `with bpy.context.temp_override(object=o, active_object=o, selected_objects=[o],
  selected_editable_objects=[o]): bpy.ops...` et vérifiez qu'il rend `{'FINISHED'}`.
- **Mode Édition** : `o.data` n'est pas à jour tant qu'on y est. Repassez en mode Objet avant de lire, ou utilisez
  `bmesh.from_edit_mesh` puis `bmesh.update_edit_mesh`.
- **Nœuds** : cherchez-les par `type` (`n.type == "BSDF_PRINCIPLED"`), jamais par leur nom (traduit selon la
  langue). Les entrées par nom anglais (`inputs["Base Color"]`) vont bien.
- **Énumérations** : valeurs valides par `[i.identifier for i in T.bl_rna.properties[p].enum_items]` ; dans le doute,
  affectez dans un `try/except TypeError` (le message liste les valeurs permises).
- **Données évaluées** (modificateurs compris) : `o.evaluated_get(depsgraph).to_mesh()`, puis toujours
  `to_mesh_clear()`. `bpy.context.view_layer.update()` avant de relire `matrix_world` après un changement.
- **Données libérées** : appliquer ou retirer un modificateur, supprimer un objet libère la donnée. Notez les noms
  d'abord (`[m.name for m in o.modifiers]`) et ne touchez plus l'ancienne référence Python.
- **Ne vous fiez pas aux noms par défaut** (« Cube.001 ») : gardez les références, renommez explicitement.
- **Échelle** : 1 unité Blender = 1 m (modélisez en mètres réels ; Roblox compte en studs, 1 stud = 28 cm, et POP remet le modèle à la bonne taille en studs à l'insertion). Appliquez l'échelle avant
  biseaux, modificateurs à distance, cuisson et export. Attention : `transform_apply()` applique par défaut
  **aussi la position et la rotation** ; pour l'échelle seule, `transform_apply(location=False, rotation=False,
  scale=True)`.
- **Gros meshes** : pas d'opérateur sommet par sommet ; numpy et `foreach_get`.

## Changements de l'API 5.x qui cassent les anciens tutoriels

| Ancien | Nouveau |
|---|---|
| `mesh.use_auto_smooth`, `auto_smooth_angle` | supprimés (4.1) : `shade_smooth_by_angle`, ou le `lissage` de `pop_finaliser` |
| `mesh.calc_normals_split()`, `loop.normal` | `mesh.corner_normals` (lecture seule) (4.1) |
| `material.use_nodes = True` | obsolète (5.0) : un nouveau matériau a déjà Principled BSDF + sortie |
| Principled `Specular`, `Transmission`, `Emission`, `Subsurface`, `Clearcoat` | `Specular IOR Level`, `Transmission Weight`, `Emission Color`, `Subsurface Weight`, `Coat Weight` (4.0) |
| Booléen `solver="FAST"` | `FLOAT` ; solveurs `EXACT` (défaut), `FLOAT`, `MANIFOLD` (4.5+) (5.0) |
| `ng.inputs.new()` sur un groupe de nœuds | `ng.interface.new_socket(nom, in_out="INPUT", socket_type="NodeSocketFloat")` (4.0) |
| `mod["Socket_2"] = 1.0` (Geometry Nodes) | `mod.properties.inputs.Socket_2.value = 1.0` (5.2) |
| sélection UV par carte, `BMLoopUV.select` | attributs partagés `.uv_select_*` (5.0) |
| `material.blend_method` | `material.surface_render_method` = `DITHERED` / `BLENDED` (4.2) |
| moteur `BLENDER_EEVEE_NEXT` | `BLENDER_EEVEE` (5.0) |
| `scene.node_tree` (compositeur) | `scene.compositing_node_group` (5.0) |
| Python 3.11 | Python 3.13 (5.1) |
| module `gpu` en arrière-plan | appeler `gpu.init()` d'abord (5.2) ; `bgl` n'existe plus |

Quand quelque chose manque : `dir(objet)`, `T.bl_rna.properties.keys()` disent la vérité plus vite que la
documentation.

## Vérifier avant de dire « fini »

1. Des nombres, pas des adjectifs : triangles, objets, matériaux, `dimensions_cm` (rendus par `blender_build`).
2. Géométrie modifiée : contrôle qualité (`blender:controle`, fonction `pop_controle` de `blender:table_controlee`).
3. Regardez la planche de 4 vues, et corrigez chaque avertissement.

## Vers quelle compétence aller

Voir le tableau d'orientation de la compétence `blender` (§8).
