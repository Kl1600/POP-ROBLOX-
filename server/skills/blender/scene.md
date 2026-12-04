# Préparer la scène : unités, noms, pivot, propreté

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-scene-setup` ; licence : `LICENSE-blender-skills.md`
> (© 2026 EL4CTEO). Règles d'échelle et de pivot de POP : compétence `blender` (§1, §4).

Dans POP, chaque `blender_build` part d'une **scène vide** et produit **un asset** : pas de fichier .blend à
organiser, pas de bibliothèque liée ni de bibliothèque d'assets (le script n'a accès à aucun fichier). Ce qui reste
utile de la mise en place d'une scène :

## Unités et échelle

- Système métrique, échelle d'unité **1,0**, longueurs en mètres : c'est la scène par défaut, n'y touchez pas.
  L'export FBX de POP convertit en centimètres pour UEFN (un cube de 1 m arrive à 100 cm).
- Repères UEFN : joueur 192 cm, grille 512 cm (voir `blender` §1). Repères du monde réel (en m) : porte 2,0 à 2,1
  × 0,9 ; plafond 2,4 à 2,7 ; table 0,75 ; assise de chaise 0,45 ; plan de travail 0,9 ; marche 0,18 de haut et
  0,28 de profondeur ; voiture 4,5 × 1,8 × 1,5. Dans Fortnite les cotes sont plus généreuses (porte de 128 × 256 cm).
- Une échelle fausse casse les collisions, l'éclairage et la densité de texels : comparez `dimensions_cm` à votre
  référence à chaque envoi.

## Noms (conventions d'Unreal, comprises par UEFN)

| Type | Modèle | Exemple |
|---|---|---|
| Mesh statique (l'objet final) | `<Nom>` en ASCII, sans espace | `Caisse_bois` |
| Collision | `UCX_<nom du mesh>_NN` (`pop_collision` le fait) | `UCX_Caisse_bois_01` |
| Matériau | par rôle, en ASCII | `Bois_clair`, `Metal_peint` |
| Texture (si un jour POP les exporte) | `T_<Nom>_<suffixe>` : `_BC` couleur, `_N` normales, `_ORM` (R = occlusion, V = rugosité, B = métal) | `T_Caisse_ORM` |

Renommez après chaque duplication ou jonction : aucun suffixe `.001` ne doit rester (`pop_finaliser` renomme
l'objet final et son mesh).

## Pivot (origine)

- Props et pièces de décor : **centre de la base, au sol** (z min = 0), c'est ce que fait `pop_finaliser`.
- Pièce de kit modulaire : même pivot ; l'emprise suit la grille (voir `blender:decor`).
- Porte ou charnière qui doit tourner dans UEFN : le pivot à l'axe de rotation ; faites-en un asset à part.

## Propreté avant l'export

- Appliquez rotation et échelle de chaque mesh (`pop_finaliser` le fait pour l'objet final).
- **Aucun objet caché ni inutile** : un objet caché est exporté quand même ; supprimez les coupeurs de booléen, les
  repères et les objets d'aide (`bpy.data.objects.remove(o)`). POP n'exporte que les meshes (pas de caméra ni de
  lampe).
- Données orphelines : `bpy.data.orphans_purge(do_recursive=True)` si vous avez créé puis jeté beaucoup de meshes.
- Pas de chemin d'image ni de fichier externe : rien hors du dossier `TRAVAIL` n'est lisible.
