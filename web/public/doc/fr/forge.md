# Installer et relier POP Forge

POP Forge est l'application de bureau de POP. Elle contient le **relais** qui relie le site POP au projet UEFN ouvert sur votre PC : vos IA voient alors le vrai niveau (acteurs, appareils, Verse) et peuvent le modifier, avec chaque action journalisée et annulable.

> POP Forge est gratuit pour une map ; l'abonnement Forge Pro donne les maps illimitées. UEFN n'existe que sur Windows : POP Forge s'installe sur le PC Windows où UEFN est ouvert. Le site sert au compte, à l'abonnement et à sa résiliation, au téléchargement de POP Forge et à cette documentation.

## Pourquoi un relais ?

Le serveur MCP d'UEFN n'écoute que sur votre PC (`http://127.0.0.1:8000/mcp`) et refuse les demandes venant d'un site en ligne. Le site POP ne peut donc pas parler directement à UEFN : POP Forge fait le lien depuis votre PC.

## Installer

1. Téléchargez POP Forge depuis [pop-uefn.com/forge](https://pop-uefn.com/forge) (ou « Installer Forge » en bas de la barre latérale de POP).
2. Installez-le, ouvrez-le et connectez-vous avec votre compte POP.
3. POP Forge se met à jour tout seul quand une nouvelle version sort.

## Préparer UEFN

Dans UEFN, une fois le projet ouvert :

1. Dans les paramètres du projet, activez **UEFN MCP Toolsets** et **Enable Project Python Scripts**, puis redémarrez UEFN.
2. **Édition → Préférences de l'éditeur → Agentic Workflows → Model Context Protocol → Start Server**. Le démarrage automatique du serveur est actif par défaut ; s'il a été désactivé, POP Forge propose de le réactiver.

L'assistant de l'Accueil de POP Forge vérifie chacun de ces points et dit quoi faire.

## Relier une map à son projet UEFN

1. Dans POP Forge, onglet **Accueil** : chaque map du site a son bouton **Relier**.
2. POP Forge propose le projet ouvert dans UEFN et ceux trouvés dans Documents ; « Parcourir… » pour un autre dossier.
3. Une map n'est reliée qu'à un projet à la fois.

Laissez POP Forge ouvert pendant que vous ou vos IA travaillez : le badge en haut passe à **Relais en ligne**.

## Diagnostic

**POP Forge → Réglages → Diagnostic** vérifie le relais, UEFN, son serveur MCP et le projet relié. Gardez le résultat pour l'envoyer au support si besoin. Une IA connectée peut obtenir le même diagnostic avec l'outil `forge_help`.

## Ouvrir une tâche dans POP Forge

Dans le détail d'une tâche, **Ouvrir dans Forge** ouvre directement la map (et la tâche) dans l'application. Si rien ne s'ouvre, POP Forge n'est peut-être pas installé sur ce PC.
