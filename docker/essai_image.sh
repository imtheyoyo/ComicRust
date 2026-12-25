#!/usr/bin/env bash
# Essai d'une image construite (CI) : bibliothèques présentes, utilisateur non root quelconque,
# état de santé, front et API servis, scripts Python enfermés. Usage : docker/essai_image.sh <image>
set -euo pipefail
image="$1"
nom="comicrust-essai-$$"
dossier="$(mktemp -d)"
mkdir "$dossier/data" "$dossier/bd" "$dossier/extraction" "$dossier/scripts"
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

# Scripts fournis lisibles, Pillow avec WebP, certificats.
docker run --rm --user 1234:1234 --entrypoint python3 "$image" -I -c '
import os, ssl
from PIL import features
assert features.check("webp"), "Pillow sans WebP"
assert ssl.create_default_context().cert_store_stats()["x509_ca"] > 0, "certificats absents"
assert os.path.isfile("/app/scripts/exemples/library_organizer.py"), "scripts fournis absents"'

docker run -d --name "$nom" --user 1234:1234 --cap-drop ALL --security-opt no-new-privileges \
  --health-interval 2s -p 127.0.0.1:18080:8080 \
  -v "$dossier/data:/data" -v "$dossier/bd:/bd:ro" -v "$dossier/extraction:/extraction" \
  -v "$dossier/scripts:/scripts:ro" -e COMICRUST_SCRIPTS_ACTIFS=1 "$image" > /dev/null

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

# Le serveur a essayé Python dans son enceinte au démarrage. Même essai à la main : /data est fermé au script.
docker logs "$nom" 2>&1 | grep -q "Scripts Python activés pour les administrateurs" \
  || { echo "::error::scripts Python indisponibles dans l'image"; exit 1; }
# Un lot de scripts mis à jour (/data/serveur/scripts-maj/<lot>) est ouvert, lui seul et en lecture.
politique='{"enfermer":true,"lecture":["/app/scripts"],"lot":"/data/serveur/scripts-maj/1-a","livres":["/bd"],"ecrire_livres":false,
  "travail":"/data/essai","module":"/data/essai/python","memoire":2147483648}'
docker exec "$nom" mkdir -p /data/essai /data/serveur/scripts-maj/1-a
docker exec "$nom" /app/comicrust-web --lancer-script "$politique" /usr/bin/python3 -I -c '
import os
from PIL import Image
for c in ("/data/serveur", "/data/serveur/scripts-maj", "/proc", "/run"):
    try:
        os.listdir(c)
    except PermissionError:
        continue
    raise SystemExit("permis : " + c)
os.listdir("/bd"), os.listdir("/app/scripts/exemples")
os.listdir("/data/serveur/scripts-maj/1-a")
try:
    open("/data/serveur/scripts-maj/1-a/a", "w")
    raise SystemExit("écriture permise dans le lot de scripts")
except PermissionError:
    pass
open("/data/essai/a", "w").write("x")
print("enceinte vérifiée")' | grep -q "enceinte vérifiée" || { echo "::error::enceinte des scripts en défaut"; exit 1; }

# Arrêt propre : le serveur doit s'arrêter seul (137 = tué après le délai).
docker stop -t 15 "$nom" > /dev/null
test "$(docker inspect -f '{{.State.ExitCode}}' "$nom")" != 137 || { echo "::error::arrêt non propre"; exit 1; }
