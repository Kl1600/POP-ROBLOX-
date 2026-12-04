# Banc d'essai level design (#820)

Un même brief, construit **avant** et **après** le chantier level design (#815 à #820), sur le vrai UEFN (projet
GrassCutter, UEFN 43.12, le 30/11/2026), à 600 m au sud de l'île, puis retiré. Mêmes angles de caméra.

**Brief** : « une petite place de village ensoleillée, où l'on se retrouve autour d'une fontaine » ; village
méditerranéen ; kit principal **Sungold**, secondaire **HLOD_City** ; palette `#F2E6D0`, `#C8643C`, `#5E9E4A`.
**Plan** : une zone d'usage `place` de 40,96 × 40,96 m (8 × 8 cases), deux rues en croix de 3 m (Grand-rue, rue de
l'église), une rangée d'immeubles au nord (15,4 m) et à l'est (11,55 m).

## Avant : blockout et dispersion au hasard

Ce que faisaient les IA avant le chantier : des cubes blancs (sol, deux blocs d'immeubles), puis 30 props mélangés
dispersés au hasard dans un cercle de 18 m (flamants, bananiers, bancs, bennes, barrières, buissons, jarres), comme
`scatter_props`.

| Vue de haut | Vue du joueur (1,70 m) |
|---|---|
| ![avant, vue de haut](avant-haut.jpg) | ![avant, vue du joueur](avant-joueur.jpg) |

## Après : plan, kit modulaire, habillage par zones, audit

Le sol en dalles du kit (`build_modular`, 64 pièces), les deux rangées d'immeubles en façades HLOD_City (style Sand),
puis `dress_zone` sur la place avec le thème du brief (52 props : fontaine au centre, bancs, jardinières, réverbères,
braseros, mobilier urbain, en groupes le long des bords et en îlots), rien sur les rues.

| Vue de haut | Vue du joueur (1,70 m) |
|---|---|
| ![après, vue de haut](apres-haut.jpg) | ![après, vue du joueur](apres-joueur.jpg) |

## Mesures

| | Avant | Après |
|---|---|---|
| Acteurs posés | 33 | 144 |
| Temps de pose (un seul script) | 0,41 s | 0,68 s |
| Calcul (plan, kits, habillage) | — | instantané (tests du serveur) |
| **Audit (`audit_level`)** | **0 / 1 zone conforme** | **1 / 1 zone conforme** |
| Manques du kit « place » | repère 0/1, bancs 4/14, plantes 5/15, lumières 0/11 | aucun |
| Constats | 6 props sur une rue | aucun |

L'audit a tourné sur les fiches des acteurs **réellement posés** dans UEFN (bornes rendues par UEFN), avec le
catalogue de la graine.

## Ce que le banc a appris (corrigé dans #820)

- Une lumière suspendue (`BP_SunGold_HangingBrazier_A`) posée par son pivot au sol pend **sous** la place :
  `dress_zone` ne pose plus de lumières suspendues au sol.
- Le brasero ailé de Sungold fait 10 m d'envergure alors que le catalogue ne connaissait que son corps : retiré de
  l'habillage automatique (catégorie vide dans la graine).
- L'audit mesure une lumière « pivot » par la taille de son corps, depuis son pivot (méthode d'Escape).
- Une grande place ne tient pas tout son kit contre ses bords : `dress_zone` pose le reste en îlots sur la grille du
  centre (grille de 5 m dehors) ; densité des plantes d'une place : une pour 110 m².

## Rejouer le banc

```
cd server && POP_BANC=<dossier> cargo test banc_d_essai_place_de_village -- --ignored --nocapture
cd link && POP_KIT=<dossier>/apres.json POP_CAPTURE=… POP_VUE="-2500,-64500,3500,-29,45" \
  POP_CAPTURE2=… POP_VUE2="300,-61700,170,-3,44" POP_FICHES=<dossier>/fiches_apres.json \
  cargo test kit_vrai_uefn -- --ignored --nocapture
cd server && POP_PLAN_BANC=<dossier>/plan.json POP_FICHES=<dossier>/fiches_apres.json cargo test audit_du_banc -- --ignored --nocapture
```

## Pas encore fait

Le critère 2 de #820 : **une IA connectée par Forge**, avec seulement ce brief et les compétences `level-design` et
`habillage`, refait la place de bout en bout (journal des actions à l'appui). Il demande que le serveur de production
ait les outils de #816 à #819 (déploiement) et que Forge soit en 0.3.66 sur le PC de l'humain.
