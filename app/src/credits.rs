//! The people whose work this app installs.

pub const CREDITS: &str = "\
Publicus builds on other people's work. The theme's code and the icons are
theirs:

  Catppuccin GTK Theme
    by Fausto-Korpsvart and contributors, GPL-3.0
    https://github.com/Fausto-Korpsvart/Catppuccin-GTK-Theme
    The code the Publicus theme is built on. It builds in turn on Vince
    Liuice's GTK themes (https://github.com/vinceliuice).

  GNOME Shell
    by the GNOME Project, GPL-2.0-or-later
    https://gitlab.gnome.org/GNOME/gnome-shell
    Its own stylesheet source is what the Publicus theme for GNOME Shell
    49 and newer is drawn on.

  MoreWaita
    by Paulo Fino and contributors, GPL-3.0
    https://github.com/somepaulo/MoreWaita
    Icons for many more apps in the style of GNOME's own, and the folder
    icons with a mark on them. Publicus repaints its folders green.

  Adwaita icon theme
    by the GNOME Project, LGPL-3.0 or CC BY-SA 3.0
    https://gitlab.gnome.org/GNOME/adwaita-icon-theme
    The icons everything else comes from. Publicus repaints a copy of the
    folder icons of the Adwaita on your computer.

  Adwaita Colors
    by dpejoh and contributors, GPL-3.0
    https://github.com/dpejoh/Adwaita-colors
    Where the way of recolouring Adwaita's folders comes from.

  Lucide icons
    by Lucide Icons and contributors, ISC (parts from Feather, MIT)
    https://lucide.dev
    What Publicus icon set P is drawn from. The small one-colour icons in
    buttons, menus and sidebars are made from P; the ones P has no drawing
    for stay Adwaita's.

  m3e-gnome
    by Maxime Allanic, MIT
    https://github.com/maximeallanic/m3e-gnome
    Where the way of fitting such icons in beside Adwaita's comes from.

  Papirus icon theme
    by Alexey Varfolomeev, Sergei Eremenko and the Papirus Development
    Team, GPL-3.0
    https://github.com/PapirusDevelopmentTeam/papirus-icon-theme
    The other icon set to choose. Publicus redraws its green folders in
    Publicus green.

  papirus-folders
    by Sergei Eremenko and the Papirus Development Team, MIT
    https://github.com/PapirusDevelopmentTeam/papirus-folders
    The script that switches Papirus's folder colour.

  LibSass
    by Hampton Catlin, Natalie Weizenbaum, Marcel Greter and contributors, MIT
    https://github.com/sass/libsass
    Compiles the theme's Sass to CSS, built into this app.
";

/// What the app itself is drawn with.
pub const APP_CREDITS: &str = "\
The app's window and the wallpapers use:

  Lucide icons, redrawn as Publicus icon set P
    by Lucide Icons and contributors, ISC (parts from Feather, MIT)
    https://lucide.dev

  Inter
    by The Inter Project Authors, SIL Open Font License 1.1
    https://github.com/rsms/inter
    Bundled with its cv05 and cv08 alternates made the default shapes.
    Also installed as the desktop's interface font.

  IBM Plex Mono
    by IBM Corp., SIL Open Font License 1.1
    https://github.com/IBM/plex

  egui
    by Emil Ernerfeldt and contributors, MIT or Apache-2.0
    https://github.com/emilk/egui
";

/// One credited work, for the window's list.
pub struct Entry {
    pub name: String,
    /// "by ..., licence"
    pub by: String,
    pub url: String,
    pub note: String,
}

/// The works listed in one of the texts above: its opening sentence and its
/// entries. An entry is a name indented by two spaces, followed by lines
/// indented by four: who made it, the address, then what it is.
pub fn entries(text: &str) -> (String, Vec<Entry>) {
    let mut intro = Vec::new();
    let mut list: Vec<Entry> = Vec::new();
    let mut past_url = false;
    for line in text.lines() {
        let body = line.trim();
        if body.is_empty() {
            continue;
        }
        if line.starts_with("    ") {
            let Some(entry) = list.last_mut() else { continue };
            let field = if body.starts_with("http") {
                past_url = true;
                &mut entry.url
            } else if past_url {
                &mut entry.note
            } else {
                &mut entry.by
            };
            if !field.is_empty() {
                field.push(' ');
            }
            field.push_str(body);
        } else if line.starts_with("  ") {
            past_url = false;
            list.push(Entry { name: body.into(), by: String::new(), url: String::new(), note: String::new() });
        } else {
            intro.push(body);
        }
    }
    (intro.join(" "), list)
}
