# Contrôle qualité d'un asset

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-asset-qa` (qa_check.py) ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemple vérifié : `blender:table_controlee` (fonction
> `pop_controle`).

Ne supposez jamais qu'un mesh généré est juste : vérifiez par des nombres, puis regardez.

## Méthode

1. **Contrôle automatique** : recopiez `pop_controle` de `blender:table_controlee` et appelez-le **après**
   `pop_finaliser` (`pop_controle(objet)`). S'il trouve un défaut, il arrête le script et vous rend la liste.
   `blender_build` ajoute ses propres avertissements (pivot, échelle non appliquée, UV, n-gones, plusieurs objets).
2. **Corrigez chaque défaut** (tableau ci-dessous) et renvoyez, jusqu'à zéro défaut et zéro avertissement.
3. **Regardez la planche de 4 vues**, toujours : silhouette, proportions face au l'avatar de 154 cm (environ 5,5 studs), pièces qui flottent
   ou se traversent, faces noires.
4. Rapport à l'humain : triangles, défauts corrigés, ce qui reste et pourquoi.

## Ce que chaque défaut veut dire → remède

| Défaut | Cause | Remède |
|---|---|---|
| faces superposées | deux surfaces au même endroit (moins de 1 mm), même sens | supprimer la face cachée, ou décaler de 2 à 5 mm, ou enfoncer une pièce dans l'autre |
| faces dos à dos | boîtes collées face contre face | enfoncer légèrement une pièce dans l'autre (triangles gâchés sinon) |
| pièce qui ne touche rien | morceau séparé de tout le reste | le déplacer jusqu'au contact, ou le supprimer |
| pièce fermée retournée | normales vers l'intérieur | `bmesh.ops.recalc_face_normals` ou `mesh.normals_make_consistent(inside=False)` |
| arêtes à plus de 2 faces | géométrie non *manifold* | supprimer les faces en trop ; `delete_loose` |
| faces dégénérées | géométrie écrasée | `bmesh.ops.dissolve_degenerate(dist=1e-4)` |
| sommets en double (non détecté par `pop_controle`) | coutures pas soudées | `bmesh.ops.remove_doubles(dist=1e-4)` (`pop_nettoyer` de `blender:amas_rochers`) |
| n-gones | faces de plus de 4 côtés | trianguler (`TRIFAN` pour un fond de cylindre ; Triangulate `min_vertices=5`) |
| échelle négative ou non appliquée | transformation de l'objet | `pop_finaliser` ; une échelle négative retourne les normales à l'export |
| pas d'UV, UV de surface nulle | dépliage manquant ou raté | `blender:retopo-uv` |
| pivot pas au sol | l'asset flotte ou s'enfonce | `pop_finaliser` (centre de la base, z min = 0) |
| face sans matériau | emplacement vide | assigner un matériau ; Roblox montre la MeshPart en gris |

## Ce que le contrôle ne juge pas

- Silhouette et proportions à la distance de jeu ; comparez à la taille réelle (`dimensions_cm`).
- Ombrage : lissage sur des arêtes qui devraient être vives (`lissage=30` ou normales pondérées).
- Pièces qui se traversent alors qu'elles ne devraient pas (un pied de table qui sort du plateau).
- Géométrie intérieure cachée qui gâche des triangles.
- Le bon matériau sur la bonne pièce.

## Réglages

- `eps` (1 mm) : distance des faces superposées ; 5 mm pour un grand décor, 0,2 mm pour un tout petit objet.
- `contact` (2 mm) : tolérance de contact des pièces ; plus large pour un assemblage grossier.
- Au-delà de 300 000 triangles, le contrôle devient lent (limite de 120 s) : contrôlez par pièce, ou allégez
  d'abord (`blender:optimisation`).
