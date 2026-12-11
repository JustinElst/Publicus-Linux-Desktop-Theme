#!/usr/bin/env python3
"""Turn Inter's cv05 and cv08 on for good (design system rule TY-03).

The window's toolkit cannot switch OpenType features on, so the alternates
are made the default glyphs: cv05 gives l a tail, cv08 gives I serifs, and
Il1 become three different shapes. `calt` is contextual and cannot be baked.

    python3 bake-features.py Inter-Variable-original.ttf Inter-Variable.ttf

Needs fontTools (pip install fonttools).
"""
import sys

from fontTools.ttLib import TTFont

FEATURES = ("cv05", "cv08")


def substitutions(font, tag):
    """The single substitutions of one feature: {glyph: alternate}."""
    gsub = font["GSUB"].table
    found = {}
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag != tag:
            continue
        for index in record.Feature.LookupListIndex:
            lookup = gsub.LookupList.Lookup[index]
            for subtable in lookup.SubTable:
                if hasattr(subtable, "ExtSubTable"):
                    subtable = subtable.ExtSubTable
                if hasattr(subtable, "mapping"):
                    found.update(subtable.mapping)
    return found


def main(source, target):
    font = TTFont(source)
    swap = {}
    for tag in FEATURES:
        found = substitutions(font, tag)
        if not found:
            sys.exit(f"{source} has no {tag} feature")
        swap.update(found)
    changed = 0
    for table in font["cmap"].tables:
        if not table.isUnicode():
            continue
        for code, glyph in list(table.cmap.items()):
            if glyph in swap:
                table.cmap[code] = swap[glyph]
                changed += 1
    font.save(target)
    print(f"{target}: {len(swap)} alternates, {changed} character mappings changed")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
