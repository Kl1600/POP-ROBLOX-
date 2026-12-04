# POP Roblox : règles pour l'agent

Lisez d'abord **BRIEF.md** en entier : c'est la mission et ses règles.

## Règle n° 1 (absolue)
- **Ne touchez jamais à POP Forge.** Ne clonez pas, n'ajoutez pas, n'ouvrez pas le dépôt `Kl1600/SaaS-POP-UEFN`,
  même en lecture : pas de `add_repo`, pas de `gh` ni d'API GitHub sur ce dépôt, pas d'issue, pas de commentaire.
  Tout le code utile est **déjà copié ici** (copie de POP Forge au commit `1641b131`, sans historique).
- Ne contactez aucun serveur de POP (pop-uefn.com, son serveur, son Discord) et n'utilisez aucun secret de POP.
- Sur le PC de Kl1600, POP Roblox ne doit jamais écraser ni modifier POP Forge installé : autre identifiant
  d'application, autre dossier de données, autres ports (voir BRIEF.md §6, étape 1).
- `KB/AGENTS-POP-FORGE-origine.md`, `tools/task.py` et les hooks viennent de POP Forge : ce ne sont **pas** les règles
  de ce dépôt. Ne lancez pas `tools/task.py`.

## Travail
- Une branche et une PR par étape du BRIEF ; petits commits en français ; pas de secret dans un fichier ou un commit.
- Avant de dire « fini » : compilation et tests lancés vous-même, et pour chaque critère le genre de preuve
  (compilé, testé en local, testé avec le vrai Roblox Studio, lecture du code seulement).
- Réponses à Kl1600 : très courtes, en français, en listes simples.
