#!/usr/bin/env bash
# Met POP à jour sur le serveur. Lancé par l'action GitHub « déployer » (.github/workflows/deployer.yml), par SSH,
# avec une clé qui ne peut lancer QUE ce script (voir activer-deploiement.sh). Utilisable aussi à la main :
#   bash /opt/pop/deployer.sh                 « latest » : la dernière image déployée par l'action
#   bash /opt/pop/deployer.sh sha-1a2b3c4     une version précise déjà publiée (revenir en arrière)
# L'action envoie toujours une étiquette sha-… précise ; elle construit l'image avant si elle n'existe pas (#52).
# Ce que fait le script :
#   1. refuse toute demande qui n'est pas « latest » ou « sha-<commit> » (la clé GitHub ne peut rien passer d'autre) ;
#   2. écrit la version choisie dans POP_IMAGE du fichier .env (un « docker compose up -d » à la main la garde) ;
#   3. installe les fichiers de déploiement de cette version, rangés dans l'image (#618) : docker-compose.yml,
#      Caddyfile, litestream.yml ; l'ancien est gardé en <fichier>.avant-deploiement ; le .env n'est jamais touché ;
#   3b. télécharge l'image, redémarre POP, vérifie que le site répond en HTTPS ;
#   4. si le site ne répond pas : affiche les journaux et échoue, SANS revenir en arrière tout seul
#      (la nouvelle version a pu migrer la base, qu'une version plus ancienne ne sait pas lire).
set -euo pipefail

# Ménage des anciennes images du dépôt (#982) : on garde l'image en ligne et les 2 précédentes (pour revenir en
# arrière), on supprime les autres, puis le cache de construction. Jamais l'image en ligne ni celle demandée.
menage_images() {
  local garder="$1" n=0 ref
  while read -r ref; do
    [ -z "$ref" ] && continue
    if [ "$ref" = "$garder" ] || [ "$ref" = "$image" ]; then continue; fi
    n=$((n + 1))
    [ "$n" -le 2 ] && continue
    docker image rm "$ref" >/dev/null 2>&1 || true
  done < <(docker image ls "$DEPOT_IMAGE" --format '{{.CreatedAt}}\t{{.Repository}}:{{.Tag}}' | sort -r | cut -f2 | grep -v ':<none>$' | grep -v ':latest$')
  docker image prune -f >/dev/null 2>&1 || true
  docker builder prune -f >/dev/null 2>&1 || true
}
libre_mo() { df -Pm / | awk 'NR==2 {print $4}'; }


DEPOT_IMAGE=ghcr.io/kl1600/saas-pop-uefn
DOSSIER=/opt/pop

# Par SSH, la version arrive dans SSH_ORIGINAL_COMMAND (la commande demandée par le client, remplacée par ce script).
version="${1:-${SSH_ORIGINAL_COMMAND:-latest}}"
if ! [[ "$version" =~ ^(latest|sha-[0-9a-f]{7,40})$ ]]; then
  echo "Version refusée : « $version ». Attendu : latest ou sha-<7 caractères du commit>."
  exit 2
fi

cd "$DOSSIER"
[ -f .env ] || { echo "Pas de fichier $DOSSIER/.env : voir deploy/README.md, « Premier démarrage »."; exit 1; }

# Un seul déploiement à la fois.
exec 9>"$DOSSIER/.deployer.lock"
flock -n 9 || { echo "Un déploiement est déjà en cours sur le serveur."; exit 1; }

image="$DEPOT_IMAGE:$version"
avant_menage="$(grep -E '^POP_IMAGE=' .env | tail -n1 | cut -d= -f2- || true)"
if [ "$(libre_mo)" -lt 2048 ]; then
  echo "== Disque presque plein ($(libre_mo) Mo libres) : ménage des anciennes images avant de commencer"
  menage_images "$avant_menage"
  echo "   $(libre_mo) Mo libres"
fi
avant="$(grep -E '^POP_IMAGE=' .env | tail -n1 | cut -d= -f2- || true)"
echo "== Version demandée : $image (avant : ${avant:-$DEPOT_IMAGE:latest})"

echo "== Téléchargement de l'image"
docker pull -q "$image"
revision="$(docker image inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$image" 2>/dev/null || true)"
[ -n "$revision" ] && echo "   commit : $revision"

# Fichiers de déploiement de cette version (#618), lus dans l'image sans la lancer. Une image plus ancienne qui ne
# les contient pas laisse les fichiers en place.
echo "== Fichiers de déploiement"
extrait="$(mktemp -d)"
conteneur="$(docker create "$image")"
nettoyer() { docker rm -f "$conteneur" >/dev/null 2>&1 || true; rm -rf "$extrait"; }
trap nettoyer EXIT
if docker cp "$conteneur:/app/deploy/." "$extrait/" >/dev/null 2>&1; then
  change=0
  for f in docker-compose.yml Caddyfile litestream.yml; do
    [ -f "$extrait/$f" ] || continue
    if [ -f "$f" ] && cmp -s "$extrait/$f" "$f"; then continue; fi
    [ -f "$f" ] && cp -p "$f" "$f.avant-deploiement"
    cp "$extrait/$f" "$f.nouveau" && chmod 644 "$f.nouveau" && mv -f "$f.nouveau" "$f"
    echo "   $f mis à jour (ancien gardé : $f.avant-deploiement)"
    change=1
  done
  [ "$change" = 0 ] && echo "   fichiers de déploiement à jour"
  # Le script ne se remplace pas lui-même pendant qu'il tourne : la nouvelle version est posée à côté.
  if [ -f "$extrait/deployer.sh" ] && ! cmp -s "$extrait/deployer.sh" "$DOSSIER/deployer.sh"; then
    cp "$extrait/deployer.sh" "$DOSSIER/deployer.sh.nouveau"
    echo "   deployer.sh a changé dans cette version. Pour l'installer, sur le serveur :"
    echo "     mv $DOSSIER/deployer.sh.nouveau $DOSSIER/deployer.sh"
  fi
  # Variables sans valeur par défaut dans docker-compose.yml (${X} ou ${X:-}) et absentes du .env : leur nom
  # seulement, jamais de valeur. Celles qui ont une valeur par défaut ne sont pas signalées.
  manquantes=""
  for v in $(grep -oE '\$\{[A-Z0-9_]+(:-)?\}' docker-compose.yml | sed -E 's/^\$\{([A-Z0-9_]+).*/\1/' | sort -u); do
    grep -qE "^$v=" .env || manquantes="$manquantes $v"
  done
  [ -n "$manquantes" ] && echo "   sans valeur dans le .env (fonctions concernées désactivées) :$manquantes"
else
  echo "   cette image ne contient pas de fichiers de déploiement : fichiers du serveur gardés"
fi

# POP_IMAGE dans .env : on remplace la ligne (commentée ou non), sinon on l'ajoute. Copie de l'ancien .env à côté.
cp -p .env .env.avant-deploiement
if grep -qE '^#?POP_IMAGE=' .env; then
  sed -i -E "s|^#?POP_IMAGE=.*|POP_IMAGE=$image|" .env
else
  printf '\nPOP_IMAGE=%s\n' "$image" >> .env
fi

echo "== Redémarrage"
docker compose up -d --remove-orphans

# Le site doit répondre en HTTPS, par Caddy, comme pour un visiteur (sans dépendre du DNS vu du serveur).
domaine="$(grep -E '^POP_DOMAIN=' .env | tail -n1 | cut -d= -f2-)"
echo "== Vérification de https://$domaine"
ok=0
for _ in $(seq 1 45); do
  if curl -fsS -o /dev/null --max-time 5 --resolve "$domaine:443:127.0.0.1" "https://$domaine/"; then ok=1; break; fi
  sleep 2
done
if [ "$ok" != 1 ]; then
  echo "ÉCHEC : https://$domaine ne répond pas après 90 secondes. Derniers journaux de POP :"
  docker compose logs --tail 80 pop || true
  echo ""
  echo "Rien n'a été remis en arrière automatiquement. Version d'avant : ${avant:-$DEPOT_IMAGE:latest}."
  echo "Y revenir (relancer « déployer » avec son sha-…) seulement si la nouvelle version n'a ajouté aucune migration."
  exit 1
fi

echo "== Ménage des anciennes images (on garde la version en ligne et les 2 précédentes)"
menage_images "$image"
echo "   $(libre_mo) Mo libres sur le disque"
echo "== En ligne : $image${revision:+ (commit ${revision:0:7})}"
docker compose ps
