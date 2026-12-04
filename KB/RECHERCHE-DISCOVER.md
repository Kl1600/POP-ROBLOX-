# Rangées Discover d'Epic : quelles sources, et lesquelles POP peut utiliser (#73, 28/11/2026)

Question : peut-on savoir quelles maps Epic met dans les rangées Discover (Nouveau, Populaire, genres…), pour que
l'IA d'analyse apprenne directement ce qu'Epic récompense ? Recherche faite le 28/11/2026, sans code.

## Sources trouvées

| Source | Ce qu'elle donne | Fiabilité | Usage par POP |
|---|---|---|---|
| **API Fortnite Data** (officielle, `api.fortnite.com/ecosystem/v1`, [doc Epic](https://dev.epicgames.com/documentation/en-us/fortnite/using-fortnite-data-api-in-fortnite)) | Chiffres de chaque île publique et découvrable : joueurs, minutes, parties, rétention, intervalles de 10 min à 24 h, 7 jours d'historique. **Pas les rangées Discover.** | Officielle | **Autorisé** : publique, sans compte, Epic invite les sites tiers à l'intégrer ([annonce](https://www.fortnite.com/news/fortnite-data-api-unlocks-more-island-insights-for-creators)). Déjà utilisée par POP. |
| **Service interne de Discover d'Epic** (« fn-discovery », non documenté) | Les rangées réelles et leur contenu ; c'est ce que lisent les sites tiers (un rapport sur le forum d'Epic compare « l'API » et le jeu, [lien](https://forums.unrealengine.com/t/certain-discovery-rows-visible-in-api-but-not-in-game/2716416)). | Exacte mais instable (non documentée, change sans prévenir) ; les rangées varient selon le joueur (âge, plateforme, région, personnalisation, [doc Epic](https://dev.epicgames.com/documentation/uefn/how-discover-works-in-fortnite)). | **Non autorisé** : demande un compte Epic connecté ; les conditions d'Epic interdisent d'automatiser l'usage de leurs produits avec un bot et tout usage « non expressément permis » ([conditions, §3 et §4](https://legal.epicgames.com/epicgames/tos)). Risque : compte banni, conflit avec Epic. |
| **fortnite.gg** | Pages publiques des rangées Discover (recopiées du service interne) et des maps populaires. | Bonne, mais dépend du service interne d'Epic. | **À demander** : aucune condition d'utilisation publique trouvée qui autorise la réutilisation ; il faut un accord écrit du site. |
| **Creator Portal / Project Analytics** (Epic) | Pour SES maps : impressions et sources de trafic ; Epic annonce des mesures « où votre île apparaît » dans Project Analytics. | Officielle | **Autorisé** pour les maps de l'utilisateur, par import (déjà prévu dans POP pour les chiffres privés). Ne dit rien des maps des autres. |

## Réponses

1. **Une source fiable et autorisée des rangées Discover pour toutes les maps : il n'en existe pas.** Epic ne publie
   pas les rangées ; la seule source exacte est son service interne, que ses conditions ne permettent pas d'utiliser.
2. **fortnite.gg : à demander.** Sans accord écrit, ne pas s'en servir. Constat : `server/src/analytics.rs`
   (`seed_popular`) lit encore fortnite.gg par défaut (désactivable par `POP_FORTNITE_GG=0`), alors que l'humain a
   décidé de ne pas lire fortnite.gg pour les revenus (#654). Signalé à l'humain, rien changé.

## Recommandation

1. Garder l'**API Fortnite Data** comme seule source sur toutes les maps ; l'IA continue d'apprendre la réussite à
   partir des joueurs (déjà fait, #70 à #72).
2. **Ne pas lire** le service interne de Discover.
3. Pour fortnite.gg : soit leur demander un accord écrit, soit couper la lecture par défaut (`POP_FORTNITE_GG=0`) et
   trouver les maps à mesurer autrement (liste de l'API officielle). Décision de l'équipe à noter dans DECISIONS.md.
4. Proposer aux utilisateurs d'**importer leurs impressions Discover** depuis le Creator Portal quand Epic les ajoute
   à Project Analytics ; et demander à Epic (forum créateurs) d'ajouter les rangées à l'API Fortnite Data.

Ce n'est pas un avis juridique : lecture des conditions publiques au 28/11/2026.
