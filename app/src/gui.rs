//! The window. It follows the Publicus huisstijl (design system): Noordzee at
//! night, Polderlicht by day, Inter and IBM Plex Mono, icon set P, Kade
//! panels, square signs, one green button. The rule ids in the comments
//! (PR-01, SG-01, ...) are the book's; colours are tokens/publicus.css.

use crate::config::Config;
use crate::ctx::{Ctx, Level};
use crate::install::{self, Part};
use crate::{credits, desktop, font, remove, selfupdate, status, update, util, wallpaper};
use anyhow::Result;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Margin,
    Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, UiBuilder,
    Vec2, ViewportCommand,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, LazyLock};

const APP_ID: &str = "nl.publicus.Theme";

// Shape says what a thing is (SH-01). Panels are Kade 24 and rows Kade 16,
// drawn as real superellipses; egui's own popups cannot, so they take the
// plain radii the tokens give for that case.
const KADE_PANEL: f32 = 24.0;
const KADE_ROW: f32 = 16.0;
const R_PANEL_PLAIN: u8 = 7;
const R_ROW_PLAIN: u8 = 5;
const R_CONTROL: u8 = 8;
const R_XS: u8 = 6;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn alpha(hex: u32, percent: u32) -> Color32 {
    let c = rgb(hex);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (percent * 255 / 100) as u8)
}

/// The semantic tokens this window uses, in one mode.
#[derive(Clone, Copy)]
struct Tokens {
    canvas: Color32,
    panel: Color32,
    raised: Color32,
    sunken: Color32,
    text: Color32,
    muted: Color32,
    subtle: Color32,
    reading: Color32,
    border_subtle: Color32,
    border_strong: Color32,
    border_control: Color32,
    primary: Color32,
    primary_hover: Color32,
    on_primary: Color32,
    needs_text: Color32,
    needs_tint: Color32,
    needs_note_edge: Color32,
    running: Color32,
    failed: Color32,
    on_plate: Color32,
    failed_tint: Color32,
    done: Color32,
    done_tint: Color32,
    done_edge: Color32,
    shadow_1: Color32,
    shadow_2: Color32,
    shadow_3: Color32,
}

fn tokens(dark: bool) -> Tokens {
    if dark {
        Tokens {
            canvas: rgb(0x0A0F13),
            panel: rgb(0x131D25),
            raised: rgb(0x222D37),
            sunken: rgb(0x0A0F13),
            text: rgb(0xE7ECF0),
            muted: rgb(0xD4DBE1),
            subtle: rgb(0xB0BAC4),
            reading: rgb(0xB0BAC4),
            border_subtle: rgb(0x222D37),
            border_strong: rgb(0x2E3A46),
            border_control: rgb(0x6D7985),
            primary: rgb(0x3DCB7A),
            primary_hover: rgb(0x74D697),
            on_primary: rgb(0x0C1217),
            needs_text: rgb(0xFFD45C),
            needs_tint: alpha(0xFFC51A, 12),
            needs_note_edge: alpha(0xFFC51A, 30),
            running: rgb(0x7DB8F5),
            failed: rgb(0xFF8A7A),
            on_plate: rgb(0x0C1217),
            failed_tint: alpha(0xFF8A7A, 12),
            done: rgb(0x74D697),
            done_tint: alpha(0x2EAF65, 16),
            done_edge: alpha(0x2EAF65, 45),
            shadow_1: alpha(0x000000, 40),
            shadow_2: alpha(0x000000, 60),
            shadow_3: alpha(0x000000, 70),
        }
    } else {
        Tokens {
            canvas: rgb(0xF3F4EF),
            panel: rgb(0xFFFFFF),
            raised: rgb(0xFAFBF8),
            sunken: rgb(0xE9EBE4),
            text: rgb(0x14202B),
            muted: rgb(0x45505C),
            subtle: rgb(0x5B6672),
            reading: rgb(0x14202B),
            border_subtle: rgb(0xDCDFD6),
            border_strong: rgb(0xC9CDC3),
            border_control: rgb(0x868D83),
            primary: rgb(0x0E7A3E),
            primary_hover: rgb(0x0A6634),
            on_primary: rgb(0xFFFFFF),
            needs_text: rgb(0x7A5000),
            needs_tint: rgb(0xFFF4CC),
            needs_note_edge: rgb(0xFFD45C),
            running: rgb(0x1D5FA8),
            failed: rgb(0xB4271B),
            on_plate: rgb(0xFFFFFF),
            failed_tint: rgb(0xFDECE9),
            done: rgb(0x0A6634),
            done_tint: rgb(0xE6F4EA),
            done_edge: alpha(0x2EAF65, 45),
            shadow_1: alpha(0x14202B, 6),
            shadow_2: alpha(0x14202B, 22),
            shadow_3: alpha(0x14202B, 32),
        }
    }
}

/// Icon set P glyphs. They are drawn in `currentColor`; here they are made
/// white once so each use can tint them the colour of its word (IC-06).
fn icon(name: &'static str) -> egui::Image<'static> {
    macro_rules! set {
        ($($name:literal),*) => {
            [$(($name, include_str!(concat!("../assets/icons/", $name, ".svg")))),*]
        };
    }
    static ICONS: LazyLock<Vec<(&'static str, &'static [u8])>> = LazyLock::new(|| {
        set![
            "circle-check", "circle-x", "download", "external-link", "minus", "running-water",
            "square", "triangle-alert", "x"
        ]
        .into_iter()
        .map(|(name, svg)| {
            let white: &'static [u8] =
                Box::leak(svg.replace("currentColor", "#ffffff").into_bytes().into_boxed_slice());
            (name, white)
        })
        .collect()
    });
    let bytes = ICONS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b).unwrap_or_default();
    egui::Image::from_bytes(format!("bytes://p-{name}.svg"), bytes)
}

/// Draw a 16 px glyph centred on a point.
fn glyph(ui: &Ui, name: &'static str, centre: Pos2, colour: Color32) {
    icon(name).tint(colour).paint_at(ui, Rect::from_center_size(centre, Vec2::splat(16.0)));
}

/// Inter at a size, a line height and a weight from the type scale (TY-06).
fn inter(text: impl Into<String>, size: f32, line: f32, weight: f32) -> RichText {
    RichText::new(text).size(size).line_height(Some(line)).variation("wght", weight)
}

/// IBM Plex Mono, for what a machine wrote or reads (TY-07).
fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Monospace).size(13.0).line_height(Some(20.0))
}

fn mono_medium(text: impl Into<String>) -> RichText {
    mono(text).family(FontFamily::Name("plex-mono-medium".into()))
}

fn galley(ui: &Ui, text: RichText, wrap_width: f32) -> Arc<egui::Galley> {
    let mode = if wrap_width.is_finite() { egui::TextWrapMode::Wrap } else { egui::TextWrapMode::Extend };
    egui::WidgetText::from(text).into_galley(ui, Some(mode), wrap_width, TextStyle::Body)
}

/// Kade: the outline of a box whose corners are superellipses of exponent 8
/// (CSS `corner-shape: superellipse(3)`), firm at the tip (SH-02).
fn kade(rect: Rect, radius: f32) -> Vec<Pos2> {
    const STEPS: usize = 20;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    // Offsets from a corner's tip, from its vertical edge to its horizontal one.
    let arc: Vec<Vec2> = (0..=STEPS)
        .map(|i| {
            let a = i as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
            // cos(pi/2) is a hair under zero in f32; without the clamp its root is NaN.
            let reach = |c: f32| r * (1.0 - c.clamp(0.0, 1.0).powf(0.25));
            vec2(reach(a.cos()), reach(a.sin()))
        })
        .collect();
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    points.extend(arc.iter().map(|o| pos2(rect.left() + o.x, rect.top() + o.y)));
    points.extend(arc.iter().rev().map(|o| pos2(rect.right() - o.x, rect.top() + o.y)));
    points.extend(arc.iter().map(|o| pos2(rect.right() - o.x, rect.bottom() - o.y)));
    points.extend(arc.iter().rev().map(|o| pos2(rect.left() + o.x, rect.bottom() - o.y)));
    points
}

/// A Kade surface around what `add` draws.
fn kade_box<R>(
    ui: &mut Ui,
    radius: f32,
    fill: Color32,
    edge: Color32,
    shadow: Option<egui::Shadow>,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let under = ui.painter().add(Shape::Noop);
    let surface = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = inner.response.rect;
    if let Some(shadow) = shadow {
        ui.painter().set(under, shadow.as_shape(rect, CornerRadius::same(radius as u8 / 2)));
    }
    ui.painter().set(surface, Shape::convex_polygon(kade(rect, radius), fill, Stroke::new(1.0, edge)));
    inner.inner
}

/// A panel: Kade 24 on the panel surface with a hairline, no shadow (DP-01).
fn panel<R>(ui: &mut Ui, t: &Tokens, heading: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let margin = Margin { left: 24, right: 24, top: 20, bottom: 24 };
    kade_box(ui, KADE_PANEL, t.panel, t.border_subtle, None, margin, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(inter(heading, 17.0, 24.0, 600.0).color(t.text));
        ui.add_space(16.0);
        add(ui)
    })
}

#[derive(Clone, Copy)]
enum Note {
    Needs,
    Failed,
}

/// A callout: the one box that may sit inside a panel, for something that
/// needs a decision (PG-08). The tint sits behind its own sign's glyph (CO-08).
fn note(ui: &mut Ui, t: &Tokens, kind: Note, add: impl FnOnce(&mut Ui)) {
    let (fill, edge, name, ink) = match kind {
        Note::Needs => (t.needs_tint, t.needs_note_edge, "triangle-alert", t.needs_text),
        Note::Failed => (t.failed_tint, Color32::TRANSPARENT, "circle-x", t.failed),
    };
    kade_box(ui, KADE_ROW, fill, edge, None, Margin::symmetric(16, 12), |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::hover());
            glyph(ui, name, rect.center(), ink);
            ui.vertical(add);
        });
    });
}

/// The ring that shows where the keyboard is: 2 px of ink with a 2 px gap
/// (DP-03). egui only gives these controls focus from the keyboard.
fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32, t: &Tokens) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            radius + 2.0,
            Stroke::new(2.0, t.text),
            StrokeKind::Outside,
        );
    }
}

/// The states a run can be in, in the book's fixed words (SG-01).
#[derive(Clone, Copy, PartialEq)]
enum Sign {
    Running,
    Failed,
    Done,
}

/// A sign: a square plate with a glyph and a word (SG-02, SH-04). Done is a
/// tint with an edge, lighter than the solid plates (PR-05).
fn sign(ui: &mut Ui, t: &Tokens, kind: Sign) {
    let (word, name, fill, edge, ink, weight) = match kind {
        Sign::Running => ("Running", "running-water", t.running, Color32::TRANSPARENT, t.on_plate, 600.0),
        Sign::Failed => ("Failed", "circle-x", t.failed, Color32::TRANSPARENT, t.on_plate, 600.0),
        Sign::Done => ("Done", "circle-check", t.done_tint, t.done_edge, t.done, 500.0),
    };
    let text = galley(ui, inter(word, 13.0, 16.0, weight).extra_letter_spacing(0.13).color(ink), f32::INFINITY);
    let (rect, _) = ui.allocate_exact_size(vec2(7.0 + 16.0 + 6.0 + text.size().x + 9.0, 24.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, fill);
    ui.painter().rect_stroke(rect, 0, Stroke::new(1.0, edge), StrokeKind::Inside);
    glyph(ui, name, pos2(rect.left() + 15.0, rect.center().y), ink);
    ui.painter().galley(pos2(rect.left() + 29.0, rect.center().y - text.size().y / 2.0), text, ink);
}

/// The primary button: solid green, the one action of the view (CP-01).
fn primary_button(ui: &mut Ui, t: &Tokens, name: &'static str, label: &str) -> Response {
    let text = galley(ui, inter(label, 14.0, 20.0, 600.0).color(t.on_primary), f32::INFINITY);
    let (rect, response) =
        ui.allocate_exact_size(vec2(16.0 + 16.0 + 8.0 + text.size().x + 16.0, 36.0), Sense::click());
    let fill = if response.hovered() || response.is_pointer_button_down_on() { t.primary_hover } else { t.primary };
    ui.painter().rect_filled(rect, R_CONTROL, fill);
    glyph(ui, name, pos2(rect.left() + 24.0, rect.center().y), t.on_primary);
    ui.painter().galley(pos2(rect.left() + 40.0, rect.center().y - text.size().y / 2.0), text, t.on_primary);
    focus_ring(ui, &response, rect, R_CONTROL as f32, t);
    response
}

/// A secondary button: an outline, for the action beside the green one.
fn quiet_button(ui: &mut Ui, t: &Tokens, label: &str) -> Response {
    let text = galley(ui, inter(label, 14.0, 20.0, 500.0).color(t.text), f32::INFINITY);
    let (rect, response) = ui.allocate_exact_size(vec2(16.0 + text.size().x + 16.0, 36.0), Sense::click());
    let fill = if response.hovered() || response.is_pointer_button_down_on() { t.sunken } else { t.panel };
    ui.painter().rect_filled(rect, R_CONTROL, fill);
    ui.painter().rect_stroke(rect, R_CONTROL, Stroke::new(1.0, t.border_control), StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + 16.0, rect.center().y - text.size().y / 2.0), text, t.text);
    focus_ring(ui, &response, rect, R_CONTROL as f32, t);
    response
}

/// An icon-only button, for the few actions known without words (IC-02).
fn icon_button(ui: &mut Ui, t: &Tokens, name: &'static str, says: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, R_CONTROL, t.sunken);
        ui.painter().rect_stroke(rect, R_CONTROL, Stroke::new(1.0, t.border_subtle), StrokeKind::Inside);
    }
    glyph(ui, name, rect.center(), if response.hovered() { t.text } else { t.muted });
    focus_ring(ui, &response, rect, R_CONTROL as f32, t);
    response.on_hover_text(says)
}

/// A link to a page on the web. It opens in the browser, so it carries the
/// glyph for what opens elsewhere, and says where it goes when pointed at.
fn web_link(ui: &mut Ui, t: &Tokens, label: &str, url: &str) -> Response {
    let ink = ui.visuals().hyperlink_color;
    let text = galley(ui, inter(label, 14.0, 20.0, 500.0).color(ink), f32::INFINITY);
    let (rect, response) = ui.allocate_exact_size(vec2(web_link_width(ui, label), 20.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, label));
    let size = text.size();
    let at = pos2(rect.left(), rect.center().y - size.y / 2.0);
    ui.painter().galley(at, text, ink);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let under = at.y + size.y - 2.0;
        ui.painter().line_segment([pos2(at.x, under), pos2(at.x + size.x, under)], Stroke::new(1.0, ink));
    }
    glyph(ui, "external-link", pos2(rect.right() - 8.0, rect.center().y), ink);
    focus_ring(ui, &response, rect, 2.0, t);
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
    response.on_hover_text(url.trim_start_matches("https://"))
}

/// How wide `web_link` draws a label: the words, a gap and the glyph.
fn web_link_width(ui: &Ui, label: &str) -> f32 {
    galley(ui, inter(label, 14.0, 20.0, 500.0), f32::INFINITY).size().x + 4.0 + 16.0
}

/// The links that were clicked in this frame. egui only notes a click on a
/// link and leaves opening it to the program round it; this app is built
/// without eframe's own opener, so it takes the notes and opens them itself.
fn clicked_links(ctx: &egui::Context) -> Vec<String> {
    ctx.output_mut(|out| {
        let mut urls = Vec::new();
        out.commands.retain(|command| match command {
            egui::OutputCommand::OpenUrl(open) => {
                urls.push(open.url.clone());
                false
            }
            _ => true,
        });
        urls
    })
}

/// A segmented control: a sunken box whose key that is on is raised. Being
/// chosen is ink, not green (CP-02). Returns whether the choice changed.
fn segmented(ui: &mut Ui, t: &Tokens, salt: &str, value: &mut String, keys: &[(&str, &str)]) -> bool {
    let label = |ui: &Ui, text: &str, on: bool, hot: bool| {
        let (weight, ink) = match (on, hot) {
            (true, _) => (600.0, t.text),
            (false, true) => (500.0, t.text),
            (false, false) => (500.0, t.muted),
        };
        galley(ui, inter(text, 13.0, 16.0, weight).color(ink), f32::INFINITY)
    };
    // Keys are as wide as their label when it is on, so nothing moves.
    let widths: Vec<f32> = keys.iter().map(|(_, text)| label(ui, text, true, false).size().x + 24.0).collect();
    let width = 8.0 + widths.iter().sum::<f32>() + 2.0 * (keys.len() as f32 - 1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    ui.painter().rect_filled(rect, R_CONTROL, t.sunken);
    let mut changed = false;
    let mut left = rect.left() + 4.0;
    for ((key, text), key_width) in keys.iter().zip(widths) {
        let key_rect = Rect::from_min_size(pos2(left, rect.top() + 4.0), vec2(key_width, 28.0));
        left += key_width + 2.0;
        let response = ui.interact(key_rect, ui.scope_id().with((salt, *key)), Sense::click());
        let on = value == key;
        if on {
            let lift = egui::Shadow { offset: [0, 1], blur: 2, spread: 0, color: t.shadow_1 };
            ui.painter().add(lift.as_shape(key_rect, R_XS));
            ui.painter().rect_filled(key_rect, R_XS, t.panel);
            ui.painter().rect_stroke(key_rect, R_XS, Stroke::new(1.0, t.border_subtle), StrokeKind::Outside);
        }
        let text = label(ui, text, on, response.hovered());
        ui.painter().galley(key_rect.center() - text.size() / 2.0, text, t.text);
        focus_ring(ui, &response, key_rect, R_XS as f32, t);
        if response.clicked() && !on {
            *value = key.to_string();
            changed = true;
        }
    }
    changed
}

/// The wallpapers' small pictures as textures, each scene's day and night.
fn thumbnails(ctx: &egui::Context) -> Vec<[egui::TextureHandle; 2]> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    let load = |key: &str, jpeg: &[u8]| {
        let mut decoder = zune_jpeg::JpegDecoder::new(ZCursor::new(jpeg));
        let image = match (decoder.decode(), decoder.info()) {
            (Ok(rgb), Some(info)) => egui::ColorImage::from_rgb([info.width as usize, info.height as usize], &rgb),
            _ => egui::ColorImage::filled([16, 9], Color32::TRANSPARENT),
        };
        // Drawn much smaller in the grid than they are, so with mipmaps.
        let smooth = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        ctx.load_texture(format!("wallpaper-{key}"), image, smooth)
    };
    wallpaper::SCENES
        .iter()
        .map(|scene| {
            [load(&format!("{}-day", scene.key), scene.thumb(false)), load(&format!("{}-night", scene.key), scene.thumb(true))]
        })
        .collect()
}

/// The wallpapers to choose from, four to a row, as the mode shows them.
/// The chosen one has an edge of ink (CP-02). Returns whether it changed.
fn wallpaper_grid(ui: &mut Ui, t: &Tokens, thumbs: &[[egui::TextureHandle; 2]], dark: bool, chosen: &mut String) -> bool {
    let (columns, gap) = (4, 8.0);
    let width = ((ui.available_width() - gap * (columns as f32 - 1.0)) / columns as f32).floor();
    let height = (width * 9.0 / 16.0).round();
    let rows = wallpaper::SCENES.len().div_ceil(columns);
    let size = vec2(columns as f32 * (width + gap) - gap, rows as f32 * (height + gap) - gap);
    let (grid, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut changed = false;
    for (index, (scene, thumb)) in wallpaper::SCENES.iter().zip(thumbs).enumerate() {
        let corner = grid.min + vec2((index % columns) as f32 * (width + gap), (index / columns) as f32 * (height + gap));
        let rect = Rect::from_min_size(corner, vec2(width, height));
        // Pointing at one shows it large enough to see what it is.
        let large = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.add(egui::Image::new(&thumb[dark as usize]).fit_to_exact_size(vec2(384.0, 216.0)).corner_radius(R_XS));
            ui.label(inter(scene.caption(), 13.0, 19.0, 500.0).color(t.text));
        };
        let response = ui.interact(rect, ui.scope_id().with(("wallpaper", scene.key)), Sense::click()).on_hover_ui(large);
        let on = *chosen == scene.key;
        // PUBLICUS_SHOW=wallpaper shows it for the chosen one, for a picture of the window.
        if on && std::env::var("PUBLICUS_SHOW").as_deref() == Ok("wallpaper") {
            response.show_tooltip_ui(large);
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, scene.caption()));
        egui::Image::new(&thumb[dark as usize]).corner_radius(R_XS).paint_at(ui, rect);
        let edge = match (on, response.hovered()) {
            (true, _) => Stroke::new(2.0, t.text),
            (false, true) => Stroke::new(1.0, t.text),
            (false, false) => Stroke::new(1.0, t.border_subtle),
        };
        ui.painter().rect_stroke(rect, R_XS, edge, StrokeKind::Inside);
        focus_ring(ui, &response, rect, R_XS as f32, t);
        if response.clicked() && !on {
            *chosen = scene.key.to_string();
            changed = true;
        }
    }
    changed
}

/// A checkbox with its label and one line of help under it (CP-05). Checked
/// is ink (CP-02). Returns whether it changed.
fn check_row(ui: &mut Ui, t: &Tokens, on: &mut bool, label: &str, help: &str) -> bool {
    let width = ui.available_width();
    let label = galley(ui, inter(label, 14.0, 20.0, 500.0).color(t.text), width - 30.0);
    let help = galley(ui, inter(help, 13.0, 19.0, 400.0).color(t.subtle), width - 30.0);
    let height = label.size().y + help.size().y;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height.max(24.0)), Sense::click());
    let tick = Rect::from_min_size(rect.min + vec2(0.0, 1.0), Vec2::splat(18.0));
    if *on {
        ui.painter().rect_filled(tick, R_XS, t.text);
        let at = |x: f32, y: f32| tick.min + vec2(x, y);
        ui.painter().add(Shape::line(
            vec![at(4.6, 9.4), at(7.7, 12.4), at(13.4, 5.9)],
            Stroke::new(2.0, t.panel),
        ));
    } else {
        ui.painter().rect_filled(tick, R_XS, t.panel);
        let edge = if response.hovered() { t.text } else { t.border_control };
        ui.painter().rect_stroke(tick, R_XS, Stroke::new(1.5, edge), StrokeKind::Inside);
    }
    let text_left = rect.left() + 30.0;
    let label_height = label.size().y;
    ui.painter().galley(pos2(text_left, rect.top()), label, t.text);
    ui.painter().galley(pos2(text_left, rect.top() + label_height), help, t.subtle);
    focus_ring(ui, &response, tick, R_XS as f32, t);
    if response.clicked() {
        *on = !*on;
    }
    response.clicked()
}

/// The label above a field (CP-05).
fn field_label(ui: &mut Ui, t: &Tokens, text: &str) {
    ui.label(inter(text, 14.0, 20.0, 600.0).color(t.text));
    ui.add_space(8.0);
}

fn style_for(dark: bool) -> egui::Style {
    let t = tokens(dark);
    let mut style = egui::Style {
        visuals: if dark { egui::Visuals::dark() } else { egui::Visuals::light() },
        ..Default::default()
    };
    let ui_font = |size| FontId::new(size, FontFamily::Proportional);
    style.text_styles = [
        (TextStyle::Small, ui_font(12.0)),
        (TextStyle::Body, ui_font(14.0)),
        (TextStyle::Button, ui_font(14.0)),
        (TextStyle::Heading, ui_font(17.0)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 8.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.tooltip_width = 320.0;
    style.interaction.selectable_labels = false;
    // Press and hover take 90 ms (duration.press); nothing bounces or pulses.
    style.animation_time = 0.09;

    let v = &mut style.visuals;
    v.panel_fill = t.canvas;
    v.window_fill = t.raised;
    v.window_stroke = Stroke::new(1.0, t.border_subtle);
    v.window_corner_radius = CornerRadius::same(R_PANEL_PLAIN);
    v.menu_corner_radius = CornerRadius::same(R_ROW_PLAIN);
    // Floating surfaces take shadow 2, dialogs shadow 3 (DP-01).
    v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: t.shadow_2 };
    v.window_shadow = egui::Shadow { offset: [0, 16], blur: 48, spread: 0, color: t.shadow_3 };
    v.extreme_bg_color = t.sunken;
    v.faint_bg_color = t.raised;
    v.hyperlink_color = t.primary;
    v.warn_fg_color = t.needs_text;
    v.error_fg_color = t.failed;
    v.selection.bg_fill = t.sunken;
    v.selection.stroke = Stroke::new(2.0, t.text);
    let widget = |fill: Color32, edge: Color32, ink: Color32| egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, edge),
        corner_radius: CornerRadius::same(R_CONTROL),
        fg_stroke: Stroke::new(1.5, ink),
        expansion: 0.0,
    };
    v.widgets.noninteractive = widget(t.panel, t.border_subtle, t.text);
    v.widgets.inactive = widget(t.panel, t.border_control, t.text);
    v.widgets.hovered = widget(t.sunken, t.text, t.text);
    v.widgets.active = widget(t.sunken, t.text, t.text);
    v.widgets.open = widget(t.sunken, t.text, t.text);
    style
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // Inter is bundled with cv05 and cv08 baked in (TY-03): see
    // assets/fonts/bake-features.py.
    let faces: [(&str, &'static [u8], FontFamily); 3] = [
        ("Inter", font::INTER, FontFamily::Proportional),
        (
            "IBM Plex Mono",
            include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
            FontFamily::Monospace,
        ),
        (
            "IBM Plex Mono Medium",
            include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
            FontFamily::Name("plex-mono-medium".into()),
        ),
    ];
    for (name, bytes, family) in faces {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        fonts.families.entry(family).or_default().insert(0, name.into());
    }
    ctx.set_fonts(fonts);
}

enum Msg {
    Log(Level, String),
    Finished(Result<(), String>),
    Upgrade(Upgrade),
}

/// A newer version of the app itself, and how far along getting it is.
enum Upgrade {
    None,
    Available(selfupdate::Release),
    Downloading(selfupdate::Release, f32),
    /// The new AppImage is in place, at this path.
    Ready(String, PathBuf),
    Failed(selfupdate::Release, String),
}

#[derive(PartialEq)]
enum Run {
    Idle,
    Running,
    Done,
    Failed(String),
}

/// What each part of an install does, in one line.
const PARTS: [(&str, &str); 5] = [
    ("Theme", "Builds the theme and links it for GTK 4 and GTK 3 apps."),
    ("Icons", "Copies the chosen icons and colours the folders green."),
    ("Desktop settings", "Sets the theme, icons, font, Firefox and terminal colours."),
    ("Flatpak apps", "Lets sandboxed apps read the theme and use it."),
    ("Wallpaper", "Eight scenes from Publicus, each for the night and the day."),
];

struct App {
    ctx: Ctx,
    cfg: Config,
    config_path: PathBuf,
    status: Vec<status::Line>,
    status_for: Option<Config>,
    parts: [bool; 5],
    /// The bar asks "sure?" before it removes anything.
    confirm_remove: bool,
    /// What the run in progress, or the last one, was doing.
    removing: bool,
    log: Vec<(Level, String)>,
    run: Run,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    show_credits: bool,
    upgrade: Upgrade,
    /// The wallpapers' small pictures, and how high the ones are that this
    /// computer gets.
    thumbs: Vec<[egui::TextureHandle; 2]>,
    wallpaper_height: u32,
    /// Developer hooks for checking the window without a person at it:
    /// PUBLICUS_SCREENSHOT=<file.png> saves the window and exits,
    /// PUBLICUS_APPEARANCE=day|night picks the mode as if chosen here,
    /// PUBLICUS_AUTORUN=theme,icons,... presses Install on those parts first,
    /// PUBLICUS_SHOW=credits opens the credits, PUBLICUS_SHOW=running takes
    /// the picture during the run, PUBLICUS_SIZE=<w>x<h> sizes the window.
    screenshot: Option<PathBuf>,
    autorun: Option<Vec<Part>>,
    screenshot_saved: Arc<AtomicBool>,
    frames: u32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, ctx: Ctx) -> Result<Self> {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_style_of(egui::Theme::Dark, style_for(true));
        cc.egui_ctx.set_style_of(egui::Theme::Light, style_for(false));
        let (mut cfg, config_path) = Config::load(&ctx)?;
        desktop::adopt_mode(&ctx, &mut cfg);
        match std::env::var("PUBLICUS_APPEARANCE").as_deref() {
            Ok("day") => cfg.theme.variant = "light".into(),
            Ok("night") => cfg.theme.variant = "dark".into(),
            _ => {}
        }
        let (tx, rx) = channel();
        let screenshot = std::env::var_os("PUBLICUS_SCREENSHOT").map(PathBuf::from);
        // The packaged app asks GitHub once, when the window opens, whether
        // a newer version is out. Nothing is downloaded until it is asked for.
        if selfupdate::appimage().is_some() && screenshot.is_none() && std::env::var_os("PUBLICUS_NO_UPDATE_CHECK").is_none() {
            let (tx, repaint) = (tx.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || {
                if let Ok(Some(release)) = selfupdate::newer() {
                    let _ = tx.send(Msg::Upgrade(Upgrade::Available(release)));
                    repaint.request_repaint();
                }
            });
        }
        let app = App {
            thumbs: thumbnails(&cc.egui_ctx),
            wallpaper_height: wallpaper::wanted_height(&cfg),
            ctx,
            cfg,
            config_path,
            status: Vec::new(),
            status_for: None,
            parts: [true; 5],
            confirm_remove: false,
            removing: false,
            log: Vec::new(),
            run: Run::Idle,
            tx,
            rx,
            show_credits: std::env::var("PUBLICUS_SHOW").as_deref() == Ok("credits"),
            upgrade: match std::env::var("PUBLICUS_SHOW").as_deref() {
                Ok("update") => Upgrade::Available(selfupdate::Release::pretend("9.9.9")),
                Ok("updating") => Upgrade::Downloading(selfupdate::Release::pretend("9.9.9"), 0.42),
                _ => Upgrade::None,
            },
            screenshot,
            autorun: std::env::var("PUBLICUS_AUTORUN").ok().map(|list| {
                use clap::ValueEnum;
                list.split(',').filter_map(|name| Part::from_str(name, true).ok()).collect()
            }),
            screenshot_saved: Arc::new(AtomicBool::new(false)),
            frames: 0,
        };
        app.preview_mode(&cc.egui_ctx);
        Ok(app)
    }

    /// The window wears the mode that is chosen, as a preview of it.
    fn preview_mode(&self, egui_ctx: &egui::Context) {
        let dark = self.cfg.theme.variant != "light";
        egui_ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    }

    /// A changed setting makes the last run's outcome old news.
    fn setting_changed(&mut self) {
        if self.run != Run::Running {
            self.run = Run::Idle;
            self.log.clear();
        }
    }

    fn refresh_status(&mut self) {
        self.status = status::collect(&self.ctx, &self.cfg, &self.config_path);
        self.status_for = Some(self.cfg.clone());
    }

    fn start_install(&mut self, egui_ctx: &egui::Context) {
        self.start(egui_ctx, false);
    }

    fn start_remove(&mut self, egui_ctx: &egui::Context) {
        self.confirm_remove = false;
        self.start(egui_ctx, true);
    }

    fn start(&mut self, egui_ctx: &egui::Context, removing: bool) {
        self.log.clear();
        self.removing = removing;
        if !removing {
            if let Err(err) = self.cfg.save_user(&self.ctx).map(|path| self.config_path = path) {
                self.run = Run::Failed(format!("{err:#}"));
                return;
            }
        }
        self.run = Run::Running;
        let parts: Vec<Part> = install::ALL
            .into_iter()
            .zip(self.parts)
            .filter_map(|(part, on)| on.then_some(part))
            .collect();
        let (tx, repaint) = (self.tx.clone(), egui_ctx.clone());
        let ctx = self.ctx.with_sink(Arc::new({
            let (tx, repaint) = (tx.clone(), repaint.clone());
            move |level, msg| {
                let _ = tx.send(Msg::Log(level, msg.to_string()));
                repaint.request_repaint();
            }
        }));
        let cfg = self.cfg.clone();
        std::thread::spawn(move || {
            let result = if removing {
                remove::run(&ctx, &cfg)
            } else {
                install::run(&ctx, &cfg, &parts, false)
            }
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Msg::Finished(result));
            repaint.request_repaint();
        });
    }

    fn drain_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Log(level, text) => self.log.push((level, text)),
                Msg::Finished(result) => {
                    self.run = match result {
                        Ok(()) => Run::Done,
                        Err(err) => Run::Failed(err),
                    };
                    self.refresh_status();
                }
                Msg::Upgrade(upgrade) => self.upgrade = upgrade,
            }
        }
    }

    /// Gets the newer version and puts it in this AppImage's place.
    fn start_upgrade(&mut self, egui_ctx: &egui::Context, release: selfupdate::Release) {
        let Some(running) = selfupdate::appimage() else { return };
        self.upgrade = Upgrade::Downloading(release.clone(), 0.0);
        let (tx, repaint) = (self.tx.clone(), egui_ctx.clone());
        std::thread::spawn(move || {
            let shown = std::cell::Cell::new(0u32);
            let progress = |part: f32| {
                let percent = (part * 100.0) as u32;
                if percent != shown.replace(percent) {
                    let _ = tx.send(Msg::Upgrade(Upgrade::Downloading(release.clone(), part)));
                    repaint.request_repaint();
                }
            };
            let outcome = match selfupdate::install(&release, &running, &progress) {
                Ok(file) => Upgrade::Ready(release.version.clone(), file),
                Err(err) => Upgrade::Failed(release.clone(), format!("{err:#}")),
            };
            let _ = tx.send(Msg::Upgrade(outcome));
            repaint.request_repaint();
        });
    }

    /// What the offer of a newer version says, when there is one.
    fn upgrade_says(&self) -> Option<String> {
        match &self.upgrade {
            Upgrade::None => None,
            Upgrade::Available(release) => Some(format!("Update to {}", release.version)),
            Upgrade::Downloading(release, part) => Some(format!("Getting {}… {:.0}%", release.version, part * 100.0)),
            Upgrade::Ready(version, _) => Some(format!("Restart for {version}")),
            Upgrade::Failed(..) => Some("Update failed, try again".into()),
        }
    }

    /// The offer of a newer version, beside this one's number.
    fn upgrade_link(&mut self, ui: &mut Ui, t: &Tokens) {
        let Some(says) = self.upgrade_says() else { return };
        let says = inter(says, 14.0, 20.0, 500.0);
        let mut start = None;
        match &self.upgrade {
            Upgrade::None => {}
            Upgrade::Available(release) => {
                let link = ui.link(says);
                if link.on_hover_text("Downloads the new version from GitHub and puts it in this one's place.").clicked() {
                    start = Some(release.clone());
                }
            }
            Upgrade::Downloading(..) => {
                ui.label(says.color(t.muted));
            }
            Upgrade::Ready(version, file) => {
                let link = ui.link(says);
                if link.on_hover_text("The new version is in place. This opens it.").clicked() {
                    match selfupdate::restart(file) {
                        Ok(()) => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                        Err(err) => self.upgrade = Upgrade::Failed(selfupdate::Release::pretend(version), format!("{err:#}")),
                    }
                }
            }
            Upgrade::Failed(release, why) => {
                let link = ui.link(says);
                if link.on_hover_text(why).clicked() {
                    start = Some(release.clone());
                }
            }
        }
        if let Some(release) = start {
            self.start_upgrade(&ui.ctx().clone(), release);
        }
    }

    /// The top of the window. It is also the title bar: drag it to move the
    /// window, double-click it to maximise.
    fn header(&mut self, ui: &mut Ui, t: &Tokens, dark: bool, maximised: bool) {
        let bar = ui.max_rect().expand2(vec2(24.0, 12.0));
        let grip = ui.interact(bar, ui.scope_id().with("title-bar"), Sense::click_and_drag());
        if grip.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximised));
        } else if grip.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            let lockup: (&str, &'static [u8]) = if dark {
                ("bytes://lockup-night.svg", include_bytes!("../assets/brand/publicus-lockup-night.svg"))
            } else {
                ("bytes://lockup-day.svg", include_bytes!("../assets/brand/publicus-lockup.svg"))
            };
            // The lock-up is 883 x 192 and is never shown under 120 px wide (LG-04).
            ui.add(egui::Image::from_bytes(lockup.0, lockup.1).fit_to_exact_size(vec2(128.8, 28.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_button(ui, t, "x", "Close").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
                let grow = if maximised { "Restore" } else { "Maximise" };
                if icon_button(ui, t, "square", grow).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximised));
                }
                if icon_button(ui, t, "minus", "Minimise").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(12.0);
                if ui.link(inter("Credits", 14.0, 20.0, 500.0)).clicked() {
                    self.show_credits = true;
                }
                ui.add_space(8.0);
                let version = format!("v{}", crate::version());
                // In a narrow window the link to GitHub is the first to give
                // way: the version and the offer of a newer one come first.
                let wide = |ui: &Ui, text: RichText| 12.0 + galley(ui, text, f32::INFINITY).size().x;
                let offer = self.upgrade_says().map_or(0.0, |says| wide(ui, inter(says, 14.0, 20.0, 500.0)));
                let others = wide(ui, mono(version.clone())) + offer;
                if ui.available_width() >= web_link_width(ui, "GitHub") + others {
                    web_link(ui, t, "GitHub", update::REPO_URL);
                    ui.add_space(8.0);
                }
                ui.label(mono(version).color(t.subtle));
                ui.add_space(8.0);
                self.upgrade_link(ui, t);
            });
        });
    }

    /// The page header: the title on its horizon, the facts under it (PR-01).
    fn page_header(&self, ui: &mut Ui, t: &Tokens) {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.label(inter("Desktop theme", 26.0, 34.0, 650.0).extra_letter_spacing(-0.39).color(t.text));
            match &self.run {
                Run::Idle => {}
                Run::Running => sign(ui, t, Sign::Running),
                Run::Done => sign(ui, t, Sign::Done),
                Run::Failed(_) => sign(ui, t, Sign::Failed),
            }
        });
        ui.add_space(16.0);
        let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
        ui.painter().rect_filled(rule, 0, t.text);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            let facts = [
                ("Theme", self.cfg.active_theme()),
                ("Icons", self.cfg.icon_theme()),
            ];
            for (index, (name, value)) in facts.into_iter().enumerate() {
                if index > 0 {
                    let (gap, _) = ui.allocate_exact_size(vec2(25.0, 20.0), Sense::hover());
                    let divider = Rect::from_center_size(gap.center(), vec2(1.0, 10.0));
                    ui.painter().rect_filled(divider, 0, t.border_strong);
                }
                ui.label(mono(format!("{name} ")).color(t.subtle));
                ui.label(mono_medium(value).color(t.text));
            }
        });
    }

    /// The form: one column of fields in a panel (FM-01).
    fn look(&mut self, ui: &mut Ui, t: &Tokens) {
        let idle = self.run != Run::Running;
        ui.add_enabled_ui(idle, |ui| {
            panel(ui, t, "Look", |ui| {
                // Mode and icons side by side, each in half the panel.
                let half = ((ui.available_width() - 24.0) / 2.0).floor();
                let (mut mode, mut icons) = (false, false);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    ui.allocate_ui_with_layout(vec2(half, 0.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(half);
                        field_label(ui, t, "Mode");
                        let keys = [("dark", "Night"), ("light", "Day")];
                        mode = segmented(ui, t, "mode", &mut self.cfg.theme.variant, &keys);
                    });
                    ui.allocate_ui_with_layout(vec2(half, 0.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(half);
                        field_label(ui, t, "Icons");
                        let keys = [("morewaita", "MoreWaita"), ("papirus", "Papirus")];
                        icons = segmented(ui, t, "icons", &mut self.cfg.icons.set, &keys);
                    });
                });
                if mode {
                    self.preview_mode(ui.ctx());
                }
                if mode || icons {
                    self.setting_changed();
                }
                ui.add_space(24.0);
                field_label(ui, t, "Wallpaper");
                let dark = self.cfg.theme.variant != "light";
                if wallpaper_grid(ui, t, &self.thumbs, dark, &mut self.cfg.wallpaper.scene) {
                    self.setting_changed();
                }
                ui.add_space(8.0);
                let size = wallpaper::size_label(self.wallpaper_height);
                let fits = if self.cfg.wallpaper.size == "auto" { ", to fill this screen" } else { "" };
                let says = format!("{} at {size}{fits}.", wallpaper::scene(&self.cfg.wallpaper.scene).caption());
                ui.label(inter(says, 13.0, 19.0, 400.0).color(t.subtle));
                ui.add_space(24.0);
                field_label(ui, t, "Install");
                for (index, (label, help)) in PARTS.into_iter().enumerate() {
                    if index > 0 {
                        ui.add_space(12.0);
                    }
                    let mut on = self.parts[index];
                    if check_row(ui, t, &mut on, label, help) {
                        self.parts[index] = on;
                        self.setting_changed();
                    }
                }
            });
        });
    }

    /// What a run said, while it runs and after.
    fn progress(&self, ui: &mut Ui, t: &Tokens) {
        panel(ui, t, "Progress", |ui| {
            if let Run::Failed(err) = &self.run {
                // Say what happened and what to do next (VO-02).
                let mut lines = err.lines();
                let what = if self.removing { "removal" } else { "install" };
                let first = lines.next().unwrap_or("no reason was given").to_string();
                let rest: Vec<&str> = lines.collect();
                note(ui, t, Note::Failed, |ui| {
                    ui.label(inter(format!("The {what} stopped: {first}"), 14.0, 20.0, 400.0).color(t.text));
                    if !rest.is_empty() {
                        ui.label(mono(rest.join("\n")).color(t.muted));
                    }
                    let next = if self.removing {
                        "Fix what it names, then remove again. What was already put back stays put back."
                    } else {
                        "Fix what it names, then install again. Parts that finished stay as they are."
                    };
                    ui.label(inter(next, 14.0, 20.0, 400.0).color(t.text));
                });
                if !self.log.is_empty() {
                    ui.add_space(16.0);
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("progress")
                .max_height(200.0)
                .stick_to_bottom(true)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (level, text) in &self.log {
                        match level {
                            Level::Step => {
                                ui.label(inter(text.clone(), 14.0, 20.0, 500.0).color(t.text));
                            }
                            Level::Info => {
                                ui.label(inter(text.clone(), 13.0, 20.0, 400.0).color(t.subtle));
                            }
                            Level::Warn => {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::hover());
                                    glyph(ui, "triangle-alert", rect.center(), t.needs_text);
                                    ui.label(inter(text.clone(), 13.0, 20.0, 400.0).color(t.text));
                                });
                            }
                        }
                    }
                });
        });
    }

    /// What is on this computer now, as a list of names and values.
    fn computer(&self, ui: &mut Ui, t: &Tokens) {
        panel(ui, t, "On this computer", |ui| {
            // Quiet: only what deviates gets a sign (PR-05), and one is enough.
            if self.run != Run::Running && self.status.iter().any(|line| line.ok == Some(false)) {
                note(ui, t, Note::Needs, |ui| {
                    let says = "This desktop differs from these settings. Install the theme to bring it in line.";
                    ui.label(inter(says, 14.0, 20.0, 400.0).color(t.text));
                });
                ui.add_space(16.0);
            }
            for (index, line) in self.status.iter().enumerate() {
                if index > 0 {
                    ui.add_space(8.0);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (name, _) = ui.allocate_exact_size(vec2(132.0, 20.0), Sense::hover());
                    let text = galley(ui, inter(line.label, 14.0, 20.0, 400.0).color(t.subtle), f32::INFINITY);
                    ui.painter().galley(name.min, text, t.subtle);
                    ui.add_space(16.0);
                    if line.ok == Some(false) {
                        let (mark, _) = ui.allocate_exact_size(vec2(16.0, 20.0), Sense::hover());
                        glyph(ui, "triangle-alert", mark.center(), t.needs_text);
                        ui.add_space(8.0);
                    }
                    let value = if line.machine {
                        mono(line.value.clone())
                    } else {
                        inter(line.value.clone(), 14.0, 20.0, 400.0)
                    };
                    // A name or a path stays on one line; hovering shows all of it.
                    let label = egui::Label::new(value.color(t.text)).selectable(true);
                    ui.add(if line.machine { label.truncate() } else { label.wrap() });
                });
            }
        });
    }

    /// The bar the form ends in. It stays in view and holds the one green
    /// button, which names its result (FM-03).
    fn save_bar(&mut self, ui: &mut Ui, t: &Tokens) {
        let shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: t.shadow_2 };
        let margin = Margin { left: 20, right: 16, top: 12, bottom: 12 };
        kade_box(ui, KADE_ROW, t.raised, t.border_subtle, Some(shadow), margin, |ui| {
            let running = self.run == Run::Running;
            let any_part = self.parts.iter().any(|on| *on);
            let installed = self.status.iter().any(|line| line.label == "Installed" && line.ok == Some(true));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if self.confirm_remove {
                    // Removing is asked twice; the answer that changes nothing is nearest.
                    if quiet_button(ui, t, "Keep it").clicked() {
                        self.confirm_remove = false;
                    }
                    if quiet_button(ui, t, "Remove").clicked() {
                        self.start_remove(ui.ctx());
                    }
                } else {
                    let install = ui
                        .add_enabled_ui(!running && any_part, |ui| {
                            primary_button(ui, t, "download", "Install the theme")
                        })
                        .inner;
                    if install.clicked() {
                        self.start_install(ui.ctx());
                    }
                    if installed && !running && quiet_button(ui, t, "Remove").clicked() {
                        self.confirm_remove = true;
                    }
                }
                ui.add_space(4.0);
                let help = match (&self.run, any_part) {
                    _ if self.confirm_remove => {
                        "Remove the theme, icons, font and wallpaper, and put this desktop back as it was before?"
                    }
                    (Run::Running, _) if self.removing => "Removing, and putting the desktop back as it was.",
                    (Run::Running, _) => "Installing. The icons take the longest the first time.",
                    (Run::Done, _) if self.removing => "Removed. Apps that are open keep the look until they are restarted.",
                    (_, false) => "Tick at least one part to install.",
                    (Run::Done, _) => "Installed. Apps that are open take the new look after a restart.",
                    _ => "Builds the theme from its sources and switches this desktop to it.",
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(inter(help, 13.0, 20.0, 400.0).color(t.subtle)).wrap());
                });
            });
        });
    }

    fn credits_window(&mut self, ui: &mut Ui, t: &Tokens) {
        let frame = egui::Frame::new()
            .fill(t.raised)
            .stroke(Stroke::new(1.0, t.border_subtle))
            .corner_radius(R_PANEL_PLAIN)
            .shadow(ui.visuals().window_shadow)
            .inner_margin(Margin { left: 24, right: 16, top: 16, bottom: 24 });
        let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let fits = ui.ctx().content_rect().size() - vec2(48.0, 48.0);
        egui::Window::new("Credits")
            .title_bar(false)
            .resizable(false)
            .movable(false)
            .frame(frame)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size(vec2(520.0_f32.min(fits.x), 480.0_f32.min(fits.y)))
            .show(ui.ctx(), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(inter("Credits", 17.0, 24.0, 600.0).color(t.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close |= icon_button(ui, t, "x", "Close").clicked();
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 12.0);
                    for (index, text) in [credits::CREDITS, credits::APP_CREDITS].into_iter().enumerate() {
                        let (intro, list) = credits::entries(text);
                        if index > 0 {
                            ui.add_space(24.0);
                        }
                        ui.label(inter(intro, 14.0, 20.0, 400.0).color(t.reading));
                        for entry in list {
                            ui.add_space(16.0);
                            ui.label(inter(entry.name, 14.0, 20.0, 600.0).color(t.text));
                            ui.label(inter(entry.by, 14.0, 20.0, 400.0).color(t.muted));
                            if !entry.note.is_empty() {
                                ui.label(inter(entry.note, 13.0, 19.0, 400.0).color(t.subtle));
                            }
                            let shown = entry.url.trim_start_matches("https://").to_string();
                            ui.hyperlink_to(inter(shown, 13.0, 19.0, 400.0), entry.url);
                        }
                    }
                });
            });
        if close {
            self.show_credits = false;
        }
    }

    /// The window has no system frame, so its edges and corners resize it.
    fn resize_zones(ui: &mut Ui, window: Rect) {
        use egui::viewport::ResizeDirection as To;
        use egui::CursorIcon as Cursor;
        let (edge, corner) = (5.0, 16.0);
        let (l, r, top, b) = (window.left(), window.right(), window.top(), window.bottom());
        let zones = [
            (To::North, Cursor::ResizeVertical, Rect::from_min_max(pos2(l + corner, top), pos2(r - corner, top + edge))),
            (To::South, Cursor::ResizeVertical, Rect::from_min_max(pos2(l + corner, b - edge), pos2(r - corner, b))),
            (To::West, Cursor::ResizeHorizontal, Rect::from_min_max(pos2(l, top + corner), pos2(l + edge, b - corner))),
            (To::East, Cursor::ResizeHorizontal, Rect::from_min_max(pos2(r - edge, top + corner), pos2(r, b - corner))),
            (To::NorthWest, Cursor::ResizeNwSe, Rect::from_min_max(pos2(l, top), pos2(l + corner, top + edge))),
            (To::NorthWest, Cursor::ResizeNwSe, Rect::from_min_max(pos2(l, top), pos2(l + edge, top + corner))),
            (To::NorthEast, Cursor::ResizeNeSw, Rect::from_min_max(pos2(r - corner, top), pos2(r, top + edge))),
            (To::NorthEast, Cursor::ResizeNeSw, Rect::from_min_max(pos2(r - edge, top), pos2(r, top + corner))),
            (To::SouthWest, Cursor::ResizeNeSw, Rect::from_min_max(pos2(l, b - edge), pos2(l + corner, b))),
            (To::SouthWest, Cursor::ResizeNeSw, Rect::from_min_max(pos2(l, b - corner), pos2(l + edge, b))),
            (To::SouthEast, Cursor::ResizeNwSe, Rect::from_min_max(pos2(r - corner, b - edge), pos2(r, b))),
            (To::SouthEast, Cursor::ResizeNwSe, Rect::from_min_max(pos2(r - edge, b - corner), pos2(r, b))),
        ];
        for (index, (direction, cursor, rect)) in zones.into_iter().enumerate() {
            let response = ui.interact(rect, ui.scope_id().with(("resize", index)), Sense::drag());
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(cursor);
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn handle_screenshot(&mut self, ui: &Ui) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frames += 1;
        ui.ctx().request_repaint();
        if self.frames == 5 {
            if let Some(parts) = self.autorun.clone() {
                self.parts = install::ALL.map(|part| parts.contains(&part));
                self.start_install(ui.ctx());
            }
        }
        if self.run == Run::Running && std::env::var("PUBLICUS_SHOW").as_deref() != Ok("running") {
            // Hold the count so the picture is taken a moment after the run ends.
            self.frames = 6;
        }
        if self.frames == 30 {
            let saved = self.screenshot_saved.clone();
            ui.ctx().request_screenshot(move |image| {
                let write = || -> Result<()> {
                    let file = std::io::BufWriter::new(std::fs::File::create(&path)?);
                    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    encoder.write_header()?.write_image_data(image.as_raw())?;
                    Ok(())
                };
                if let Err(err) = write() {
                    eprintln!("screenshot failed: {err:#}");
                }
                saved.store(true, Ordering::Relaxed);
            });
        }
        if self.screenshot_saved.load(Ordering::Relaxed) || self.frames > 600 {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    /// Nothing is drawn behind the window's rounded corners.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.drain_messages();
        if self.status_for.as_ref() != Some(&self.cfg) && self.run != Run::Running {
            self.refresh_status();
        }
        let dark = ui.visuals().dark_mode;
        let t = tokens(dark);
        let maximised = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let window = ui.max_rect();
        let corner = if maximised { 0 } else { R_PANEL_PLAIN };
        ui.painter().rect_filled(window, corner, t.canvas);

        let plain = |margin: Margin| egui::Frame::new().inner_margin(margin);
        egui::Panel::top("header")
            .frame(plain(Margin { left: 24, right: 16, top: 12, bottom: 12 }))
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui, &t, dark, maximised));
        egui::Panel::bottom("save-bar")
            .frame(plain(Margin { left: 24, right: 24, top: 12, bottom: 20 }))
            .show_separator_line(false)
            .show(ui, |ui| self.save_bar(ui, &t));
        // The scroll bar gets a gutter of its own, so it never covers a panel's edge.
        let gutter = 16.0;
        egui::CentralPanel::default()
            .frame(plain(Margin { left: 24, right: 8, top: 8, bottom: 0 }))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width() - gutter);
                    self.page_header(ui, &t);
                });
                ui.add_space(24.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut full = ui.available_rect_before_wrap();
                    full.max.x -= gutter;
                    let has_progress = !self.log.is_empty() || matches!(self.run, Run::Failed(_));
                    // Two columns with a 24 px gutter (SP-03), one when the window is narrow.
                    let columns = if full.width() < 720.0 { 1 } else { 2 };
                    let width = ((full.width() - 24.0 * (columns as f32 - 1.0)) / columns as f32).floor();
                    let mut bottom = full.top();
                    for index in 0..columns {
                        let left = full.left() + index as f32 * (width + 24.0);
                        let column = Rect::from_min_size(pos2(left, full.top()), vec2(width, 4000.0));
                        let mut ui = ui.new_child(
                            UiBuilder::new().id_salt(index).max_rect(column).layout(Layout::top_down(Align::LEFT)),
                        );
                        if index == 0 {
                            self.look(&mut ui, &t);
                        }
                        if index + 1 == columns {
                            if columns == 1 {
                                ui.add_space(16.0);
                            }
                            if has_progress {
                                self.progress(&mut ui, &t);
                                ui.add_space(16.0);
                            }
                            self.computer(&mut ui, &t);
                        }
                        bottom = bottom.max(ui.min_rect().bottom());
                    }
                    ui.allocate_rect(Rect::from_min_max(full.min, pos2(full.right(), bottom + 8.0)), Sense::hover());
                });
            });
        if self.show_credits {
            self.credits_window(ui, &t);
        }
        if !maximised {
            Self::resize_zones(ui, window);
            ui.painter().rect_stroke(window, corner, Stroke::new(1.0, t.border_strong), StrokeKind::Inside);
        }
        for url in clicked_links(ui.ctx()) {
            if let Err(err) = util::open_in_browser(&url) {
                eprintln!("could not open {url}: {err:#}");
            }
        }
        self.handle_screenshot(ui);
    }
}

pub fn run(ctx: Ctx) -> Result<()> {
    let size = std::env::var("PUBLICUS_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some([w.parse().ok()?, h.parse().ok()?])
        })
        .unwrap_or([980.0, 920.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Publicus Theme")
            .with_app_id(APP_ID)
            .with_inner_size(size)
            .with_min_inner_size([520.0, 480.0])
            // The header is the title bar, drawn in the huisstijl.
            .with_decorations(false)
            .with_transparent(true),
        ..Default::default()
    };
    let mut startup_error = None;
    let result = eframe::run_native(
        "Publicus Theme",
        options,
        Box::new(|cc| match App::new(cc, ctx) {
            Ok(app) => Ok(Box::new(app) as Box<dyn eframe::App>),
            Err(err) => {
                startup_error = Some(format!("{err:#}"));
                Err("startup failed".into())
            }
        }),
    );
    match (result, startup_error) {
        (_, Some(err)) => anyhow::bail!(err),
        (Err(err), None) => anyhow::bail!("could not open the window: {err}"),
        (Ok(()), None) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clicked_link_is_taken_from_what_egui_noted() {
        let ctx = egui::Context::default();
        let mut taken = Vec::new();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.ctx().open_url(egui::OpenUrl::new_tab(update::REPO_URL));
            ui.ctx().copy_text("kept".into());
            taken = clicked_links(ui.ctx());
        });
        assert_eq!(taken, [update::REPO_URL]);
        // Nothing but the link is taken, and the link is not left for a second opener.
        assert_eq!(output.platform_output.commands, [egui::OutputCommand::CopyText("kept".into())]);
    }
}
