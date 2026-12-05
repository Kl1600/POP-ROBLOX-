# Vendre avec MarketplaceService : passes et produits de développeur

Source : create.roblox.com/docs (Passes ; Developer Products ; MarketplaceService ; Securing the client-server
boundary), vérifié le 05/12/2026.

Créer un pass ou un produit, fixer son prix et publier le jeu se fait dans le Creator Hub, par l'humain : un agent ne
crée ni ne met en vente rien. Il écrit le code avec les identifiants que l'humain lui donne.

1. **Pass** (achat unique : zone réservée, bonus permanent) :
   - Proposer l'achat côté client : `MarketplaceService:PromptGamePassPurchase(player, passId)`, seulement si le joueur
     ne l'a pas déjà.
   - Vérifier la possession **sur le serveur**, dans `pcall` :
     ```lua
     local ok, possede = pcall(function()
     	return MarketplaceService:UserOwnsGamePassAsync(player.UserId, PASS_ID)
     end)
     if not ok then warn("Vérification du pass impossible :", possede) return end
     ```
   - `UserOwnsGamePassAsync` rend `true` pendant un essai gratuit : bien pour un accès temporaire. Pour un don
     **permanent** (objet, monnaie, données sauvegardées), vérifiez `GetPassOwnershipAsync` et son champ `Owned`.
   - `PromptGamePassPurchaseFinished` (serveur) ne suffit pas seul pour un don permanent : il dit « réussi » aussi
     pendant un essai gratuit.
   - Ne gardez pas la possession en cache toute la session et ne sauvegardez pas l'avantage d'un pass : appliquez-le
     à l'exécution (à l'arrivée du joueur, `Players.PlayerAdded`).
2. **Produit de développeur** (achetable plusieurs fois : monnaie, potions) :
   - Proposer l'achat : `MarketplaceService:PromptProductPurchase(player, produitId)`.
   - Donner l'objet **seulement** dans le rappel de reçu, dans un `Script` de `ServerScriptService` :
     `MarketplaceService.ProcessReceipt`, défini **une seule fois**, par un seul script serveur
     (`BindReceiptHandler` est l'alternative plus récente).
   - Rendre `Enum.ProductPurchaseDecision.PurchaseGranted` seulement après avoir donné **et sauvegardé** ; sinon
     `NotProcessedYet` : Roblox redonnera le reçu plus tard (au prochain passage du joueur).
   - Un même reçu peut revenir : notez son `PurchaseId` (dans un data store, avec `UpdateAsync`) pour ne jamais donner
     deux fois.
   - N'utilisez **jamais** `PromptProductPurchaseFinished` pour donner un achat : il ne prouve rien.
3. **Tout se décide sur le serveur** : un client qui dit « j'ai payé » ne prouve rien (voir `client-serveur`).
4. **Tester dans Studio** : les essais gratuits de pass durent une heure dans un test Studio. Ne promettez rien d'autre
   sur les achats de test sans l'avoir vérifié dans la doc ou avec l'humain.
5. **Règles de Roblox** : les objets aléatoires payants doivent afficher la probabilité de chaque résultat avant
   l'achat, et chaque résultat doit apporter quelque chose ; les jeux d'argent (même simulés) sont interdits ; voir
   `regles-roblox`.
