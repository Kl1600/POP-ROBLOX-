# Habiller une map

L'habillage rend un lieu crédible : les objets disent au joueur à quoi servait l'endroit. Il vient **en dernier** dans
la méthode `level-design`, après le plan validé, le blockout et la conversion modulaire. Jamais de props au hasard :
`scatter_props` ne sert qu'à la végétation et aux détails de sol (herbe, cailloux).

## La méthode

1. **Relisez le brief** (`get_style_brief`) : son kit principal fixe le thème des props, ses interdits sont absolus.
2. **Vérifiez l'usage de chaque zone** dans le plan (`get_plan`) : place, rue, jardin, parc, arène, base, point de vue,
   chemin, ou une pièce (bureau, sécurité, contrôle, réserve, labo, galerie, salon, couloir, trésor, serre, banque).
   Une zone sans usage n'a pas de kit : donnez-lui en un avec `edit_plan`.
3. **Habillez à la main ce qui fait le caractère** de la zone (le repère, l'objet qui dit son usage : un comptoir,
   une fontaine, un étal), avec des props du catalogue (`search_assets`, thème du brief).
4. **Comblez avec `dress_zone`**, une zone à la fois : d'abord avec `dry_run: true` pour voir ce qu'il posera, puis
   pour de bon. Il compte ce que la zone a déjà : ce que vous avez posé à la main n'est pas doublé. Une zone complète
   ne reçoit rien.
5. **Validez les props neufs** : si vous avez choisi des props « inconnu » du catalogue, demandez à votre humain la
   permission de lancer `catalog_validate` (un envoi en session) : un seul prop refusé par Epic bloque tout l'envoi.
6. **Lancez `audit_level`** et corrigez chaque constat avec la correction qu'il donne (position, lacet), puis
   relancez jusqu'à ce que l'audit soit conforme.
7. **Captures et grille** : voir la boucle de vérification de la compétence `level-design`.

## Les règles de pose (celles de `dress_zone` et de l'audit)

- **Contre un bord, face à la zone** : bancs, armoires, étagères, plantes, poubelles. Ce qui a un devant regarde la
  zone, jamais un mur (l'audit le vérifie à 1,5 m devant le prop).
- **Au mur, à hauteur des yeux** (1,60 m) : cadres, tableaux, horloges, appliques ; jamais au-dessus d'une porte ou
  d'une fenêtre, à moins de 1,6 m d'un mur.
- **Une table a quelque chose dessus et une chaise en face**, à moins de 1,6 m, tournée vers elle. Un petit objet de
  table ne se pose jamais par terre.
- **En groupes** : un élément principal, 2 ou 3 secondaires, des petits détails autour, avec de l'espace entre les
  groupes.
- **Au centre** : le repère, une grande statue ou un grand arbre ; une grille dans les grandes zones ; un tapis là où
  l'on passe (il va sous les meubles).
- **Jamais** dans une porte, sur un escalier, un chemin, une apparition, un objectif, dans un mur ou dans un bâtiment.
- **Rien ne flotte** : la base d'un prop est sur le sol ou sur un meuble, sauf s'il est accroché.
- **Les plantes décoratives se traversent** (`dress_zone` les pose sans collision) : sinon elles arrêtent les tirs.
- **Échelle** : un même prop à l'échelle 1 peut paraître ridicule dans une grande salle ; préférez un prop à la bonne
  taille (`max_size` de `search_assets`).

## Densité : ce que demande un kit

Les kits viennent d'Escape (pièces) et de POP (extérieur) ; `dress_zone` les applique, `audit_level` les compte.
Exemples :

| Usage | Ce qu'il demande |
|---|---|
| bureau | 1 table, 1 chaise, 3 objets de table ou consoles, 3 décorations murales, 2 plantes, 2 rangements, 1 lumière, 1 tapis |
| salon | 4 sièges, 2 plantes, 1 tapis, 1 lumière |
| galerie | 1 objet d'exposition par 70 m², des sièges, des cadres, des plantes, des lumières |
| place | 1 repère, 1 banc par 120 m², 1 plante par 90 m², 1 réverbère par 150 m², du mobilier urbain |
| rue | 1 réverbère par 70 m², du mobilier urbain, quelques véhicules, des plantes |
| jardin | des arbres, beaucoup de plantes basses, quelques bancs, 1 repère |

Retour de l'humain sur Escape : « beaucoup plus de props, plus organique, plus vivant ». Visez la densité du kit, pas
moins ; puis chaque zone a sa lumière et ses plantes, et un tapis là où l'on passe.

## Ce qui s'est mal passé sur Escape (à ne pas refaire)

- Des props dans des portes et dans des murs ; un palmier sur le seul escalier qui montait (un étage coupé du reste).
- Des chaises à 2 m de leur bureau ; des crânes à 1,4 m de haut (une variable réutilisée).
- Des lampes de table alignées en rangées au sol, parce que le catalogue ne disait pas ce que c'était.
- Des casiers, vitrines et tableaux blancs posés à l'envers, face au mur.
- Des plantes de jungle qui arrêtaient les tirs.

L'audit trouve tout cela : **lancez-le avant de dire que c'est fini.**
