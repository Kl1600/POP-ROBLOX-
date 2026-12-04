# Notation de la place de village (#844, 30/11/2026)

Dix variantes d'un même brief (place de village de 40 × 40 m, kit Sungold, immeubles HLOD_City), construites sur le vrai
UEFN (GrassCutter, à 720 m au sud de l'île) en changeant un seul réglage par rapport à A, puis notées par l'humain avec
la grille de la compétence level-design (0 à 2 par critère, note globale de 1 à 5). Page de notation (privée) :
https://claude.ai/artifact/NRKvLNkn8PDFPxt5uzKGuZ . Générateur : `cargo test variantes_a_noter -- --ignored`
(server/src/habillage.rs).

## Notes

| Variante | Réglage | Audit | Lisib. | Repères | Densité | Style | Chemins | Globale | Commentaire (résumé) |
|---|---|---|---|---|---|---|---|---|---|
| A | référence : Sungold strict, dalles Art déco, façades Sand, fontaine | 14/15 plantes | 1 | 1 | 0 | 1 | 1 | 3 | pots de fleurs à des endroits pas naturels |
| B | thème mélangé (dress_zone actuel) | conforme | 1 | 1 | 1 | 1 | 1 | 3 | où sont les chemins ? sol en marbre bizarre : herbe, terre, trottoir, goudron |
| C | densité faible | 28 props | 1 | 1 | 1 | 1 | 1 | 2 | très vide |
| D | densité forte | 13/15 plantes | 1 | 1 | 1 | 1 | 1 | 2 | densité sympa, mais pas de chemins naturels |
| E | sol trottoir | 14/15 plantes | 1 | 1 | 1 | 1 | 1 | 3 | toujours la même dalle, pas naturel ; orientation et placements pas réalistes |
| J | statue au lieu de fontaine | conforme | 1 | 1 | 1 | 1 | 1 | 3 | statue ou fontaine, peu importe ; trop « random » |
| F, G, H, I | sans sol, façades Brick, façades Deco, place ouverte | — | | | | | | | pas notées |

**Un audit conforme ne fait pas une bonne place** : B et J sont conformes et notées 3/5 ; la grille donne 1 partout.

## Enseignements

1. **Le sol** : jamais une seule matière ni une seule dalle répétée sur toute une zone. Le sol suit l'usage : pavés ou
   trottoir pour une place, goudron ou pavés pour une rue, herbe et terre pour un jardin ou un parc ; varier les dalles
   (rotation, variantes). Le marbre Art déco est un sol d'intérieur.
2. **Les chemins se voient** : un chemin du plan a son propre sol, des bordures et des réverbères réguliers. Un couloir
   vide de props sur le même sol ne se lit pas comme un chemin.
3. **Chaque prop a une raison d'être là** (placement relationnel) : bancs face au repère ou le long d'une allée ; pots
   qui encadrent une entrée, le bout d'un banc ou longent une façade ; réverbères le long des chemins, à pas régulier ;
   arbres dans l'herbe ou dans un bac ; poubelle près d'un banc. Remplir des emplacements le long des bords donne du
   « random ».
4. **Densité** : celle de D (forte) plaît si elle est structurée ; C (faible) est trop vide.
5. **Le repère** : fontaine ou statue, peu importe.

## Ce qui manque pour appliquer ces enseignements

- Le catalogue n'a ni herbe, ni terre, ni goudron, ni pavés vérifiés : les trouver avec `catalog_scan` et les valider.
- `dress_zone` place par emplacements le long des bords ; il faut des ancres (repère, chemins, façades, entrées, bancs).
- L'audit ne mesure ni la variété du sol, ni les chemins visibles, ni les relations entre props.
