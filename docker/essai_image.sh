#!/usr/bin/env bash
# Essai d'une image construite (CI) : bibliothèques présentes, utilisateur non root quelconque,
# état de santé, front et API servis. Usage : docker/essai_image.sh <image>
set -euo pipefail
image="$1"
nom="comicrust-essai-$$"
dossier="$(mktemp -d)"
mkdir "$dossier/data" "$dossier/bd" "$dossier/extraction"
chmod 777 "$dossier/data" "$dossier/extraction"

nettoyer() {
  statut=$?
  if [ "$statut" != 0 ]; then docker logs "$nom" 2>&1 | tail -50 || true; fi
  docker rm -f "$nom" > /dev/null 2>&1 || true
  # Le conteneur écrit sous un autre compte : un échec de suppression n'est pas une erreur.
  rm -rf "$dossier" 2> /dev/null || true
}
trap nettoyer EXIT

test "$(docker image inspect -f '{{.Config.User}}' "$image")" = "1000:1000"
docker run --rm --entrypoint sh "$image" -c \
  '! ldd /app/comicrust-web /app/lib/libpdfium.so | grep "not found"'

docker run -d --name "$nom" --user 1234:1234 --cap-drop ALL --security-opt no-new-privileges \
  --health-interval 2s -p 127.0.0.1:18080:8080 \
  -v "$dossier/data:/data" -v "$dossier/bd:/bd:ro" -v "$dossier/extraction:/extraction" "$image" > /dev/null

etat=""
for _ in $(seq 1 30); do
  etat="$(docker inspect -f '{{.State.Health.Status}}' "$nom")"
  [ "$etat" = healthy ] && break
  sleep 2
done
test "$etat" = healthy || { echo "::error::conteneur non sain (état : $etat)"; exit 1; }

curl -fsS http://127.0.0.1:18080/sante; echo
curl -fsS http://127.0.0.1:18080/ | grep -qi '<!doctype html'
curl -fsS http://127.0.0.1:18080/api/etat-initial; echo

# Arrêt propre : le serveur doit s'arrêter seul (137 = tué après le délai).
docker stop -t 15 "$nom" > /dev/null
test "$(docker inspect -f '{{.State.ExitCode}}' "$nom")" != 137 || { echo "::error::arrêt non propre"; exit 1; }
