# Téléporter avec TeleportService

Source : create.roblox.com/docs (Teleport between places ; TeleportService), vérifié le 05/12/2026.

1. **Depuis le serveur seulement** : `TeleportService:TeleportAsync(placeId, { joueurs }, options?)`. L'ancienne
   méthode client `Teleport()` est obsolète. Pour un bouton ou un portail : le client envoie un RemoteEvent (ou un
   `ProximityPrompt`, un `Touched`), le serveur vérifie puis téléporte (voir `client-serveur`).
2. **`TeleportOptions`** :
   - `ServerInstanceId` : un serveur public précis.
   - `ReservedServerId` : un serveur réservé ; générez l'identifiant avec `HttpService:GenerateGUID(false)`. Le premier
     envoi crée le serveur, les suivants avec le même identifiant y vont.
   - `SetTeleportData(table)` : données lues à l'arrivée avec `Player:GetJoinData()`. **Visibles par le client et non
     chiffrées** : jamais de monnaie ni d'inventaire par ce moyen ; utilisez un data store (voir `donnees`).
3. **Échecs** : entourez `TeleportAsync` de `pcall` et réessayez (surtout vers un serveur réservé). Une téléportation
   peut aussi échouer après un appel réussi : écoutez `TeleportService.TeleportInitFailed` et réessayez sur
   `Flooded` (après une attente plus longue) et `Failure` ; signalez les autres cas sans boucler.
   ```lua
   local ok, err = pcall(function()
   	return TeleportService:TeleportAsync(PLACE_ID, { player })
   end)
   if not ok then warn("Téléportation refusée :", err) end
   ```
4. **Tester dans Studio** : `TeleportAsync` se teste dans les modes Test et Team Test sans publier ; la destination
   s'ouvre comme un nouveau serveur de test. `Teleport()` et `TeleportPartyAsync()` (obsolètes) ne se testent pas.
5. **Réglages du jeu (par l'humain)** : *Access Control for Places* sur le Creator Hub (qui peut rejoindre une place
   autre que celle de départ) ; *Allow Third Party Teleports* dans Studio (vers des jeux qui ne sont pas à vous). Ne les
   changez pas vous-même.
