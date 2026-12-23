#!/usr/bin/env bash
# Transforma o .deb de app/dist/instaladores num AppImage (x86_64). Rode depois de `pnpm app:package --formats deb`.
set -euo pipefail
cd "$(dirname "$0")/../app"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
deb="dist/instaladores/foz_${version}_amd64.deb"
out="dist/instaladores/foz_${version}_x86_64.AppImage"
[ -f "$deb" ] || { echo "Falta $deb: rode antes pnpm app:package --formats deb" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

download() { # url sha256 destino
  curl -fsSL --retry 3 -o "$3" "$1"
  echo "$2  $3" | sha256sum --check --quiet
}
download https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
  ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$work/appimagetool"
download https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
  2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$work/runtime"
chmod +x "$work/appimagetool"

dpkg-deb -x "$deb" "$work/AppDir"
install -m 755 assets/AppRun "$work/AppDir/AppRun"
cp "$work/AppDir/usr/share/applications/foz.desktop" "$work/AppDir/"
cp assets/icon-256.png "$work/AppDir/foz.png"
cp assets/icon-256.png "$work/AppDir/.DirIcon"

# Sem depender do FUSE na máquina do build.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" "$work/AppDir" "$out"
echo "$out"
