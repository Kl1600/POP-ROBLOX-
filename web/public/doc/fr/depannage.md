# Dépannage

Les problèmes les plus fréquents et leur solution. Une IA connectée peut aussi utiliser `forge_help` (diagnostic de POP Forge et d'UEFN) et `uefn_status`.

## POP Forge et UEFN

### Le relais est hors ligne
Le relais est hors ligne quand POP Forge n'est pas lancé, ou qu'UEFN ou son serveur MCP n'est pas démarré.
1. Vérifiez que POP Forge est ouvert sur le PC.
2. Dans UEFN : **Édition → Préférences de l'éditeur → Agentic Workflows → Model Context Protocol → Start Server**.
3. Toujours rien : **POP Forge → Réglages → Diagnostic**, et gardez le résultat.

### POP Forge dit que le relais est à mettre à jour
POP Forge se met à jour tout seul : fermez-le et rouvrez-le. Sinon, réinstallez-le depuis [pop-uefn.com/forge](https://pop-uefn.com/forge).

### Aucun projet UEFN relié
Dans POP Forge, onglet **Accueil**, cliquez sur **Relier** à côté de la map et choisissez le projet. Voir [Installer et relier POP Forge](/docs/fr/forge).

### Les scripts Python ou les outils UEFN sont refusés
Dans les paramètres du projet UEFN, activez **Enable Project Python Scripts** et **UEFN MCP Toolsets**, puis redémarrez UEFN. L'assistant de l'Accueil de POP Forge indique le réglage qui manque.

### Une erreur de compilation Verse indique une mauvaise ligne
Le compilateur d'UEFN compte les lignes et les colonnes **à partir de 0** : ajoutez 1 pour retrouver la ligne dans l'éditeur.

### Une suppression d'acteurs n'est pas annulable avec Ctrl+Z dans UEFN
C'est un comportement d'UEFN : une suppression faite par script n'entre pas dans son historique. POP garde une copie avant chaque suppression : annulez-la depuis l'historique de POP (ou `undo_action` pour une IA).

### Un agent ne répond plus
Un agent qui ne donne plus de nouvelles depuis plus de 30 minutes est signalé. Regardez sa dernière progression (`save_progress`), puis relancez-le ou libérez sa tâche pour qu'un autre la reprenne.

## Tâches

### Je ne peux pas commencer une tâche
Une tâche ne passe « En cours » que lorsque toutes les tâches dont elle dépend sont faites. Ouvrez-la : la section des dépendances montre ce qu'elle attend.

### Une tâche UEFN reste « En cours » alors qu'elle est finie
Une tâche UEFN se ferme par un **check-in Lore** dont la description commence par `#numéro`. Sans check-in, elle reste en cours.

## IA connectées

### Mon IA ne peut rien modifier
Son accès est en lecture seule. Dans **Paramètres → IA connectées**, reconnectez-la en choisissant **Peut modifier**.

### Mon IA ne trouve pas POP
Vérifiez l'adresse `https://pop-uefn.com/mcp`, puis refaites les 3 étapes de [Connecter une IA](/docs/fr/connecter-une-ia). Une clé API révoquée ne marche plus : créez-en une nouvelle.

### Une suppression demandée par l'IA ne se fait pas
Elle attend la validation d'un humain. Un admin du studio peut activer « Les IA peuvent supprimer seules » (la suppression reste journalisée et restaurable).

## Compte

### Mon compte est bloqué
Après 5 mots de passe faux, le compte est bloqué 15 minutes. Attendez, ou utilisez « Mot de passe oublié » sur la page de connexion.

### Déconnecter un appareil
**Paramètres → Appareils connectés** : déconnectez l'appareil inconnu (ou tous les autres), puis changez votre mot de passe.

## Rémunérer

### Pas d'estimation des revenus
Renseignez le code de l'île (Lancer et suivre → Discover). L'île doit être publique et visible dans Fortnite ; les chiffres sont mis à jour toutes les 3 heures.

### L'estimation ne correspond pas au versement d'Epic
C'est normal : c'est une estimation à partir des minutes jouées. Importez le vrai montant dans **Rémunérer → Import mensuel** : il remplace l'estimation, et les parts sont calculées sur le vrai montant uniquement.

## Toujours bloqué ?

Écrivez-nous sur le [Discord de POP](https://discord.gg/UVhrZKMUE) avec le résultat du diagnostic de POP Forge si le problème touche UEFN.
