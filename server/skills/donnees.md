# Sauvegarder avec DataStoreService

Source : create.roblox.com/docs (Data stores ; Best practices for data stores ; Data store error codes and limits ;
DataModel:BindToClose), vérifié le 05/12/2026.

1. **Serveur seulement** : `DataStoreService` ne marche que dans un `Script` serveur ; depuis un `LocalScript`, c'est
   une erreur. Le client demande, le serveur lit et écrit (voir `client-serveur`).
2. **Dans Studio** : il faut activer *File › Experience Settings › Security › Enable Studio Access to API Services*.
   Roblox conseille de le faire sur une **copie de test** du jeu : Studio peut écraser les vraies données des joueurs.
   C'est à l'humain de l'activer : demandez-le-lui (`ask_user`), ne changez pas ce réglage vous-même.
3. **Toujours dans `pcall`** : chaque appel est une requête réseau qui peut échouer.
   ```lua
   local DataStoreService = game:GetService("DataStoreService")
   local Joueurs = DataStoreService:GetDataStore("DonneesJoueurs")

   local ok, donnees = pcall(function()
   	return Joueurs:GetAsync("Joueur_" .. player.UserId)
   end)
   if not ok then
   	warn("Lecture impossible :", donnees) -- ne pas écraser la sauvegarde avec des valeurs vides
   end
   ```
4. **Méthodes** :
   - `GetAsync(cle)` : lit (la valeur peut venir d'un cache et être un peu en retard).
   - `SetAsync(cle, valeur)` : crée ou remplace ; rapide, mais deux serveurs qui écrivent la même clé peuvent se marcher
     dessus. Bien pour une valeur qui ne dépend pas de l'ancienne.
   - `UpdateAsync(cle, function(ancienne) return nouvelle end)` : lit la dernière valeur puis écrit ; plus sûr à
     plusieurs serveurs. Rendre `nil` annule l'écriture. La fonction ne doit pas attendre (pas de `task.wait`).
   - `IncrementAsync(cle, n)` : ajoute à un entier. `RemoveAsync(cle)` : supprime et rend l'ancienne valeur.
5. **Limites** : nom du data store, clé et portée : 50 caractères au plus ; valeur : 4 194 304 octets (4 Mo) par clé.
   Les requêtes ont des limites de débit : un appel peut échouer si on en fait trop.
6. **Bonnes pratiques Roblox** :
   - Peu de data stores ; une clé par joueur (ex. `Joueur_123456`) tant que ses données tiennent dans 4 Mo.
   - Lire une fois à l'arrivée du joueur, garder les données en mémoire sur le serveur, écrire à son départ
     (`Players.PlayerRemoving`) et à l'arrêt du serveur (`game:BindToClose`, qui laisse au plus 30 secondes en tout aux
     fonctions liées).
   - Un échec ne veut pas dire que rien n'a été écrit : relire sans cache avant de conclure.
   - Ne sauvegardez jamais une instance, ni des clés NaN ou `nil` ; bornez la longueur des textes et le nombre de
     clés venant d'un client ; vérifiez l'UTF-8 (`utf8.len`).
7. Les données de test se suppriment dans le **Data Stores Manager** (Creator Hub › Configurations), par l'humain.
