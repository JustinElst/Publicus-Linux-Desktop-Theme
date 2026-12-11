#!/usr/bin/env bash
# Makes the Publicus image assets from the green Catppuccin ones:
#
#   gnome-shell/theme-Publicus   the switch and checkbox drawings, in ink
#   cinnamon/theme-Publicus      the same for Cinnamon, and its green marks
#   gtk/assets-Publicus          GTK 3's marked sliders and selection checkboxes, in ink
#
# Run it again after the green assets change upstream. Needs ImageMagick.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

# Catppuccin's green and surfaces, and what Publicus puts there.
green_night='#9ece6a' green_day='#587539'
go_night='#3dcb7a' go_day='#0e7a3e'       # action.primary
ink_night='#e7ecf0' ink_day='#14202b'     # text.default: chosen is ink
panel_night='#131d25' panel_day='#ffffff' # surface.panel

for kind in gnome-shell cinnamon; do
	rm -rf "$kind/theme-Publicus"
	cp -r "$kind/theme-Green" "$kind/theme-Publicus"
	for file in "$kind"/theme-Publicus/*.svg; do
		case "$(basename "$file")" in
		# On and ticked are chosen things, and chosen is ink.
		toggle-on* | checkbox* | radiobutton*) night=$ink_night day=$ink_day ;;
		*) night=$go_night day=$go_day ;;
		esac
		sed -i -e "s/$green_night/$night/gI" -e "s/$green_day/$day/gI" -e 's/#1a1b26/#0a0f13/gI' "$file"
	done
done

rm -rf gtk/assets-Publicus
mkdir gtk/assets-Publicus
for file in gtk/assets-Green/*.png; do
	out="gtk/assets-Publicus/$(basename "$file")"
	case "$file" in
	*-dark*) ink=$ink_night panel=$panel_night ;;
	*) ink=$ink_day panel=$panel_day ;;
	esac
	magick "$file" -alpha on -channel RGB \
		-fuzz 22% -fill "$ink" -opaque "$green_night" -opaque "$green_day" \
		-fuzz 4% -fill "$panel" -opaque '#313244' -opaque '#eff1f5' -opaque '#141b0e' \
		+channel -strip "$out"
done
echo "gnome-shell/theme-Publicus, cinnamon/theme-Publicus, gtk/assets-Publicus ($(ls gtk/assets-Publicus | wc -l) files)"
