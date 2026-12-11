#!/usr/bin/env bash
# Builds the AppImage into dist/. It holds the app, the theme source and the
# icon sources, so it runs on a machine with nothing else installed.
#
#   packaging/build-appimage.sh                 build dist/Publicus_Theme-<version>-<arch>.AppImage
#   packaging/build-appimage.sh --appdir-only   stop after assembling dist/AppDir
#
# The last step needs appimagetool. It is taken from $APPIMAGETOOL or PATH, or
# downloaded from the AppImage project's releases into dist/tools/.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dist="$repo/dist"
appdir="$dist/AppDir"
share="$appdir/usr/share/publicus"
arch="$(uname -m)"
version="$(tr -d '[:space:]' <"$repo/version.txt")"
tool_url="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"

cd "$repo"
if [ ! -f sources/morewaita/index.theme ] || [ ! -f sources/papirus-icon-theme/Papirus/index.theme ] || [ ! -f sources/papirus-folders/papirus-folders ]; then
	git submodule update --init --depth 1
fi

. "$repo/packaging/env.sh"
echo "==> Building the app"
(cd app && cargo build --release --locked)

echo "==> Assembling $appdir"
rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$share/sources/morewaita" "$share/sources/papirus-icon-theme" \
	"$share/sources/papirus-folders" "$share/licenses" \
	"$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/scalable/apps"
install -m 755 app/target/release/publicus "$appdir/usr/bin/publicus"
ln -s usr/bin/publicus "$appdir/AppRun"

cp publicus.toml "$share/"
mkdir "$share/themes"
cp -a themes/build.sh themes/src "$share/themes/"
rm -f "$share"/themes/src/sass/*-temp.scss "$share"/themes/src/sass/gnome-shell/*-temp.scss
cp -a sources/morewaita/16x16 sources/morewaita/scalable sources/morewaita/symbolic sources/morewaita/index.theme \
	"$share/sources/morewaita/"

for theme in Papirus Papirus-Dark Papirus-Light; do
	cp -a "sources/papirus-icon-theme/$theme" "$share/sources/papirus-icon-theme/"
done
cp sources/papirus-folders/papirus-folders "$share/sources/papirus-folders/"

# Which commits the bundled sources are, shown by `publicus status`.
for name in morewaita papirus-icon-theme papirus-folders; do
	echo "$name $(git -C "sources/$name" rev-parse HEAD)"
done >"$share/sources/VERSIONS"

# The licences of everything bundled travel with it.
cp LICENSE "$share/licenses/Catppuccin-GTK-Theme-GPL-3.0.txt"
cp sources/morewaita/LICENSE "$share/licenses/MoreWaita-GPL-3.0.txt"
cp sources/morewaita/AUTHORS "$share/licenses/MoreWaita-AUTHORS.txt"
cp sources/papirus-icon-theme/LICENSE "$share/licenses/papirus-icon-theme-GPL-3.0.txt"
cp sources/papirus-icon-theme/AUTHORS "$share/licenses/papirus-icon-theme-AUTHORS.txt"
cp sources/papirus-folders/LICENSE "$share/licenses/papirus-folders-MIT.txt"
cp app/assets/icons/LICENSE-lucide.txt "$share/licenses/lucide-ISC.txt"
cp app/assets/fonts/OFL-Inter.txt app/assets/fonts/OFL-IBMPlexMono.txt "$share/licenses/"
"$appdir/usr/bin/publicus" credits >"$share/licenses/CREDITS.txt"

cp packaging/nl.publicus.Theme.desktop "$appdir/"
cp packaging/nl.publicus.Theme.desktop "$appdir/usr/share/applications/"
cp packaging/nl.publicus.Theme.svg "$appdir/"
cp packaging/nl.publicus.Theme.svg "$appdir/usr/share/icons/hicolor/scalable/apps/"
ln -s nl.publicus.Theme.svg "$appdir/.DirIcon"
echo "    $(du -sh "$appdir" | cut -f1) in $(find "$appdir" | wc -l) files"

[ "${1:-}" = "--appdir-only" ] && exit 0

tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [ -z "$tool" ]; then
	tool="$dist/tools/appimagetool-$arch.AppImage"
	if [ ! -x "$tool" ]; then
		echo "==> Downloading appimagetool"
		mkdir -p "$dist/tools"
		curl -sSfL -o "$tool" "$tool_url"
		chmod +x "$tool"
	fi
fi

echo "==> Packing"
output="$dist/Publicus_Theme-$version-$arch.AppImage"
# The update information lets AppImage updaters (Gear Lever, AppImageUpdate)
# find newer releases; writing it needs zsyncmake.
update=()
if command -v zsyncmake >/dev/null; then
	update=(-u "gh-releases-zsync|JustinElst|Publicus-Linux-Desktop-Theme|latest|Publicus_Theme-*-$arch.AppImage.zsync")
fi
# Packed under another name and moved into place: an AppImage that is open
# cannot be written over, but it can be replaced.
(cd "$dist" && ARCH="$arch" VERSION="$version" "$tool" --appimage-extract-and-run "${update[@]}" "$appdir" "$output.new")
mv -f "$output.new" "$output"
echo "==> $output ($(du -h "$output" | cut -f1))"
