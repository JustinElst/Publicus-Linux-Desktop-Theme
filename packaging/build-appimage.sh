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
tool_url="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"

cd "$repo"
if [ ! -f sources/morewaita/index.theme ] || [ ! -f sources/papirus-icon-theme/Papirus/index.theme ] || [ ! -f sources/papirus-folders/papirus-folders ]; then
	git submodule update --init --depth 1
fi

. "$repo/packaging/env.sh"
echo "==> Building the app"
(cd app && cargo build --release --locked)
# The version the app itself reports: the release, or the release it comes
# after with the commit (app/build.rs).
version="$(app/target/release/publicus --version | cut -d" " -f2)"

echo "==> Assembling $appdir"
rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$share/sources/morewaita" "$share/sources/papirus-icon-theme" \
	"$share/sources/papirus-folders" "$share/licenses" \
	"$appdir/usr/share/applications" "$appdir/usr/share/metainfo" \
	"$appdir/usr/share/icons/hicolor/scalable/apps" "$appdir/usr/share/icons/hicolor/256x256/apps"
install -m 755 app/target/release/publicus "$appdir/usr/bin/publicus"
ln -s usr/bin/publicus "$appdir/AppRun"

cp publicus.toml "$share/"
mkdir "$share/themes"
cp -a themes/build.sh themes/src "$share/themes/"
rm -f "$share"/themes/src/sass/*-temp.scss "$share"/themes/src/sass/gnome-shell/*-temp.scss
cp -a sources/morewaita/16x16 sources/morewaita/scalable sources/morewaita/symbolic sources/morewaita/index.theme \
	"$share/sources/morewaita/"
# The Publicus symbolic icons and the list of Adwaita icons that go with them.
mkdir -p "$share/icons"
cp -a icons/symbolic icons/from-adwaita.toml "$share/icons/"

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
# appimagetool looks for the older file name.
cp packaging/nl.publicus.Theme.metainfo.xml "$appdir/usr/share/metainfo/nl.publicus.Theme.appdata.xml"
cp packaging/nl.publicus.Theme.svg "$appdir/usr/share/icons/hicolor/scalable/apps/"
cp packaging/nl.publicus.Theme.png "$appdir/usr/share/icons/hicolor/256x256/apps/"
# The icon of the AppImage itself has to be a PNG (made from the SVG with
# `magick -background none -density 384 nl.publicus.Theme.svg -resize 256x256`).
cp packaging/nl.publicus.Theme.png "$appdir/"
ln -s nl.publicus.Theme.png "$appdir/.DirIcon"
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
# The update information tells AppImage updaters (Gear Lever,
# AppImageUpdate) where newer versions are: the releases of the GitHub
# repository. It is written into every build. The .zsync file that goes
# with a release is only made where zsyncmake is installed, as it is on
# the release build.
update=(-u "gh-releases-zsync|JustinElst|Publicus-Linux-Desktop-Theme|latest|Publicus_Theme-*-$arch.AppImage.zsync")
# Packed in a folder of its own and moved into place: an AppImage that is
# open cannot be written over, but it can be replaced. appimagetool makes
# the .zsync file that goes with a release next to it.
pack="$dist/.pack"
rm -rf "$pack" && mkdir -p "$pack"
(cd "$pack" && ARCH="$arch" VERSION="$version" "$tool" --appimage-extract-and-run "${update[@]}" "$appdir" "$(basename "$output")")
mv -f "$pack"/* "$dist/"
rmdir "$pack"
echo "==> $output ($(du -h "$output" | cut -f1))"
