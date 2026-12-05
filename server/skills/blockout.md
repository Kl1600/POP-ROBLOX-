# Faire un blockout lisible, en couleurs

Un blockout sert à **se projeter et à jouer tôt** : en un coup d'œil, l'humain voit où l'on marche, où l'on se cache,
par où l'on passe, où sont les équipes et les objectifs. **Ce n'est jamais un résultat** : il vient après le plan 2D
validé et avant les vrais modèles. Un blockout tout gris ne montre rien : **chaque bloc a une couleur qui dit son rôle**.

## Partir du plan validé

- Le blockout se construit **d'après le plan 2D que l'humain a validé** dans POP Roblox (`get_plan`). S'il n'est pas
  validé, montrez-le d'abord (`render_plan`) et attendez.
- Ce qui manque au plan s'ajoute **dans le plan** (`edit_plan`), puis on le refait valider : pas de bloc inventé à
  côté du plan.

## La palette de POP

Chaque bloc prend sa couleur d'après son rôle (`color` : le nom du rôle de préférence, ou un code `#RRGGBB`).

| Rôle (`color`) | Couleur | Pour |
|---|---|---|
| `sol` | gris `#70767F` | terrain jouable, dalles, toits praticables |
| `mur` | gris foncé `#454B55` | murs, falaises, masses qu'on ne traverse pas |
| `couverture` | brun `#8A5A33` | abris à mi-hauteur, caisses, murets : où l'on se cache |
| `chemin` | sable `#C2A878` | chemins principaux, couloirs, lignes de circulation |
| `plateforme` | vert d'eau `#3FA796` | hauteurs accessibles, rampes, escaliers, ponts |
| `eau` | cyan `#5BC0DE` | eau, rivière, zone à traverser à la nage |
| `vegetation` | vert `#5E9E4A` | arbres, buissons, haies prévus plus tard |
| `equipe-a` | bleu `#2457C5` | base, apparition et zone de l'équipe A |
| `equipe-b` | rouge `#C8322A` | base, apparition et zone de l'équipe B |
| `objectif` | orange `#E0600E` | point à capturer, coffre clé, zone de victoire |
| `danger` | jaune `#F2D200` | vide, lave, zone qui tue ou blesse |
| `interactif` | rose `#E36FA5` | boutons, butin, tout ce qu'on utilise |
| `interdit` | noir `#141414` | hors limites, murs invisibles, zone non jouable |

Règles :
1. **Un rôle = une couleur, partout dans la place.** Si un bloc n'a pas de rôle clair, c'est `sol` ou `mur`.
2. Les couleurs vives (`objectif`, `danger`, `interactif`, équipes) restent **rares** : le gros du volume est gris.
3. Plus de deux équipes : `equipe-a`, `equipe-b`, puis des codes `#RRGGBB` bien distincts, notés dans la tâche.
4. Un code `#RRGGBB` hors palette se justifie dans votre note (`save_progress`), sinon utilisez un rôle.
5. Évitez les couleurs très claires : sous une lumière forte, elles se confondent avec un bloc sans couleur.

## Dans Roblox

- Un bloc de blockout est une `Part` (`Size`, `Position` ou `CFrame`, `Color`, `Material` `SmoothPlastic`) avec
  **`Anchored = true`** : sinon la physique la fait tomber ou bouger.
- Unité : le **stud** ; Roblox donne 1 stud = 28 cm. Pour les outils de POP, prenez l'unité indiquée dans la
  description de l'outil.
- Rangez les blocs dans des `Model` ou `Folder` du `Workspace` : `Blockout/Sol`, `Blockout/Masses`,
  `Blockout/Chemins`, `Blockout/Couvertures`, `Blockout/Gameplay`.
- Des noms qui disent le rôle et l'endroit : `Mur_Nord_Base_A`, `Couverture_Pont_2`, pas `Part7`.

## La méthode

1. **Lisez le brief et le plan validé** (`get_style_brief`, `get_plan`).
2. **Posez** les sols, masses, chemins, repères et points de jeu du plan, chacun avec sa couleur.
3. **Retouchez** : couvertures le long des chemins (jamais de longue ligne à découvert), hauteurs accessibles
   (`plateforme`), limites (`interdit`).
4. **Circulation** : vérifiez qu'on peut aller de chaque apparition à chaque objectif, en test de jeu (compétence
   `test-studio`).
5. **Corrigez le plan**, pas seulement les blocs, puis notez ce qui est posé et ce qui reste (`save_progress`).
