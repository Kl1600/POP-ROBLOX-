# Connecter une IA

Votre IA (Claude, ChatGPT, Codex, Gemini, Cursor, VS Code…) se connecte à POP par le protocole **MCP**. Une fois connectée, elle lit et modifie les tâches, les pages, les tableaux et, avec POP Forge, le vrai projet UEFN.

> L'IA de POP (Léo, le moteur de planification) reste locale et gratuite. Une IA externe est **votre** IA, que vous choisissez de connecter : rien dans POP n'en dépend.

## L'adresse à utiliser

```
https://pop-uefn.com/mcp
```

Une seule adresse pour toutes les IA (MCP en HTTP, avec repli SSE pour les anciens clients).

## Connexion en 3 étapes (recommandé)

1. Dans POP : **Paramètres → IA connectées**, puis choisissez votre IA.
2. Ajoutez l'adresse de POP dans votre IA comme connecteur ou serveur MCP (pour Cursor et VS Code, un bouton l'installe en un clic).
3. Une page POP s'ouvre : choisissez **Peut modifier** ou **Lecture seule**, puis **Autoriser**.

Aucune clé à copier. La liste des IA connectées (Paramètres → IA connectées) permet de révoquer une IA à tout moment.

## Avec une clé API (IA sans connexion automatique)

Pour une IA qui ne propose pas de se connecter elle-même, créez une clé dans **Paramètres → IA connectées** et donnez-la dans l'en-tête `Authorization: Bearer <clé>`. Exemple pour Cursor (`~/.cursor/mcp.json`) :

```json
{
  "mcpServers": {
    "pop": {
      "url": "https://pop-uefn.com/mcp",
      "headers": { "Authorization": "Bearer VOTRE_CLÉ" }
    }
  }
}
```

> Ne mettez jamais une clé dans un fichier partagé, une issue ou un dépôt Git.

## Lecture seule ou modifications

- **Lecture seule** : l'IA lit tout mais ne change rien.
- **Peut modifier** : l'IA crée et met à jour les tâches, les pages, les tableaux et pilote UEFN. Chaque action est notée « IA » dans l'historique et peut être annulée. Une suppression demandée par une IA attend la validation d'un humain, sauf si un admin du studio a activé « Les IA peuvent supprimer seules ».

## Premier test

Demandez à votre IA :

> « Liste mes maps avec list_maps, choisis la map de travail avec use_map, puis prends la tâche suivante avec next_task et dis-moi ce qu'il faut faire. »

Si l'IA doit travailler dans UEFN, POP Forge doit être ouvert sur le PC (voir [POP Forge](/docs/fr/forge)). La méthode complète pour l'IA est dans le [Guide pour les IA](/docs/fr/guide-ia).
