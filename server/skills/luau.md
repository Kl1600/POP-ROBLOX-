# Écrire du Luau pour Roblox

Source : create.roblox.com/docs (Script types and locations, Reuse code, ModuleScript, Schedule code), vérifié le 05/12/2026.

1. **Trois types de scripts** :
   - `Script` : tourne sur le serveur **ou** le client, selon son emplacement et sa propriété `RunContext`.
   - `LocalScript` : tourne seulement sur le client ; pas de `RunContext`.
   - `ModuleScript` : code réutilisable, chargé par `require()` ; pas de `RunContext`.
2. **`RunContext` d'un `Script`** :
   - `Legacy` (valeur par défaut) : serveur, et seulement depuis un conteneur serveur (`ServerScriptService`, `Workspace`).
   - `Server` : peut aussi tourner depuis `ReplicatedStorage`, à éviter (son contenu est envoyé aux clients).
   - `Client` : tourne depuis `ReplicatedStorage`, `StarterPlayerScripts` ou `StarterCharacterScripts`. Dans un conteneur
     `Starter…`, l'original et sa copie tournent tous les deux : évitez.
3. **Où ranger quoi** :
   | Emplacement | Usage |
   |---|---|
   | `ServerScriptService` | Logique du jeu côté serveur. Les clients ne le voient pas. |
   | `ServerStorage` | Objets et ModuleScripts serveur. Aucun script n'y tourne. Les clients ne le voient pas. |
   | `ReplicatedStorage` | Partagé client et serveur : ModuleScripts communs, `Script` en `RunContext = Client`, RemoteEvents. Un `LocalScript` n'y tourne pas. |
   | `ReplicatedFirst` | Arrive au client avant tout : écran de chargement seulement. |
   | `StarterPlayer › StarterPlayerScripts` | `LocalScript` lancé quand le joueur arrive. |
   | `StarterPlayer › StarterCharacterScripts` | `LocalScript` lancé à chaque apparition du personnage. |
   | `StarterGui` | Interfaces affichées au chargement ; un `LocalScript` peut y tourner. |
   | `Workspace` | Le monde 3D. |
4. **Organisation conseillée par Roblox** : un seul `Script` `RunContext = Server` dans `ServerScriptService`, un seul
   `Script` `RunContext = Client` dans `ReplicatedStorage`, et le reste en ModuleScripts appelés par ces deux scripts.
   Évitez un script par objet du `Workspace` : posez un tag sur les objets et gérez-les depuis un ModuleScript avec
   `CollectionService`. Dans un modèle ou un package, réglez le `RunContext` de chaque script.
5. **ModuleScript** : il tourne une seule fois par environnement (client ou serveur) ; les `require()` suivants rendent
   exactement la même valeur. Requis des deux côtés, il donne une valeur différente sur le client et sur le serveur.
   ```lua
   -- ReplicatedStorage/Minuteur (ModuleScript)
   local Minuteur = {}

   function Minuteur.formater(secondes: number): string
   	return string.format("%d:%02d", secondes // 60, secondes % 60)
   end

   return Minuteur
   ```
   ```lua
   -- ServerScriptService/Jeu (Script, RunContext = Server)
   local ReplicatedStorage = game:GetService("ReplicatedStorage")
   local Minuteur = require(ReplicatedStorage:WaitForChild("Minuteur"))
   print(Minuteur.formater(125)) --> 2:05
   ```
6. **Services** : toujours `game:GetService("NomDuService")` (`Players`, `ReplicatedStorage`, `DataStoreService`…).
7. **Attendre et planifier** : la bibliothèque `task` remplace les anciennes fonctions : `task.wait(n)` au lieu de
   `wait(n)`, `task.defer(f)` au lieu de `spawn(f)`, `task.delay(n, f)` au lieu de `delay(n, f)`. `task.spawn(f, …)`
   lance tout de suite une fonction qui peut attendre (ex. une par joueur).
8. **Avant d'écrire** : lisez la compétence `client-serveur` dès qu'un client envoie quelque chose au serveur ;
   `donnees`, `achats`, `teleportation` pour ces services. Pour tester, voir `test-studio`.
