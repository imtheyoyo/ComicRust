# Image de la version Docker de ComicRust (serveur web `comicrust-web`), linux/amd64 seulement.
# Construction, depuis la racine du dépôt :  docker build -f docker/Dockerfile -t comicrust:essai .
# (le contexte est filtré par .dockerignore, liste blanche).

ARG NODE_VERSION=22
ARG RUST_VERSION=1.97
# Même version de Debian pour la compilation Rust et l'exécution : même glibc.
ARG DEBIAN=trixie

# ── 1. Front (Svelte + Vite), mode web ───────────────────────────────────────────────────────────
FROM node:${NODE_VERSION}-${DEBIAN}-slim AS front
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
# Le front lit les thèmes livrés hors de frontend/ (import.meta.glob).
COPY crates/comicrust-tauri/themes /src/crates/comicrust-tauri/themes
# Script `build:web` de package.json s'il existe, sinon `vite build --mode web` vers dist-web.
RUN if node -e "process.exit(require('./package.json').scripts['build:web'] ? 0 : 1)"; then \
      npm run build:web; \
    else \
      npx vite build --mode web --outDir dist-web --emptyOutDir; \
    fi \
 && test -f dist-web/index.html

# ── 2. PDFium (version : fichier PDFIUM_TAG ; empreinte : docker/pdfium-linux-x64.sha256) ────────
FROM debian:${DEBIAN}-slim AS pdfium
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /tmp/pdfium
COPY PDFIUM_TAG docker/pdfium-linux-x64.sha256 ./
# Une empreinte différente (archive altérée, ou PDFIUM_TAG changé sans elle) arrête la construction.
RUN tag="$(tr -d '[:space:]' < PDFIUM_TAG)" \
 && curl -sSfL --retry 3 -o pdfium-linux-x64.tgz \
      "https://github.com/bblanchon/pdfium-binaries/releases/download/${tag}/pdfium-linux-x64.tgz" \
 && sha256sum -c pdfium-linux-x64.sha256 \
 && mkdir /pdfium \
 && tar -xzf pdfium-linux-x64.tgz -C /pdfium

# ── 3. Serveur (Rust) ────────────────────────────────────────────────────────────────────────────
FROM rust:${RUST_VERSION}-${DEBIAN} AS serveur
# cmake : aws-lc-sys (TLS). Les formats d'archives (ZIP, RAR, 7z, TAR, DjVu) sont compilés dans le
# binaire (unrar-ng en C++) : aucun outil externe n'est nécessaire à l'exécution.
RUN apt-get update \
 && apt-get install -y --no-install-recommends cmake \
 && rm -rf /var/lib/apt/lists/*
# Commit court inscrit dans le binaire (crates/comicrust-tauri/build.rs) ; facultatif.
ARG GITHUB_SHA=""
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo ./.cargo
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    GITHUB_SHA="${GITHUB_SHA}" cargo build --release --locked -p comicrust-web \
 && install -D -s target/release/comicrust-web /sortie/comicrust-web

# ── 4. Exécution ─────────────────────────────────────────────────────────────────────────────────
FROM debian:${DEBIAN}-slim
# curl : HEALTHCHECK ; tini : PID 1 (signaux d'arrêt) ; tzdata : variable TZ ; python3 et python3-pil (Pillow, WebP
# compris) : scripts Python, désactivés par défaut.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl python3 python3-pil tini tzdata libstdc++6 \
 && rm -rf /var/lib/apt/lists/* \
 && install -d -o 1000 -g 1000 /data /extraction \
 && install -d /bd /scripts

COPY --from=serveur /sortie/comicrust-web /app/comicrust-web
COPY --from=front /src/frontend/dist-web /app/web
COPY --from=pdfium /pdfium/lib/libpdfium.so /app/lib/libpdfium.so
# Scripts fournis, jamais modifiés ici : une mise à jour demandée dans l'interface va dans /data.
COPY scripts-exemples /app/scripts
COPY licences /app/licences
COPY --from=pdfium /pdfium/LICENSE /app/licences/PDFium-LICENSE.txt

# Variables : docs/docker/API.md, section 7.
ENV COMICRUST_DATA=/data \
    COMICRUST_ECOUTE=0.0.0.0:8080 \
    COMICRUST_BIBLIOTHEQUES=/bd \
    COMICRUST_EXTRACTION=/extraction \
    COMICRUST_ECRITURE_BIBLIOTHEQUE=0 \
    COMICRUST_SCRIPTS_ACTIFS=0 \
    COMICRUST_SCRIPTS=/scripts \
    COMICRUST_SCRIPTS_FOURNIS=/app/scripts \
    COMICRUST_PYTHON=/usr/bin/python3 \
    COMICRUST_STATIQUE=/app/web \
    PDFIUM_DYNAMIC_LIB_PATH=/app/lib \
    HOME=/tmp

# Compte non root par défaut ; le compose impose `user: "${PUID}:${PGID}"`.
USER 1000:1000
WORKDIR /app
VOLUME ["/data"]
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS -o /dev/null "http://127.0.0.1:${COMICRUST_ECOUTE##*:}/sante" || exit 1
ENTRYPOINT ["/usr/bin/tini", "--", "/app/comicrust-web"]
