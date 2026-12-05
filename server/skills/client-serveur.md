# Client et serveur : RemoteEvents, RemoteFunctions et sécurité

Source : create.roblox.com/docs (Remote events and callbacks ; Securing the client-server boundary ; Text filtering),
vérifié le 05/12/2026.

**Règle d'or : ne jamais faire confiance au client.** Tout ce qu'un client envoie doit être vérifié par le serveur
avant d'être utilisé. Un tricheur peut appeler n'importe quel RemoteEvent avec n'importe quelles valeurs.

1. **Qui parle à qui** :
   | Sens | Envoi | Réception |
   |---|---|---|
   | client → serveur | `RemoteEvent:FireServer(args)` | `RemoteEvent.OnServerEvent:Connect(function(player, args) … end)` |
   | serveur → un client | `RemoteEvent:FireClient(player, args)` | `RemoteEvent.OnClientEvent:Connect(function(args) … end)` |
   | serveur → tous | `RemoteEvent:FireAllClients(args)` | `RemoteEvent.OnClientEvent:Connect(function(args) … end)` |
   | client → serveur → client | `local r = RemoteFunction:InvokeServer(args)` | `RemoteFunction.OnServerInvoke = function(player, args) … end` |
   - Côté serveur, le premier paramètre est **toujours** le `Player` qui envoie (ajouté par Roblox, pas par le client).
   - `UnreliableRemoteEvent` : pour des données qui changent sans arrêt et ne sont pas critiques (ordre et livraison
     non garantis ; au-delà de 1 000 octets, l'envoi est perdu).
   - **N'utilisez pas `RemoteFunction:InvokeClient()`** : une erreur du client fait échouer le serveur, une déconnexion
     aussi, et un client qui ne rend rien bloque le serveur pour toujours. Pour prévenir un client, un RemoteEvent suffit.
   - Rangez les RemoteEvents dans `ReplicatedStorage` (visibles des deux côtés).
2. **Ce qui passe mal dans les arguments** : les fonctions arrivent `nil` ; les métatables sont perdues ; les tables
   sont copiées ; une table ne doit pas mélanger clés numériques et clés texte, ni contenir de `nil` ; une instance qui
   n'existe que d'un côté (ex. dans `ServerStorage`, ou créée par le client) arrive `nil`.
3. **Vérifications à faire côté serveur, dans cet ordre** :
   1. *Contexte et droits* : le joueur a-t-il le droit (assez près du magasin, vivant, objet débloqué) ?
   2. *Type et forme* : `typeof(x) == "number"`, `"string"`, `"Instance"`… ; refusez une table à la place d'une
      instance ; vérifiez la classe et l'emplacement d'une instance (`x:IsA("BasePart")`, `x:IsDescendantOf(dossier)`) ;
      refusez les textes trop longs.
   3. *Valeur* : quantité > 0, identifiant d'objet qui existe, bornes de monnaie respectées.
   4. *NaN et infini* : NaN passe toutes les comparaisons. Refusez avec `math.isfinite(x)` (ou `x ~= x` pour NaN).
   5. *Fréquence* : limitez chaque joueur (seau de jetons, temps de recharge) ; videz son état à `Players.PlayerRemoving`.
   ```lua
   -- ServerScriptService (Script) : achat d'un objet en monnaie du jeu
   local ReplicatedStorage = game:GetService("ReplicatedStorage")
   local Acheter = ReplicatedStorage:WaitForChild("Acheter") -- RemoteEvent
   local PRIX = { epee = 50, bouclier = 30 } -- les prix vivent sur le serveur, jamais envoyés par le client
   local dernier: { [Player]: number } = {}

   Acheter.OnServerEvent:Connect(function(player: Player, objet: unknown, quantite: unknown)
   	if typeof(objet) ~= "string" or PRIX[objet] == nil then return end
   	if typeof(quantite) ~= "number" or not math.isfinite(quantite) then return end
   	if quantite < 1 or quantite > 10 or quantite % 1 ~= 0 then return end
   	local maintenant = os.clock()
   	if dernier[player] and maintenant - dernier[player] < 0.5 then return end
   	dernier[player] = maintenant
   	-- … retirer PRIX[objet] * quantite à l'or du joueur (valeur tenue par le serveur), puis donner l'objet
   end)

   game:GetService("Players").PlayerRemoving:Connect(function(player)
   	dernier[player] = nil
   end)
   ```
4. **Relais entre joueurs** : ne renvoyez jamais tel quel à `FireAllClients` ce qu'un client a envoyé ; vérifiez d'abord.
5. **ProximityPrompt, ClickDetector, DragDetector** : un tricheur peut les déclencher même désactivés ou de loin.
   Revérifiez côté serveur : objet activé (propriété lue sur le serveur), joueur vivant et assez près.
6. **Physique** : un client peut prendre la main (network ownership) sur des pièces non ancrées près de lui. Pour une
   action critique, ancrez les pièces ou réglez la propriété réseau côté serveur.
7. **Texte écrit par un joueur** (nom d'animal, panneau, message) : filtrez-le sur le serveur avec
   `TextService:FilterStringAsync(texte, player.UserId)`, puis `GetNonChatStringForBroadcastAsync()` (visible par tous)
   ou `GetNonChatStringForUserAsync(userId)` (un seul joueur). Un jeu qui affiche du texte non filtré est retiré par
   Roblox jusqu'à correction. Ne filtrez pas à chaque touche : à la validation.
8. **Achats** : jamais sur un signal du client ; voir la compétence `achats`.
