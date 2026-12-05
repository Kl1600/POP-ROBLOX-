# Règles de Roblox à respecter dans le jeu

Sources : about.roblox.com/community-standards ; create.roblox.com/docs (Content maturity and compliance ; Create and
publish games and places ; Text filtering), vérifiées le 05/12/2026. Les règles changent : en cas de doute, relisez la
source et demandez à l'humain. C'est lui qui publie et qui remplit les questionnaires.

1. **Community Standards** (ce qu'un jeu ne doit pas contenir ou faire), entre autres :
   - pas de lien ni d'incitation à quitter Roblox (seuls les liens sociaux officiels de la page du jeu) ;
   - ne pas demander ni afficher d'informations personnelles (adresse, téléphone, e-mail…) ;
   - pas de jeux d'argent, même simulés, avec de l'argent réel, des Robux ou des objets de valeur ;
   - pas de vente de Robux ou d'objets hors de Roblox, pas de demande de dons (une « tirelire » est permise si le
     joueur ne reçoit rien en échange) ;
   - objets aléatoires payants : probabilités de chaque résultat affichées en chiffres **avant** l'achat, chaque
     résultat apporte quelque chose ; échanges d'objets payants limités aux joueurs autorisés
     (`IsPaidItemTradingAllowed`) ;
   - pas de titre, de description ou de contenu trompeur ou copié, pas de contenu repris d'autres créateurs sans droit ;
   - pas de contenu romantique ou sexuel, pas de violence ou de gore réaliste extrême ;
   - le chat textuel passe par `TextChatService` ; les exclusions et bannissements par l'API Kick et Ban de Roblox ;
   - pas de code caché ou obscurci qui trompe les joueurs.
2. **Texte** : tout texte venant d'un joueur et montré à d'autres est filtré (`TextService:FilterStringAsync`, voir
   `client-serveur`). Sans filtrage, Roblox retire le jeu jusqu'à correction.
3. **Maturité du contenu** : le questionnaire de classification (Creator Hub) donne l'étiquette du jeu : *Minimal*,
   *Mild*, *Moderate*, *Restricted* (18 ans et plus vérifiés) ou *Content May Vary* (16 ans et plus ayant fait le
   contrôle d'âge). Un jeu sans classification est restreint pour tous les joueurs. Après une mise à jour qui change
   les réponses, il faut refaire le questionnaire. Signalez à l'humain tout contenu ajouté qui peut changer une réponse
   (violence, sang, langage, peur, contenu social…).
4. **Publier** (réservé à l'humain) : place de 100 Mo au plus ; pour les 16 ans et plus : compte en règle d'au moins
   2 jours et contrôle d'âge ; pour tous les âges (Roblox Kids et Select) : en plus, vérification d'identité, validation
   en deux étapes, abonnement ou frais de publication, évaluation, et étiquette *Minimal*, *Mild* ou *Moderate*.
