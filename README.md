# Publicus desktop theme

One app that gives a Linux desktop the Publicus look: a theme for GTK apps, GNOME Shell and Cinnamon drawn to the Publicus design system, icons with folders in Publicus green, the Inter font, colours for the terminal and Firefox, a wallpaper, and the desktop settings that switch them on. The theme follows the desktop's light/dark switch, and **Remove** puts everything back as it was.

![The Publicus Theme app](app/docs/window-night.png)

The theme is built on Catppuccin GTK Theme, and the icons are Adwaita with MoreWaita, or Papirus: other people's work. See [Credits](#credits).

## Install

Download `Publicus_Theme-<version>-x86_64.AppImage` from the [releases page](https://github.com/JustinElst/Publicus-Linux-Desktop-Theme/releases), make it executable and open it:

```bash
chmod +x Publicus_Theme-*.AppImage
./Publicus_Theme-*.AppImage
```

Pick night or day, pick the icons, and press **Install the theme**. Nothing else has to be installed first: the app carries the theme source, a Sass compiler and the icons. [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever) adds it to the app grid.

### Updates

The window shows the version it is, and when a newer release is out it says so beside it: **Update to …** downloads that release and puts it in this AppImage's place, **Restart for …** opens it. `publicus update` does the same from a terminal. Gear Lever and other AppImage updaters work as well: the AppImage says of itself that its releases are on GitHub, so there is nothing to fill in.

The app asks GitHub once, when its window opens, what the latest release is (`PUBLICUS_NO_UPDATE_CHECK=1` switches that off); nothing is downloaded until you ask. An update is only taken over HTTPS from this repository's releases, has to match the size and SHA-256 that GitHub states for it, and is started once to say its version before it replaces anything. If any of that fails, the app you have stays as it is.

The only other thing the app downloads is the wallpapers for a screen larger than 1920 × 1080, during an install. A pack is only taken over HTTPS from this repository's releases and only when its size and SHA-256 are the ones this version of the app was built with (`app/assets/wallpaper/packs.toml`); a pack holds the sixteen pictures and nothing else. Without a connection the install goes on with the pictures the app carries. `size = "1080p"` under `[wallpaper]` in the settings file keeps it from downloading at all, and `PUBLICUS_WALLPAPER_PACKS=<folder>` reads the packs from a folder instead.

Releases can be signed. When the app is built with a signing key (`packaging/release-signing.pub`), it only updates to a release whose checksum file is signed with that key, and the release workflow signs every release with the secret half, kept in the repository secret `RELEASE_SIGNING_KEY`. `packaging/make-signing-key.sh` makes the key. To check a download by hand: `openssl pkeyutl -verify -pubin -inkey key.pem -rawin -in Publicus_Theme-….AppImage.sha256 -sigfile Publicus_Theme-….AppImage.sha256.sig`, with `key.pem` holding the key from that file, and then `sha256sum -c Publicus_Theme-….AppImage.sha256`. Without a signing key, what an update trusts is GitHub and this repository.

Install does five things, each of which can be switched off in the window:

| Part | What happens |
|---|---|
| Theme | Builds `Publicus-Dark` and `Publicus-Light` into `~/.themes` and links `~/.config/gtk-4.0` (and `gtk-3.0`) to it, so libadwaita apps use it too. Files of your own in those folders are moved to `~/.local/state/publicus/`, not deleted. Builds that an earlier version made under another name, such as `Publicus-Green-Dark`, are removed. |
| Icons | Installs the icon set you chose into `~/.local/share/icons`, with every folder in the two greens of the Publicus mark. **MoreWaita** keeps GNOME's own Adwaita icons and adds MoreWaita's icons for some 1,500 more apps in the same style (as one icon theme, `Publicus`); the small one-colour icons in buttons, menus and sidebars are Publicus's own there, 490 of them drawn from Publicus icon set P, the battery, volume, network and bluetooth states in the top bar among them. **Papirus** redraws nearly every app icon in its own flat style. The set that is not chosen is removed again. |
| Desktop settings | Selects the theme, the icons and dark or light mode (GNOME and other desktops that use `gsettings`), and the theme for GNOME Shell when the User Themes extension is on. Installs Inter and makes it the interface font, at the size the desktop had. Gives Ptyxis, GNOME's terminal, a Publicus palette, and Firefox the Publicus colours for its window and its own pages (stylesheets of your own in a Firefox profile stay; restart Firefox to see it). Starts a small user service, `publicus-follow-mode`, that keeps all of this in step with the light/dark switch. |
| Flatpak | Lets Flatpak apps read `~/.themes` and, read-only, `~/.config/gtk-4.0` and `~/.config/gtk-3.0`, so they find the theme the way other apps do. It does not set `GTK_THEME`: with it libadwaita leaves its own stylesheet out and dialogs come out bare. A `GTK_THEME` set for all Flatpak apps is taken out (Remove puts back one that was yours), and an app whose own override names a theme that is gone is brought back in line. |
| Wallpaper | Puts eight wallpapers in `~/.local/share/backgrounds`, scenes from the Publicus app each drawn for the night and the day, and selects the one you chose in the window. The other seven are in Settings > Appearance. The pictures fit the screen: the app carries them at 1920 × 1080, and for a larger screen it gets them at 2560 × 1440, 3840 × 2160, 5120 × 2880 or 7680 × 4320 from this repository's releases, 8 to 42 MB. Untick it to keep your own. |

Apps that are open keep their old look until they are restarted.

### Light and dark

After an install the desktop's own switch (Quick Settings > Dark Style) is all you need. Open libadwaita and GTK 4 apps change at once: `~/.config/gtk-4.0/gtk.css` holds both modes (GTK 4.20 or newer). GTK 3 apps, GNOME Shell, the Papirus icons and the wallpaper change with them. Flatpak apps read the same files, so they follow too; a libadwaita app needs the GNOME 49 runtime or newer for that (GTK 4.20).

### Remove

**Remove** in the window, or `publicus remove`, takes the look off again. The first install notes what every setting was (`~/.local/state/publicus/before.toml`); Remove puts those back, restores files of your own that were moved aside, and deletes what was installed: the theme, icons, font, palette, Firefox colours, wallpapers and the service. A setting you changed yourself in the meantime is left as you set it.

## Commands

The window is the default. The same actions work from a terminal, with the AppImage or with `./publicus` in a checkout:

| Command | Does |
|---|---|
| `publicus` | Opens the window. |
| `publicus install` | Installs everything. `--only theme,icons` or `--skip wallpaper` narrows it; `--dry-run` only says what it would do. |
| `publicus remove` | Takes the look off and puts the desktop back as it was. `--dry-run` only says what it would do. |
| `publicus status` | Shows the settings and whether the desktop matches them. |
| `publicus build --dest DIR` | Builds the theme into a folder without installing it. |
| `publicus update` | Updates the app from its GitHub releases; in a checkout it brings in newer icon sources instead (see below). `--check` only reports. |
| `publicus credits` | Lists the authors of everything the app installs. |

## Settings

[`publicus.toml`](publicus.toml) holds the defaults: the Publicus look. What you change in the window is saved to `~/.config/publicus/publicus.toml`, which takes over on that machine. Delete that file to go back. The window offers night or day, the icon set, the wallpaper and which parts to install; the theme itself has one look and no options.

## Work on it from a checkout

```bash
git clone --recurse-submodules --shallow-submodules https://github.com/JustinElst/Publicus-Linux-Desktop-Theme.git
cd Publicus-Linux-Desktop-Theme
./publicus
```

`./publicus` builds the app the first time (and again when its source changes), then runs it against this checkout. That needs [Rust](https://rustup.rs) and gcc with g++.

| Folder | Holds |
|---|---|
| `themes/` | The theme for GTK, GNOME Shell and Cinnamon: `build.sh` and the Sass, images and entry files in `src/`. It started as a fork of Catppuccin GTK Theme. |
| `sources/` | The icon sources as git submodules, each pinned to a commit: MoreWaita, Papirus and the `papirus-folders` script. A clone without `--recurse-submodules` leaves them empty; `./publicus` fetches them when it first needs them. |
| `icons/` | The Publicus symbolic icons: the small one-colour icons in buttons, menus and sidebars, as SVGs in `symbolic/`. `symbolic-map.toml` says which icon of Publicus icon set P each is drawn from; states P has no icon for (battery levels, signal strengths and the like) are drawn in P's style by `draw-p-variants.py` into `p-variants/`. `make-symbolic.py` draws the symbolic icons and `check-symbolic.py` checks them in GTK 3 and GTK 4. |
| `app/` | The app (Rust). `src/gui.rs` is the window; the other files are the install steps. |
| `packaging/` | The AppImage build script, the desktop entry and the app icon; `wallpaper-packs.sh` makes the wallpapers the app carries and the packs for larger screens. |
| `publicus` | Builds the app when needed and runs it against this checkout. |
| `publicus.toml` | The default settings. |

### Update the icon sources

```bash
./publicus update --check   # what is new
./publicus update           # bring it in, then reinstall
```

`update` moves each icon source in `sources/` to its newest commit, commits that, and reinstalls. Push afterwards to publish it.

The theme has no upstream to update from: Catppuccin GTK Theme was archived in October 2026, and the theme in `themes/` is developed here. Its other accents, flavours and options, and the Catppuccin icon themes that came with the fork, were removed; they are in this repository's history before that commit and in [the original](https://github.com/Fausto-Korpsvart/Catppuccin-GTK-Theme).

### Improve the theme

The theme is Sass in `themes/src/sass/`, and it follows the Publicus design system: Noordzee by night and Polderlicht by day, green for go and for where you are, ink for what is chosen (checkboxes, switches, toggles), red, yellow and blue as signs, a 2 px ink focus ring, and no shadow on a resting surface. The Catppuccin code is the base; the Publicus look sits in a few files on top of it:

| File | Holds |
|---|---|
| `_color-palette-publicus.scss` | The design system's colours and surfaces. |
| `_tweaks.scss` | The settings every stylesheet reads: the palette and the hairline round windows. |
| `_colors.scss`, `_variables.scss` | What each colour is used for, and the radii (the parts inside `@if $colorscheme == 'publicus'`). |
| `gtk/_publicus-drawing.scss` | How buttons and fields are drawn. |
| `gtk/_publicus-components.scss` | Checkboxes, switches, sliders, lists, cards, menus and tooltips, for GTK 3 and GTK 4. |
| `src/assets/make-publicus-assets.sh` | Makes the few images the theme needs, from the Catppuccin ones. |

`themes/build.sh --dest DIR` builds it on its own (it needs `sassc`); the app runs the same script with its built-in Sass compiler. GTK 2 gets the Publicus colours, but its images, and those of xfwm4, Metacity and Plank, are still Catppuccin's.

1. Edit the `.scss` files.
2. `./publicus install --only theme,settings` rebuilds in a few seconds and tells running GTK 3 apps to reload.
3. Restart a libadwaita app to see it there. `GTK_DEBUG=interactive <app>` opens the GTK inspector, which shows the CSS nodes to target and lets you try CSS live.
4. Commit.

The app's own window is drawn in the same design system (Inter, IBM Plex Mono, icon set P).

### Build the AppImage

```bash
packaging/build-appimage.sh
```

writes `dist/Publicus_Theme-<version>-x86_64.AppImage`. It downloads `appimagetool` into `dist/tools/` unless one is on `PATH` or named in `$APPIMAGETOOL`.

Releases are made by [release-please](https://github.com/googleapis/release-please) (`.github/workflows/release.yml`). It reads the commit messages on `main`, so write them as [Conventional Commits](https://www.conventionalcommits.org): `fix:` for a repair, `feat:` for something new, `feat!:` when settings or names change. `git config core.hooksPath .githooks` switches on a hook that refuses a commit message in any other form. It keeps a release pull request open with the next version and the changelog; merging that pull request tags the release, builds the AppImage on GitHub and attaches it. Releases are built on an older Ubuntu so they run on distributions with an older glibc than yours; a local build runs on your distribution and newer ones.

### Change the wallpapers

No workflow makes the wallpaper packs. The pictures are not drawn in this repository, so the packs are made on the computer that renders them and published by hand, in a release of their own next to the app's releases ([`wallpapers-1`](https://github.com/JustinElst/Publicus-Linux-Desktop-Theme/releases/tag/wallpapers-1) now). The app downloads a pack from that release and takes it only when its size and SHA-256 are the ones in `app/assets/wallpaper/packs.toml`, which is built into the app.

To change the pictures:

1. Render the sixteen pictures at each height into one folder per height: `1080`, `1440`, `2160`, `2880` and `4320`, each holding `publicus-<scene>-noordzee.jpg` and `publicus-<scene>-polderlicht.jpg` at 16:9.
2. Make the packs under a new tag:

   ```sh
   packaging/wallpaper-packs.sh <pictures> wallpapers-2
   ```

   This writes the pictures the app carries (`app/assets/wallpaper/builtin/`), the previews for the window (`thumbs/`), `packs.toml` with the new checksums, and one pack per larger size in `dist/wallpapers/`.
3. Publish the packs, before the app that lists them is released:

   ```sh
   gh release create wallpapers-2 --latest=false --title "Wallpapers 2" \
       --notes "The Publicus wallpapers for screens larger than 1920 × 1080." \
       dist/wallpapers/*.tar
   ```

4. Commit what changed under `app/assets/wallpaper/`. The next release of the app gets the new pictures.

Two rules keep the versions of the app that are out working. Changed pictures always get a new tag, and a published pack is never replaced or deleted: older versions know it by its checksum. And the release is made with `--latest=false`, because the app and updaters such as Gear Lever look for the app in the latest release.

## Credits

Publicus builds on other people's work. The theme's code and the icons are theirs.

| Work | Authors | Licence |
|---|---|---|
| [Catppuccin GTK Theme](https://github.com/Fausto-Korpsvart/Catppuccin-GTK-Theme), the code the Publicus theme is built on | Fausto-Korpsvart and contributors; it builds on [Vince Liuice](https://github.com/vinceliuice)'s GTK themes | GPL-3.0 |
| [GNOME Shell](https://gitlab.gnome.org/GNOME/gnome-shell), whose own stylesheet source the theme for GNOME Shell 49 and newer is drawn on | The GNOME Project | GPL-2.0-or-later |
| [MoreWaita](https://github.com/somepaulo/MoreWaita), icons for many more apps in the style of GNOME's own | Paulo Fino and contributors | GPL-3.0 |
| [Adwaita icon theme](https://gitlab.gnome.org/GNOME/adwaita-icon-theme), whose folder icons are repainted from the copy on your computer | The GNOME Project | LGPL-3.0 or CC BY-SA 3.0 |
| [Adwaita Colors](https://github.com/dpejoh/Adwaita-colors), where the way of recolouring Adwaita's folders comes from | dpejoh and contributors | GPL-3.0 |
| [Lucide](https://lucide.dev) icons, which Publicus icon set P is drawn from: the small one-colour (symbolic) icons are made from P | Lucide Icons and contributors | ISC |
| [m3e-gnome](https://github.com/maximeallanic/m3e-gnome), where the way of fitting symbolic icons in beside Adwaita's comes from | Maxime Allanic | MIT |
| [Papirus icon theme](https://github.com/PapirusDevelopmentTeam/papirus-icon-theme), the other icon set | Alexey Varfolomeev, Sergei Eremenko and the Papirus Development Team | GPL-3.0 |
| [papirus-folders](https://github.com/PapirusDevelopmentTeam/papirus-folders), the script that switches Papirus's folder colour | Sergei Eremenko and the Papirus Development Team | MIT |
| [LibSass](https://github.com/sass/libsass), built into the app to compile the theme | Hampton Catlin, Natalie Weizenbaum, Marcel Greter and contributors | MIT |
| [Lucide](https://lucide.dev) icons, redrawn as Publicus icon set P, in the app's window and on the wallpapers | Lucide Icons and contributors | ISC |
| [Inter](https://github.com/rsms/inter) and [IBM Plex Mono](https://github.com/IBM/plex), the typefaces of the app and the wallpapers; Inter is also installed as the desktop's interface font | The Inter Project Authors; IBM Corp. | OFL-1.1 |
| [egui](https://github.com/emilk/egui), the app's window toolkit | Emil Ernerfeldt and contributors | MIT or Apache-2.0 |

The AppImage carries each licence in `usr/share/publicus/licenses/`, and `publicus credits` prints this list.

## Licence

GPL-3.0, like the theme it is built on. See [LICENSE](LICENSE). The Publicus name and logo are Publicus's own and are not covered by that licence.
