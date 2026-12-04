# Exporter vers UEFN

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-export-pipelines` et sa fiche Unreal ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Seule la cible UEFN est gardée (Roblox, Unity, Godot, web et USD
> retirés).

## Qui exporte quoi

**N'exportez pas vous-même.** Après votre script, POP exporte la scène en **FBX** (meshes seulement, unité convertie
en cm, lissage par face) et Forge en fait aussi un glTF et l'aperçu. `blender_build` rend `local_path` (le FBX sur
le PC de l'humain) ; `import_asset` l'importe dans UEFN **si l'humain le veut** (journalisé, annulable). Le FBX
passe par l'import FBX d'Unreal ; un GLB passerait par Interchange, pas encore activé dans POP (`KB/UEFN.md`).

## Liste avant l'export (ce que votre script doit laisser)

1. **Échelle** : unité de scène 1,0, objets à l'échelle 1, rotation appliquée (`pop_finaliser`).
2. **Pivot** : centre de la base au sol, objet à l'origine (`pop_finaliser`). Face avant vers **-Y** dans Blender.
3. **Modificateurs** : appliqués par `pop_finaliser` (les booléens deviennent de la vraie géométrie, les normales
   pondérées restent si `lissage=180`).
4. **Un seul mesh** : UEFN importe un mesh par objet ; plusieurs objets = plusieurs assets.
5. **Collisions** dans le même FBX : `UCX_<nom du mesh>_NN` (convexe, 255 sommets au plus, sans chevauchement) ;
   Unreal comprend aussi `UBX_` (boîte), `USP_` (sphère), `UCP_` (capsule). `pop_collision` fait des `UCX_`.
6. **Triangles et n-gones** : pas de n-gone (les tangentes du FBX échouent en silence dessus) ; triangulez-les.
7. **Matériaux** : Principled simples (`pop_materiau`), nommés par rôle, le moins possible ; rien de procédural.
8. **Noms** : ASCII, uniques, sans espace ; UEFN retrouve meshes et matériaux par leur nom à chaque réimport.
9. **Rien de caché ni d'inutile** : un objet caché est exporté quand même.

## Ce qu'Unreal attend (rappel de la fiche Unreal)

- Unité dans l'en-tête du FBX : Unreal convertit en cm **sans** échelle 100 sur l'objet.
- Lissage « Face » : pas d'avertissement « no smoothing groups ».
- LOD : `<Mesh>_LOD0..N` dans un FBX avec « Import Mesh LODs » ; POP n'exporte que le LOD0 (`blender:optimisation`).
- UV de lightmap : Unreal peut la générer ; n'en livrez une que si on la demande.
- Sockets : vides nommés `SOCKET_<Nom>` ; POP n'exporte que les meshes, donc pas de socket pour l'instant.
- Nanite : réservé aux meshes statiques opaques ; pas un objectif pour les assets de POP (budgets d'Epic).
- Textures (plus tard) : couleur de base sRGB, normales **DirectX**, ORM sans sRGB, noms `T_<Asset>_BC/_N/_ORM`.

## Vérifier après l'export

- `blender_build` relit le résultat : `dimensions_cm`, `min_cm` (z min = 0), `triangles`, `collisions`,
  `materiaux`, `avertissements`. Le banc de POP relit aussi le glTF dans un Blender neuf (mêmes dimensions).
- Dans UEFN (humain) : taille à côté d'un joueur, normales et lissage, collisions (on bute dessus, on passe par la
  porte).

## Hors périmètre pour l'instant

Squelettes, animations, morph targets, vêtements, cheveux : POP ne fait que des **meshes statiques**. Une animation
peut devenir une texture d'animation de sommets (VAT, `KB/UEFN.md` #326), pas par `blender_build`.
