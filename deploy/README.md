# Mettre POP en ligne sur un VPS (Hetzner CPX02)

Un seul serveur : **Caddy** (HTTPS) → **POP** (image Docker) → base SQLite dans le volume `pop-data`,
copiée en continu hors du serveur par **Litestream**. Le serveur ne compile jamais : l'image est construite par
GitHub Actions (`.github/workflows/publier-image.yml`) **au moment du déploiement** (pas à chaque fusion dans
`main`, pour économiser les minutes d'Actions) et publiée sur `ghcr.io/kl1600/saas-pop-uefn`.

Mesure du 18/11/2026 (release de `main`, base neuve) : POP utilise 26 Mo de RAM au repos et 65 Mo au plus fort de
10 studios, 100 WebSocket et 486 requêtes/s. Avec Ubuntu, Docker, Caddy et Litestream, on reste sous 500 Mo :
le CPX02 (1 Go + 2 Go de swap) suffit pour la bêta. Passer au CPX12 (2 Go) depuis la console Hetzner si besoin
(« CPU et RAM seulement », pour pouvoir redescendre).

| Fichier | Rôle |
|---|---|
| `docker-compose.yml` | les trois services (`pop`, `caddy`, `litestream`) |
| `Caddyfile` | HTTPS automatique (Let's Encrypt) et proxy vers POP |
| `litestream.yml` | sauvegarde continue de `/data/pop.db` vers un stockage S3 |
| `env.exemple` | modèle du fichier `.env` du serveur (domaine, e-mails, SMTP, stockage) |
| `installer-serveur.sh` | prépare un Ubuntu 24.04 neuf (mises à jour, swap, Docker, pare-feu, SSH par clé) |
| `deployer.sh` | met POP à jour sur le serveur (lancé par l'action GitHub « déployer » ou à la main) |
| `activer-deploiement.sh` | autorise la clé de GitHub à lancer `deployer.sh`, et rien d'autre |

## Le serveur en ligne aujourd'hui

À tenir à jour à chaque changement de serveur ou de domaine (les agents lisent ici, pas leur mémoire locale).

| Quoi | Valeur |
|---|---|
| Adresse du site | **https://pop-uefn.com** depuis le 21/11/2026 (`www.pop-uefn.com` y renvoie). Avant : `https://2-29-177-96.sslip.io`, qui ne répond plus |
| DNS | `A @` et `A www` → `2.29.177.96` |
| Serveur | Hetzner CPX02 `pop-prod`, IP `2.29.177.96`, en ligne depuis le 19/11/2026 |
| Fichiers | `/opt/pop` (`.env`, `docker-compose.yml`) |
| Connexion SSH | `ssh pop-admin@2.29.177.96` (connexion `root` refusée) |
| Administrateurs | adresses de `POP_ADMIN_EMAILS` dans `/opt/pop/.env` |
| Journal des connexions | site → Administration → Journal de sécurité (mot de passe redemandé, valable 30 min) |
| Sauvegarde hors serveur | Litestream actif depuis le 21/11/2026 → Cloudflare R2, bucket `pop-sauvegarde` (compte Cloudflare personnel de l'humain). Clé « pop-prod litestream » : lecture et écriture sur ce seul bucket, utilisable seulement depuis les adresses de `pop-prod` |

Le jeton GitHub `pop-serveur` (lecture de l'image) expire le 16/02/2027 : après, `docker compose pull` échoue.

## 1. Avant de commencer

1. **Le serveur** : Hetzner Cloud, CPX02, Ubuntu 24.04, **avec votre clé SSH**, option Backups conseillée.
2. **Le domaine** : chez votre registrar, un enregistrement `A` (et `AAAA` pour l'IPv6) vers l'adresse du serveur,
   pour le domaine et pour `www` (Caddy renvoie `www.<domaine>` vers `<domaine>`).
   Il doit répondre **avant** le premier démarrage, sinon Caddy n'obtient pas de certificat.
3. **L'image** : la première fois, lancer l'action « publier l'image » (onglet Actions du dépôt → *Run workflow*),
   ou l'action « déployer » une fois le §4.1 en place (elle construit l'image si besoin).
4. **Un jeton GitHub pour lire l'image** (le paquet est privé comme le dépôt) : GitHub → Settings → Developer
   settings → Personal access tokens (classic) → droit **`read:packages` seulement**. Il se tape sur le serveur,
   jamais dans un fichier du dépôt.

## 2. Préparer le serveur (une fois)

Depuis la racine du dépôt, sur votre PC :

```sh
scp -r deploy root@<IP>:/root/pop-deploy
ssh root@<IP> 'bash /root/pop-deploy/installer-serveur.sh'
```

Ensuite on se connecte avec **`ssh pop-admin@<IP>`** : le script coupe la connexion root et les mots de passe.

## 3. Premier démarrage

```sh
cd /opt/pop
nano .env                                   # POP_DOMAIN, POP_ADMIN_EMAILS, SMTP…
docker login ghcr.io -u <compte-github>     # coller le jeton read:packages
docker compose pull
docker compose up -d
docker compose logs -f caddy pop            # attendre « certificate obtained », puis Ctrl+C
```

Ouvrir `https://<domaine>`, créer votre compte avec l'adresse mise dans `POP_ADMIN_EMAILS`
(ou, après coup : `docker compose exec pop /app/pop-server admin ajouter vous@exemple.com`), puis activer la double
authentification (obligatoire pour l'administration).

Le relais UEFN se connecte alors à `https://<domaine>`.

## 4. Mettre à jour, revenir en arrière

**Depuis GitHub (un clic)** : onglet **Actions** → **déployer** → **Run workflow**, version `latest` (dernier
`main`) ou `sha-<7 premiers caractères du commit>` pour une version précise. Il faut le droit d'écriture sur le dépôt.
L'action trouve le commit, regarde si son image `sha-<7 caractères>` est déjà publiée et, sinon, la construit
(environ 8 min ; une construction en échec arrête tout, le serveur garde sa version). Elle se connecte ensuite au
serveur, lance `deployer.sh` avec cette étiquette précise (télécharge l'image, redémarre POP, vérifie que
`https://<domaine>` répond, échoue en rouge sinon, avec les journaux de POP), puis fait pointer `latest` sur
l'image déployée. Revenir à une version déjà publiée ne reconstruit rien.
Ce n'est **jamais automatique** à chaque fusion : une version peut migrer la base, on choisit le moment.
Mise en place : §4.1.

**À la main, sur le serveur** : `bash /opt/pop/deployer.sh sha-1a2b3c4` (une image déjà publiée ; sans argument :
`latest`, la dernière image déployée).

La version déployée est écrite dans `POP_IMAGE` du `.env` (l'ancien `.env` est gardé dans `.env.avant-deploiement`).

**Fichiers de déploiement (#618).** Chaque image contient les `docker-compose.yml`, `Caddyfile` et `litestream.yml`
de sa version (`/app/deploy/`). `deployer.sh` les compare à ceux de `/opt/pop` et installe ceux qui ont changé
(l'ancien est gardé en `<fichier>.avant-deploiement`, le journal le dit). Le `.env` n'est **jamais** modifié, sauf
`POP_IMAGE`. Le journal liste aussi, par leur nom seulement, les variables de `docker-compose.yml` sans valeur dans le
`.env` (fonctions désactivées : stockage, e-mails, sauvegarde…). Un nouveau `deployer.sh` n'est pas installé pendant
qu'il tourne : il est posé en `/opt/pop/deployer.sh.nouveau`, à installer avec
`mv /opt/pop/deployer.sh.nouveau /opt/pop/deployer.sh`.
Revenir à l'ancien fichier : `cp /opt/pop/docker-compose.yml.avant-deploiement /opt/pop/docker-compose.yml`, puis
`docker compose up -d`.
Revenir en arrière = déployer le `sha-…` d'avant. Attention : une version plus ancienne ne connaît pas les migrations
plus récentes ; rien n'est remis en arrière automatiquement.

### 4.1 Déployer depuis GitHub : mise en place (une fois)

Sur votre PC, une clé réservée à GitHub (sans phrase de passe, elle ne servira qu'à lancer `deployer.sh`) :

```sh
ssh-keygen -t ed25519 -N "" -C deployer-github -f pop-deployer
```

Sur un serveur installé avant l'ajout de ces scripts, copier d'abord les deux scripts :

```sh
scp deploy/deployer.sh deploy/activer-deploiement.sh pop-admin@<IP>:/opt/pop/
```

Puis autoriser la clé (elle ne pourra lancer que `/opt/pop/deployer.sh`, sans terminal ni redirection) :

```sh
ssh pop-admin@<IP> "bash /opt/pop/activer-deploiement.sh '$(cat pop-deployer.pub)'"
```

Le script affiche la ligne à mettre dans `DEPLOY_KNOWN_HOSTS`. Dans GitHub, **le propriétaire du dépôt**
(seul à voir cette page) : **Settings → Secrets and variables → Actions → New repository secret**, trois fois :

| Secret | Valeur |
|---|---|
| `DEPLOY_HOST` | l'adresse IP (ou le nom) du serveur |
| `DEPLOY_SSH_KEY` | tout le contenu du fichier **privé** `pop-deployer` |
| `DEPLOY_KNOWN_HOSTS` | la ligne affichée par `activer-deploiement.sh`, avec la même adresse que `DEPLOY_HOST` |

Ensuite, **effacez `pop-deployer` de votre PC** (la clé privée n'existe plus que dans GitHub).
Ce sont des secrets du dépôt, pas d'un environnement GitHub : sur un dépôt privé, les environnements demandent un
abonnement payant.

Le serveur doit déjà être connecté à `ghcr.io` (`docker login`, §3) : `deployer.sh` tourne en `pop-admin`.
Retirer l'accès : supprimer la ligne `deployer-github` de `/home/pop-admin/.ssh/authorized_keys`.

### 4.2 Notes de version et Discord (#185)

Après chaque « déployer » réussi, le job « notes de version et Discord » crée une release GitHub
`deploy-AAAA-MM-JJ-<sha>` : ses notes listent les commits de `main` (« #N : … ») depuis la release de déploiement
précédente (la toute première prend les 20 derniers). Les mêmes notes partent dans le salon `#deploiements` du
Discord ; un déploiement raté y poste un message d'échec avec le lien des journaux. L'action « discord : issues »
poste dans `#issues` chaque issue ouverte, fermée ou rouverte. Les textes viennent de `tools/discord.py`
(`python tools/discord.py --essai …` affiche un message sans l'envoyer).

Mise en place (une fois) : sur Discord, dans chaque salon, **Paramètres du salon → Intégrations → Webhooks →
Nouveau webhook → Copier l'URL**. Puis, sur GitHub, le propriétaire du dépôt ajoute deux secrets (même page que
ci-dessus) :

| Secret | Valeur |
|---|---|
| `DISCORD_WEBHOOK_ISSUES` | l'URL du webhook du salon `#issues` |
| `DISCORD_WEBHOOK_DEPLOIEMENTS` | l'URL du webhook du salon `#deploiements` |

Une URL de webhook suffit pour poster dans le salon : ne la mettez nulle part ailleurs. Sans ces secrets, les
messages sont sautés avec un avertissement ; Discord ne fait jamais échouer un déploiement.

## 5. Sauvegardes

Trois niveaux :

| Quoi | Où | Durée |
|---|---|---|
| Copie quotidienne faite par POP (`VACUUM INTO`) | `/data/backups/` dans le volume (même disque) | 14 jours |
| Litestream, en continu | stockage S3 **hors du serveur** | 7 jours, à la seconde près |
| Option Backups d'Hetzner | image complète du serveur | 7 jours |

**Activer Litestream** : créer un bucket (Cloudflare R2 ou Backblaze B2 : 10 Go gratuits) et une clé limitée à
ce bucket, remplir les variables `LITESTREAM_*` de `.env`, décommenter `COMPOSE_PROFILES=sauvegarde`, puis
`docker compose up -d`. Vérifier : `docker compose logs litestream` doit montrer « replicating » sans erreur.

- `litestream.yml` doit être lisible par le conteneur (utilisateur 10001) : `chmod 644 /opt/pop/litestream.yml`.
  Sinon Litestream redémarre en boucle avec `open /etc/litestream.yml: permission denied`. Le fichier ne contient
  aucun secret.
- La première copie complète prend environ une minute (base de 324 Mo, 77 Mo compressés, le 21/11/2026) :
  `litestream generations` reste vide jusqu'au message « snapshot written ».
- Contrôle de bout en bout, sans toucher à la vraie base :
  `docker compose exec litestream sh -c "litestream restore -config /etc/litestream.yml -o /tmp/essai.db /data/pop.db && ls -l /tmp/essai.db; rm -f /tmp/essai.db*"`
- Coût : environ 25 envois par minute, soit à peu près 1,1 million d'opérations de classe A par mois sur R2
  (1 million gratuites), donc quelques centimes par mois.

### Restaurer la base

```sh
cd /opt/pop
docker compose stop pop litestream
docker compose run --rm --entrypoint sh litestream -c \
  'mv /data/pop.db /data/pop.db.avant-restauration; rm -f /data/pop.db-wal /data/pop.db-shm; \
   litestream restore -config /etc/litestream.yml -o /data/pop.db /data/pop.db'
docker compose up -d
```

(Ajouter `-timestamp 2026-11-18T14:00:00Z` à `litestream restore` pour revenir à un instant précis.)
Sans Litestream : arrêter `pop`, copier un fichier de `/data/backups/` à la place de `/data/pop.db`, redémarrer.

## 6. Surveiller

- `docker compose ps` : les services tournent (`Up`) ;
- `docker compose logs --tail 100 pop` : erreurs de POP ;
- `free -h` et `df -h` : mémoire et disque (20 Go sur le CPX02) ;
- `docker stats --no-stream` : mémoire par conteneur ;
- le journal de chaque déploiement finit par l'espace libre sur le disque (#982).

## Pièges connus

- **E-mails** : Hetzner bloque les ports 25 et 465 sur les nouveaux comptes → SMTP sur le port **587**
  (Brevo, Postmark, Resend…).
- **Ne jamais compiler sur le serveur** (`docker build`) : la compilation Rust dépasse 1 Go de RAM.
- **Cloudflare devant POP** (proxy orange) : passer `POP_TRUST_PROXY` à `cloudflare` dans `docker-compose.yml`,
  sinon toutes les limites par adresse IP visent Cloudflare.
- **Disque plein** (`No space left on device`, 02/12/2026 : 9,2 Go d'anciennes images) : `deployer.sh` garde
  maintenant l'image en ligne et les 2 précédentes et supprime les autres (#982). À la main :
  `docker image prune -a -f` (supprime toutes les images non utilisées par un conteneur).
- **Ancien volume à root** : voir le README principal (`chown -R 10001:10001 /data`).
