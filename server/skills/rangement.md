# Ranger le niveau

1. Un dossier par type ou par zone : `Appareils/Bouton`, `Zones/Base_Rouge`, `Decor`.
2. Des noms qui disent le rôle : `Minuteur_Manche`, `Spawn_Bleu_2`, pas `Button2`.
3. Pour beaucoup d'acteurs, proposez plutôt « Ranger le niveau » à l'humain (Organiseur de POP) : une seule action, annulable d'un coup.
4. Ne renommez pas un acteur utilisé par un réglage `@editable` sans vérifier ensuite avec `check_level`.
5. Les acteurs verrouillés dans Lore par un autre membre restent tels quels.
6. **Toujours par lot** : pour modifier, dupliquer ou supprimer plusieurs acteurs (ex. toutes les herbes d'une zone),
   trouvez-les d'abord avec `list_actors` (filtre `query`), puis faites **un seul** appel avec tous les `ids` :
   `update_actors` pour les modifier, `delete_actors` pour les supprimer (jamais `update_actors` pour supprimer).
   Un appel par acteur est très lent dans UEFN et, pour une suppression, demande une validation humaine par acteur ;
   en un seul appel, l'humain valide tout le lot d'un coup.
