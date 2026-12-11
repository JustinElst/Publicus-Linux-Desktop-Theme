#!/usr/bin/env bash
# Makes the wallpapers the app carries and the packs it gets from GitHub.
#
#   packaging/wallpaper-packs.sh <pictures> [<release>]
#
# <pictures> holds one folder per height, named after it: 1080, 1440, 2160,
# 2880 and 4320. Each holds the sixteen pictures at that height, 16:9:
# publicus-<scene>-noordzee.jpg and publicus-<scene>-polderlicht.jpg.
# <release> is the tag the packs are published under (default: wallpapers-1).
#
# It writes:
#   app/assets/wallpaper/builtin/   the 1080 pictures, built into the app
#   app/assets/wallpaper/thumbs/    small ones for the app's window
#   app/assets/wallpaper/packs.toml the packs and their checksums
#   dist/wallpapers/*.tar           one pack per larger height
#
# The app only takes a pack whose checksum is in packs.toml, so the packs
# have to be published before a version of the app that lists them is:
#
#   gh release create <release> --latest=false --title "Wallpapers" \
#       --notes "The wallpapers the Publicus Theme app gets for larger screens." \
#       dist/wallpapers/*.tar
#
# --latest=false matters: updaters ask for the latest release and expect the
# app there. Pictures that change get a new <release>; a published pack is
# never replaced, because versions of the app that are out know its checksum.
#
# Needs ImageMagick 7 (magick) and GNU tar.
set -euo pipefail

src=${1:?usage: packaging/wallpaper-packs.sh <pictures> [<release>]}
release=${2:-wallpapers-1}
root=$(cd "$(dirname "$0")/.." && pwd)
assets=$root/app/assets/wallpaper
out=$root/dist/wallpapers

scenes=(canvas run builder timeline portal agent answer search)
sides=(noordzee polderlicht)
# height:name, the name being what the settings file calls the size
sizes=(1440:1440p 2160:4k 2880:5k 4320:8k)

check() { # <folder> <height>: all sixteen, at the size the folder says
    local folder=$1 height=$2 width=$(($2 * 16 / 9)) scene side file
    for scene in "${scenes[@]}"; do
        for side in "${sides[@]}"; do
            file=$folder/publicus-$scene-$side.jpg
            [ -f "$file" ] || { echo "missing: $file" >&2; exit 1; }
            [ "$(magick identify -format '%m %wx%h' "$file")" = "JPEG ${width}x$height" ] ||
                { echo "$file is not a JPEG of ${width}x$height" >&2; exit 1; }
        done
    done
    [ "$(find "$folder" -maxdepth 1 -type f | wc -l)" -eq 16 ] ||
        { echo "$folder holds more than the sixteen pictures" >&2; exit 1; }
}

check "$src/1080" 1080
rm -rf "$assets/builtin" "$assets/thumbs"
mkdir -p "$assets/builtin" "$assets/thumbs" "$out"
cp "$src/1080"/publicus-*.jpg "$assets/builtin/"
for file in "$assets/builtin"/publicus-*.jpg; do
    magick "$file" -resize 768x432 -quality 86 -strip "$assets/thumbs/$(basename "$file")"
done

{
    echo "# Written by packaging/wallpaper-packs.sh: the packs of larger wallpapers on"
    echo "# GitHub. The app takes only these files, each by its size and checksum."
    echo "release = \"$release\""
} > "$assets/packs.toml"

for size in "${sizes[@]}"; do
    height=${size%%:*} name=${size##*:}
    [ -d "$src/$height" ] || { echo "no $src/$height: no $name pack"; continue; }
    check "$src/$height" "$height"
    file=Publicus_Wallpapers-$name.tar
    # The same pictures give the same pack, byte for byte.
    tar --format=ustar --sort=name --owner=0 --group=0 --numeric-owner --mode=0644 \
        --mtime='2026-01-01 00:00:00Z' -cf "$out/$file" -C "$src/$height" \
        $(cd "$src/$height" && printf '%s\n' publicus-*.jpg | sort)
    {
        echo
        echo "[[pack]]"
        echo "name = \"$name\""
        echo "height = $height"
        echo "file = \"$file\""
        echo "bytes = $(stat -c %s "$out/$file")"
        echo "sha256 = \"$(sha256sum "$out/$file" | cut -d' ' -f1)\""
    } >> "$assets/packs.toml"
    echo "$file: $(du -h "$out/$file" | cut -f1)"
done
echo "built-in: $(du -sh "$assets/builtin" | cut -f1), thumbs: $(du -sh "$assets/thumbs" | cut -f1)"
echo "packs are in $out, for release $release"
