# Style cartoon (toon, NPR) pour Roblox

> Adapté de EL4CTEO/blender-skills (MIT), compétence `blender-stylized-npr` (toon_setup.py) ; licence :
> `LICENSE-blender-skills.md` (© 2026 EL4CTEO). Exemple vérifié : `blender:champignon_toon` (fonction
> `pop_contour`).

## Ce qui passe jusqu'à Roblox

L'ombrage toon de Blender (bandes de lumière en nœuds, Shader to RGB, Line Art, Freestyle, Grease Pencil) **ne
s'exporte pas** : il ne sert qu'aux rendus de Blender. Ce qui passe dans le FBX :

- **les couleurs plates** (`pop_materiau`), choisies pour le style ;
- **le contour en coque inversée** : de la vraie géométrie, donc exportée ;
- **la forme** : silhouettes simples et exagérées, biseaux larges, peu de détails.

L'éclairage en bandes se refait dans Roblox Studio (Lighting), réglé sur le même soleil.

## Couleurs

- Saturées, peu nombreuses (3 au plus par asset), rugosité moyenne à forte (0,6 à 0,8), métal 0 sauf métal nu.
- Les ombres d'un style cartoon sont **teintées** (bleu froid), jamais grises ni noires : une ombre grise
  fait sale. Dans un asset, une zone d'ombre « peinte » se fait avec une teinte plus froide et plus sombre, pas en
  assombrissant vers le gris.
- Formes lisses : `lissage=60` dans `pop_finaliser` ; formes facettées (low poly) : `lissage=None`.

## Contour en coque inversée (`pop_contour`)

- Modificateur Solidify **vers l'extérieur** (`offset=1`), **normales retournées**, faces du contour sur un matériau
  à part (`material_offset`), sans bord (`use_rim=False`). Seules les faces de la coque situées derrière l'objet se
  voient : elles dessinent le contour.
- Épaisseur : 0,5 à 1,5 % de la taille de l'objet (8 mm sur un champignon de 90 cm ; 2 à 6 mm pour un personnage
  de 1,75 m). Appliquez l'échelle avant (l'épaisseur est dans l'espace de l'objet).
- Dans Roblox, la MeshPart du contour doit garder `DoubleSided` désactivé : sinon elle cache l'objet.
  Non vérifié sur le vrai Roblox : regardez le résultat avec l'humain.
- Dans l'aperçu de POP (Cycles), le matériau du contour est transparent vu de face et pour les rayons qui ne
  viennent pas de la caméra ; sinon la coque fait de l'ombre à l'objet et tout sort noir.
- Coût : la coque **double les triangles** de chaque pièce qui l'a. Mettez-la sur les grandes formes, pas sur les
  petits détails, et vérifiez le budget.
- Limites : pas de trait aux intersections ni aux plis intérieurs ; une arête dure ouvre la coque. Fusionnez les
  sommets (`pop_nettoyer`) avant le Solidify.

## Pièges

- Bloom et occlusion ambiante combattent le rendu plat : c'est un réglage de Lighting dans Studio, pas du mesh.
- L'aperçu de POP passe par la transformation de vue par défaut de Blender (AgX), qui ternit un peu les couleurs
  plates : comparez avec le code couleur, pas seulement avec l'image.
