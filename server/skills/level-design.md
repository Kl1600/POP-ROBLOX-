# Faire le level design d'une map Fortnite

Une map qui accroche se **compose** : un lieu lisible, un style tenu, des repères, de la vie. Poser des cubes puis des
props au hasard donne un blockout blanc ou un bric-à-brac. Cette méthode est obligatoire : chaque étape a son outil, et
**on ne passe pas à la suivante avant que la précédente soit faite**.

## L'ordre obligatoire

| # | Étape | Outil | Fini quand |
|---|---|---|---|
| 1 | **Brief de style** | `get_style_brief`, `set_style_brief`, `uefn_status` | l'expérience en une phrase, le thème, **un** kit Fortnite principal (`list_kits`, `search_assets`), 3 à 5 couleurs, l'ambiance, les interdits sont écrits avec votre humain ; **la question du terrain est posée tout de suite** s'il en faut un et qu'il manque (voir « Le sol ») |
| 2 | **Plan 2D** | `get_plan`, `edit_plan` | chaque zone a un nom, un **usage** (place, rue, jardin, bureau, salon…) et la bonne taille ; les repères sont marqués ; chemins, portes, escaliers, apparitions et objectifs sont dessinés |
| 3 | **Critique du plan** | `render_plan` (voir) | l'humain a regardé les images, vous avez corrigé, et **il a validé le plan dans POP Forge** (« Valider le plan ») |
| 4 | **Blockout depuis le plan** | `blockout_from_plan` | le blockout en couleurs suit le plan validé ; rien d'inventé hors du plan |
| 5 | **Conversion modulaire** | `list_kits`, `build_modular` | les murs, sols, plafonds, escaliers et immeubles sont de vraies pièces Fortnite du kit du brief ; plus de mesh plat là où une pièce existe |
| 5 bis | **Sol du terrain** | `get_answer`, `uefn_status` (champ `terrain`), `paint_terrain` | dehors, le sol raconte l'usage (gravier sur la place, terre sur les chemins, herbe au jardin) ; voir « Le sol » ci-dessous |
| 6 | **Habillage par zones** | `dress_zone` (une zone à la fois) | chaque zone a reçu ce que son usage implique ; voir la compétence `habillage` |
| 7 | **Audit** | `audit_level` | **conforme** : chaque zone a son kit, rien ne flotte, rien ne bloque, tout regarde dans le bon sens |
| 8 | **Captures et critique** | `capture_island` (voir) | la grille ci-dessous est passée, au plus 3 tours de correction |
| 9 | **Montrer à l'humain** | `send_message` (avec les captures), `save_progress` | l'humain a vu le résultat et dit ce qu'il veut changer |

Règles qui ne se discutent pas :
- **Plans d'abord.** Dessiner coûte des minutes ; reconstruire coûte des heures (Escape : 14 pièces ramenées à 7 en
  10 minutes de dessin, le même changement après construction aurait pris un après-midi).
- **Un blockout n'est jamais un résultat.** C'est une étape vers la conversion modulaire et l'habillage.
- **L'habillage se fait en dernier.** Habiller une zone qui bouge ensuite est le gaspillage le plus cher.
- **Ne déclarez jamais un level design fini sans `audit_level` conforme** et sans captures regardées.
- On ne construit jamais pendant que l'humain joue ; on n'envoie en session qu'une fois par lot (environ 2 minutes).

## Le sol : un terrain peint plutôt qu'une dalle répétée (question à l'étape 1, peinture à l'étape 5 bis)

Une seule dalle répétée sur toute une place fait faux. Dehors, le sol se peint sur un terrain (Landscape) :
`paint_terrain` donne à chaque zone du plan validé la couche de son usage, avec des chemins visibles, en une action
annulable. **Un terrain ne se crée pas par script** : seul votre humain peut le faire, et cela lui prend environ
5 minutes. **Demandez-le dès le brief**, pour qu'il le crée pendant que vous dessinez le plan et faites le blockout :
apprendre à l'étape du sol qu'il en faut un fait attendre tout le monde.

**À l'étape 1 (brief), avant le plan :**
1. Lisez `terrain` dans `uefn_status`. `present: true` (taille, couches) : rien à demander.
2. `present: false` et le brief prévoit de l'herbe, de la terre, des chemins naturels ou des zones extérieures (place,
   jardin, parc, rue, arène) : posez **tout de suite** la question avec `ask_user` : « Pour un sol naturel (herbe,
   terre, chemins), il faut un terrain que vous seul pouvez créer dans UEFN (environ 5 minutes, étapes dans l'aide de
   POP Forge « Créer un terrain »). Je continue le plan et le blockout pendant ce temps. » avec les réponses « Je crée
   le terrain » et « Sol en dalles du catalogue ». Envoyez-lui les étapes de `forge_help` (recherche « terrain ») dans
   un `send_message`. Notez le question_id dans `save_progress`.
3. **N'attendez pas** : continuez le plan, la critique, le blockout et la conversion modulaire.

**À l'étape 5 bis (sol du terrain) :**
4. Lisez la réponse (`get_answer`). Pas encore de réponse : c'est seulement maintenant que vous attendez (rappelez-la-lui
   par `send_message`), sans peindre ni poser de dalles extérieures ; travaillez les intérieurs en attendant.
5. « Je crée le terrain » : relisez `uefn_status` (terrain et couches présents ; s'il manque les couches, demandez-lui
   l'étape des couches de l'aide), puis `paint_terrain` avec `dry_run` (les surfaces par couche), puis pour de vrai, et
   regardez une capture d'en haut (`capture_island`). « Sol en dalles » : les sols des pièces du kit (`build_modular`),
   sans terrain.

## Composer : ce qui rend une map accrocheuse

1. **Un repère visible de loin par zone** (fontaine, statue, tour, grand arbre, enseigne) : le joueur s'oriente par lui.
   Marquez-le « repère » dans le plan.
2. **Des silhouettes et des hauteurs variées** : rien de plat sur une grande surface. Des étages, des marches, des
   auvents, des arbres hauts et des buissons bas ; une place a des bords plus hauts que son centre.
3. **Des groupes, pas des objets isolés** : un élément principal, 2 ou 3 secondaires, des petits détails autour
   (un banc, une jardinière et un réverbère ; une table, sa chaise et ce qui est posé dessus).
4. **Des lignes qui guident vers les objectifs** : chemins, rangées de lumières, alignements de props, couleurs vives.
5. **Des couleurs vives rares**, dans la palette du brief : elles attirent l'œil, donc vers ce qui compte.
6. **Un seul set principal** (le kit du brief), au plus un secondaire, **et rien hors du brief** ni dans ses interdits.
   Mélanger Sungold, ArtDeco et ville sans raison donne un bric-à-brac.
7. **Un objet par usage, qui dit à quoi sert la zone** : un comptoir dans une réception, des étals dans un marché, des
   bancs et une fontaine sur une place. C'est ce qui rend le lieu réel.
8. **De la vie** : particules d'ambiance (oiseaux, papillons, feuilles, poussières : `search_assets` catégorie
   particules), animaux, lumière. Les particules ne se voient qu'en jeu, pas sur les captures.
9. **Lumière** : un lustre n'éclaire presque rien ; éclairez par des panneaux et néons émissifs. Au-delà d'une intensité
   d'environ 5, la lueur vire au blanc sous Lumen.
10. **Une forme différente par zone ou par niveau** : le joueur repère tout de suite un modèle répété.

## La boucle de vérification (étape 8)

Deux captures par zone importante, avec `capture_island` et `voir: true` :
- **vue du joueur** : à 1,7 m du sol (`location` z = sol + 170), `rotation` [-5, lacet vers la zone, 0] ;
- **trois quarts de haut** : recul d'environ 1,4 fois la taille de la zone, `rotation` [-30, 45, 0].

Puis écrivez la grille, une ligne par critère, note de 0 à 2 :

| Critère | 2 | 1 | 0 |
|---|---|---|---|
| Lisibilité | on comprend à quoi sert chaque zone | il faut chercher | on ne sait pas où l'on est |
| Repères | un repère par zone, visible de loin | des repères cachés | aucun |
| Densité | habillé, en groupes, sans encombrer | trop vide ou trop plein par endroits | vide ou bric-à-brac |
| Cohérence de style | un set, la palette du brief | quelques intrus | mélange de sets |
| Chemins | on voit où aller ; rien ne bloque | un passage gêné | perdu ou bloqué |

Corrigez ce qui a moins de 2 (`dress_zone`, `update_actors`, `build_modular`), relancez `audit_level`, reprenez les
captures. **Trois tours au plus**, puis montrez le résultat à l'humain avec la grille et les captures, même s'il reste
des défauts : c'est lui qui juge le goût.

## À noter dans votre progression (`save_progress`)

À chaque étape : ce qui est fait, l'identifiant des actions (pour les annuler), le score de l'audit, et la grille du
dernier tour. Un autre agent doit pouvoir reprendre au bon endroit.
