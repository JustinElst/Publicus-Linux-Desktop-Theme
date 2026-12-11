#!/usr/bin/env bash
# Builds the Publicus desktop theme into a folder.
#
#   build.sh --dest DIR [--name NAME]
#
# Writes NAME-Dark and NAME-Light (GTK 2, 3 and 4, GNOME Shell, Cinnamon,
# Metacity, xfwm4, Plank) and their -hdpi and -xhdpi twins for xfwm4.
# Needs sassc. The Publicus app runs this with its own Sass compiler.
set -Eeuo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="$HERE/src"
SASSC=(sassc -M -t expanded)

dest=
name=Publicus
while [[ $# -gt 0 ]]; do
	case "$1" in
	-d | --dest) dest="$2"; shift 2 ;;
	-n | --name) name="$2"; shift 2 ;;
	-h | --help) sed -n '2,8s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"; exit 0 ;;
	*) echo "build.sh: unknown option '$1' (try --help)" >&2; exit 1 ;;
	esac
done
[[ -n "$dest" ]] || { echo "build.sh: --dest DIR is required" >&2; exit 1; }
command -v sassc >/dev/null || { echo "build.sh: sassc is not installed" >&2; exit 1; }
mkdir -p "$dest"
dest="$(cd "$dest" && pwd)"

# The GNOME Shell stylesheet differs per shell version; take the installed one.
shell_version=48
if command -v gnome-shell >/dev/null; then
	shell_version="$(gnome-shell --version | cut -d ' ' -f 3 | cut -d . -f 1)"
fi
widgets=3-28
for known in 40 42 44 46 47 48 49; do
	[[ "$shell_version" -ge "$known" ]] && widgets="$known-0"
done

# The stylesheets import these two copies, so the settings in _tweaks.scss
# and the shell version reach every file.
cp -f "$SRC/sass/_tweaks.scss" "$SRC/sass/_tweaks-temp.scss"
cp -f "$SRC/sass/gnome-shell/_common.scss" "$SRC/sass/gnome-shell/_common-temp.scss"
sed -i "/\widgets/s/40-0/$widgets/" "$SRC/sass/gnome-shell/_common-temp.scss"
# Only these two sets bring their own rules for extensions.
if [[ "$widgets" == 3-28 || "$widgets" == 49-0 ]]; then
	sed -i "/\extensions/s/40-0/$widgets/" "$SRC/sass/gnome-shell/_common-temp.scss"
fi

build() {
	local mode="$1"                    # Dark or Light
	local theme="$name-$mode"
	local out="$dest/$theme"
	local dark= light=                 # suffixes of the files that exist per mode
	[[ "$mode" == Dark ]] && dark=-Dark
	[[ "$mode" == Light ]] && light=-Light

	echo "Building $out"
	rm -rf "$out" "$out-hdpi" "$out-xhdpi"
	mkdir -p "$out"

	cat >"$out/index.theme" <<-INDEX
		Type=X-GNOME-Metatheme
		[Desktop Entry]
		Name=$theme
		Comment=The Publicus look, built on Catppuccin GTK Theme
		Encoding=UTF-8

		[X-GNOME-Metatheme]
		GtkTheme=$theme
		MetacityTheme=$theme
		ButtonLayout=close,minimize,maximize:menu
	INDEX

	# GNOME Shell
	mkdir -p "$out/gnome-shell"
	cp "$SRC/main/gnome-shell/pad-osd.css" "$out/gnome-shell"
	"${SASSC[@]}" "$SRC/main/gnome-shell/gnome-shell-$mode.scss" "$out/gnome-shell/gnome-shell.css"
	cp -r "$SRC/assets/gnome-shell/common-assets" "$out/gnome-shell/assets"
	cp "$SRC/assets/gnome-shell/assets$dark/"*.svg "$out/gnome-shell/assets"
	cp "$SRC/assets/gnome-shell/theme-Publicus/"*.svg "$out/gnome-shell/assets"
	for file in no-events process-working no-notifications; do
		ln -s "assets/$file.svg" "$out/gnome-shell/$file.svg"
	done

	# GTK 2: the Publicus colours, with Catppuccin's green images
	mkdir -p "$out/gtk-2.0"
	cp "$SRC/main/gtk-2.0/common/"*.rc "$out/gtk-2.0"
	cp "$SRC/main/gtk-2.0/gtkrc-Publicus-$mode" "$out/gtk-2.0/gtkrc"
	cp -r "$SRC/assets/gtk-2.0/assets-common$dark" "$out/gtk-2.0/assets"
	cp "$SRC/assets/gtk-2.0/assets-Green$dark/"*.png "$out/gtk-2.0/assets"

	# GTK 3
	mkdir -p "$out/gtk-3.0"
	cp -r "$SRC/assets/gtk/assets-Publicus" "$out/gtk-3.0/assets"
	cp -r "$SRC/assets/gtk/scalable" "$out/gtk-3.0/assets"
	cp "$SRC/assets/gtk/thumbnails/thumbnail-Green$dark.png" "$out/gtk-3.0/thumbnail.png"
	"${SASSC[@]}" "$SRC/main/gtk-3.0/gtk-$mode.scss" "$out/gtk-3.0/gtk.css"
	"${SASSC[@]}" "$SRC/main/gtk-3.0/gtk-Dark.scss" "$out/gtk-3.0/gtk-dark.css"

	# GTK 4 and libadwaita
	mkdir -p "$out/gtk-4.0"
	cp -r "$SRC/assets/gtk/scalable" "$out/gtk-4.0/assets"
	cp "$SRC/assets/gtk/thumbnails/thumbnail-Green$dark.png" "$out/gtk-4.0/thumbnail.png"
	"${SASSC[@]}" "$SRC/main/gtk-4.0/gtk-$mode.scss" "$out/gtk-4.0/gtk.css"
	"${SASSC[@]}" "$SRC/main/gtk-4.0/gtk-Dark.scss" "$out/gtk-4.0/gtk-dark.css"

	# Cinnamon
	mkdir -p "$out/cinnamon"
	cp -r "$SRC/assets/cinnamon/common-assets" "$out/cinnamon/assets"
	cp "$SRC/assets/cinnamon/assets$dark/"*.svg "$out/cinnamon/assets"
	cp "$SRC/assets/cinnamon/theme-Publicus/"*.svg "$out/cinnamon/assets"
	"${SASSC[@]}" "$SRC/main/cinnamon/cinnamon-$mode.scss" "$out/cinnamon/cinnamon.css"
	cp "$SRC/assets/cinnamon/thumbnails/thumbnail-Green-$mode.png" "$out/cinnamon/thumbnail.png"

	# Metacity
	mkdir -p "$out/metacity-1"
	cp "$SRC/main/metacity-1/metacity-theme-3-$mode.xml" "$out/metacity-1/metacity-theme-3.xml"
	cp -r "$SRC/assets/metacity-1/assets" "$out/metacity-1/assets"
	cp "$SRC/assets/metacity-1/thumbnail$dark.png" "$out/metacity-1/thumbnail.png"
	ln -s metacity-theme-3.xml "$out/metacity-1/metacity-theme-1.xml"
	ln -s metacity-theme-3.xml "$out/metacity-1/metacity-theme-2.xml"

	# xfwm4, in three sizes
	local size offset
	for size in '' -hdpi -xhdpi; do
		mkdir -p "$out$size/xfwm4"
		cp "$SRC/assets/xfwm4/assets$light$size/"*.png "$out$size/xfwm4"
		cp "$SRC/main/xfwm4/themerc$light" "$out$size/xfwm4/themerc"
		case "$size" in
		-hdpi) offset=9 ;;
		-xhdpi) offset=12 ;;
		*) continue ;;
		esac
		sed -i "s/button_offset=6/button_offset=$offset/" "$out$size/xfwm4/themerc"
	done

	# Plank
	mkdir -p "$out/plank"
	cp -r "$SRC/main/plank/theme-$mode/"* "$out/plank"
}

build Dark
build Light
echo "Done."
