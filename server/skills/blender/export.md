# Exporter vers Roblox

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-export-pipelines` ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Seule la cible Roblox est gardée.

## Qui exporte quoi

**N'exportez pas vous-même.** Après votre script, POP exporte la scène en **FBX** pour Roblox (meshes seulement,
triangulés, Y en haut, « Apply Scalings » = « FBX Unit Scale », textures copiées et embarquées : réglages de la doc
de Roblox, « Export settings ») et en fait aussi un glTF et l'aperçu. Le modèle est gardé dans la galerie
(`gallery_id`). Ensuite :

1. `blender_vers_roblox` (`gallery_id`) : POP contrôle les limites, envoie les textures `T_*.png` en assets **Image**
   et le FBX en asset **Model** (Assets API d'Open Cloud), attend le traitement et rend `asset_id` et la modération.
2. `inserer_asset` (`asset_id`, `location` facultatif) : POP met le modèle dans la place ouverte dans Studio, ancré,
   posé au sol, remis à la taille attendue en studs, texture de couleur posée. Journalisé et annulable.

## Limites contrôlées avant l'envoi (refus avec la raison, rien ne part)

| Limite | Source |
|---|---|
| 20 000 triangles au plus **par maillage** (chaque objet devient une MeshPart) | doc de Roblox, « General specifications » |
| 20 Mo au plus par fichier (FBX et chaque texture) | doc de Roblox, Assets API |
| 2048 studs au plus par côté (1 stud = 28 cm, soit 573 m) | taille maximale d'une pièce Roblox |
| textures de 4096 px au plus de côté | doc de Roblox, « Texture specifications » |

## Liste avant l'export (ce que votre script doit laisser)

1. **Échelle** : modélisez en **mètres réels**, unité de scène 1,0, objets à l'échelle 1, rotation appliquée
   (`pop_finaliser`). `blender_build` rend `dimensions_studs` (1 stud = 28 cm).
2. **Pivot** : centre de la base au sol, objet à l'origine (`pop_finaliser`). Face avant vers **-Y** dans Blender.
3. **Modificateurs** : appliqués par `pop_finaliser`.
4. **Objets** : chaque objet devient une MeshPart dans un Model. Un seul objet (joint) pour un accessoire ; plusieurs
   si une partie doit bouger à part (porte) ou si un objet dépasse 20 000 triangles.
5. **Collisions** : pas dans le FBX. Roblox calcule la collision de chaque MeshPart (`CollisionFidelity`, réglable
   ensuite avec `update_instances`).
6. **Pas de n-gone** ; POP triangule à l'export.
7. **Matériaux** : un seul par objet de préférence (une MeshPart n'a qu'une texture de couleur) ; rien de procédural.
8. **Noms** : ASCII, uniques, sans espace : ce sont les noms des MeshPart dans Studio.
9. **Rien de caché ni d'inutile** : un objet caché est exporté quand même.

## Vérifier

- Avant l'envoi : `blender_build` rend `dimensions_cm`, `dimensions_studs`, `min_cm` (z min = 0), `triangles`,
  `materiaux`, `avertissements` et la planche de 4 vues.
- Après `inserer_asset` : `taille_studs` (taille dans Studio) et `echelle` (correction appliquée si Roblox l'avait
  importé à une autre taille). Regardez-le dans la place (capture de Studio si l'humain le demande).
- Modération : un asset « en cours d'examen » peut ne pas encore s'insérer (non vérifié : réessayez plus tard) ; « refusé » ne s'insère pas.

## Hors périmètre pour l'instant

Squelettes, animations, vêtements, accessoires d'avatar : POP ne fait que des **meshes statiques**.
