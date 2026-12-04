# Faire un blockout lisible

Un blockout sert à **se projeter et à jouer tôt** : en un coup d'œil, l'humain voit où l'on marche, où l'on se cache,
par où l'on passe, où sont les équipes et les objectifs. **Ce n'est jamais un résultat** : c'est l'étape 4 de la
compétence `level-design`, entre le plan validé et la conversion en vraies pièces Fortnite (`build_modular`), puis
l'habillage (`dress_zone`). Un blockout tout blanc ne montre rien : **chaque bloc a une couleur qui dit son rôle**.

## Partir du plan validé

- Le blockout se construit **d'après le plan 2D que l'humain a validé** dans POP Forge : `blockout_from_plan` le pose d'un
  coup (une dalle par zone, colorée selon son usage, les murs, les chemins, les repères, les apparitions, les
  objectifs). Il refuse un plan non validé : montrez d'abord `render_plan` à votre humain.
- Ce qui manque au plan s'ajoute **dans le plan** (`edit_plan`), puis on le refait valider : pas de bloc inventé à
  côté du plan.
- Les blocs posés à la main (`place_mesh` avec `color`) servent aux retouches : une couverture, une rampe, un muret.
- Dès que la forme est validée en jeu, **convertissez** : `build_modular` remplace murs, sols, escaliers et immeubles
  par les pièces du kit du brief (le blockout est masqué, pas supprimé). Pas de mesh plat là où une pièce Fortnite
  existe.

## La palette de POP

Posez chaque bloc avec `place_mesh` et `color` : le nom du rôle (de préférence) ou un code `#RRGGBB`.
Le relais crée une fois par couleur un matériau uni `MI_Blockout_<rôle>` dans `/<projet>/POP/Blockout`, réutilisé ensuite.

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
| `interactif` | rose `#E36FA5` | appareils, boutons, butin, tout ce qu'on utilise |
| `interdit` | noir `#141414` | hors limites, murs invisibles, zone non jouable |

Règles :
1. **Un rôle = une couleur, partout dans la map.** Pas de couleur « parce que c'est joli » : si un bloc n'a pas de
   rôle clair, c'est `sol` ou `mur`.
2. Les couleurs vives (`objectif`, `danger`, `interactif`, équipes) restent **rares** : elles attirent l'œil. Le gros
   du volume est gris (`sol`, `mur`).
3. Plus de deux équipes : `equipe-a`, `equipe-b`, puis des codes `#RRGGBB` bien distincts (ex. `#2E9E44`, `#E0A21B`),
   notés dans la description de la tâche.
4. Un code `#RRGGBB` hors palette se justifie dans votre note (`save_progress`), sinon utilisez un rôle.
5. Évitez les couleurs très claires (proches du blanc) : sous le soleil de Fortnite elles ressortent blanches et se
   confondent avec un bloc sans couleur.

## Les mesures de Fortnite

- Case de construction : **5,12 m × 5,12 m** (512 cm). Calez les blocs sur cette grille : chemins de 1 ou 2 cases de
  large, pièces de 2 × 2 cases ou plus.
- Hauteur d'un étage (un mur de construction) : **3,84 m** (384 cm).
- Joueur : environ **1,9 m** de haut. Une couverture de 1,2 à 1,5 m cache un joueur accroupi ; à 2 m et plus elle
  cache un joueur debout.
- Formes de base : 1 m de côté, **pivot au centre**. Un cube de 4 m de haut posé au sol : `scale [x, y, 4]`,
  `location [x, y, 200]` (la moitié de la hauteur). Un sol : `shape plan` ou un cube aplati `scale [x, y, 0.2]`.

## La méthode

1. **Lisez le brief et le plan validé** (`get_style_brief`, `get_plan`) ; s'il n'est pas validé, arrêtez-vous et
   montrez-le (`render_plan`) à votre humain.
2. **`blockout_from_plan`** : sols, masses, chemins, repères et points de jeu, d'un coup, annulable.
3. **Retouches** à la main (`place_mesh` avec `color`) : couvertures le long des chemins (jamais plus de 2 ou 3 cases à
   découvert sur un axe de tir), hauteurs accessibles (`plateforme`), limites (`interdit`).
4. **Circulation** : vérifiez qu'on peut aller de chaque apparition à chaque objectif ; les escaliers montent d'un
   nombre entier de pièces de 3,84 m.
5. **Vérifiez** avec `capture_island` (voir) et jouez une session si possible ; corrigez le plan, pas seulement les
   blocs.
6. **Convertissez** avec `build_modular`, puis passez à l'habillage (compétence `habillage`) et à `audit_level`.
7. Notez ce qui est posé et ce qui reste (`save_progress`).

## Ranger

- Un dossier par étape : `Blockout/Sol`, `Blockout/Masses`, `Blockout/Chemins`, `Blockout/Couvertures`,
  `Blockout/Gameplay`.
- Des noms qui disent le rôle et l'endroit : `Mur_Nord_Base_A`, `Couverture_Pont_2`, pas `Cube7`.
- Chaque pose est journalisée et annulable ; les matériaux de `/<projet>/POP/Blockout` sont partagés et restent après
  une annulation.
