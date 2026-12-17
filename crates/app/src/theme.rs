//! Colours and fonts from DESIGN.md ("Optik und Bedienung"), for Bevy and egui.

use bevy::prelude::{Alpha, Color};
use bevy_egui::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

/// One colour, usable on both sides: egui panels and the Bevy map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn egui(self) -> Color32 {
        Color32::from_rgb(self.0, self.1, self.2)
    }

    pub fn egui_alpha(self, alpha: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.0,
            self.1,
            self.2,
            (alpha.clamp(0.0, 1.0) * 255.0) as u8,
        )
    }

    pub fn bevy(self) -> Color {
        Color::srgb_u8(self.0, self.1, self.2)
    }

    pub fn bevy_alpha(self, alpha: f32) -> Color {
        self.bevy().with_alpha(alpha)
    }
}

pub const BG: Rgb = Rgb(0x0e, 0x13, 0x11);
pub const SURFACE: Rgb = Rgb(0x18, 0x20, 0x1c);
pub const TEXT: Rgb = Rgb(0xd8, 0xe2, 0xdc);
pub const TEXT_DIM: Rgb = Rgb(0x8a, 0x96, 0x8f);
pub const LINE: Rgb = Rgb(0x2a, 0x35, 0x30);
pub const OWN: Rgb = Rgb(0x4d, 0xa3, 0xff);
pub const ENEMY: Rgb = Rgb(0xff, 0x5c, 0x5c);
pub const UNKNOWN: Rgb = Rgb(0xf2, 0xc1, 0x4e);
pub const CIVILIAN: Rgb = Rgb(0x8f, 0xd6, 0x94);

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// System fonts with the symbols egui's own fonts lack (▸ ◂ ▒ ⊕ ...).
/// The first one found is added as a fallback; none found only costs symbols.
const SYMBOL_FONTS: [&str; 5] = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\seguisym.ttf",
];

fn add_symbol_font(ctx: &egui::Context) {
    let Some(bytes) = SYMBOL_FONTS.iter().find_map(|p| std::fs::read(p).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "symbols".into(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("symbols".into());
    }
    ctx.set_fonts(fonts);
}

/// The dark, flat look of the old web UI.
pub fn apply(ctx: &egui::Context) {
    add_symbol_font(ctx);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(20.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
        ]
        .into();
        // A game, not a document: text cannot be marked, the pointer never
        // turns into a text cursor.
        style.interaction.selectable_labels = false;
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.panel_fill = SURFACE.egui();
        v.window_fill = SURFACE.egui();
        v.extreme_bg_color = BG.egui();
        v.faint_bg_color = BG.egui();
        v.window_stroke = Stroke::new(1.0, LINE.egui());
        v.override_text_color = Some(TEXT.egui());
        v.selection.bg_fill = OWN.egui_alpha(0.25);
        v.selection.stroke = Stroke::new(1.0, OWN.egui());
        v.hyperlink_color = OWN.egui();
        let radius = CornerRadius::same(3);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::new(1.0, LINE.egui());
            w.fg_stroke = Stroke::new(1.0, TEXT.egui());
        }
        v.widgets.noninteractive.bg_fill = SURFACE.egui();
        v.widgets.inactive.bg_fill = BG.egui();
        v.widgets.inactive.weak_bg_fill = BG.egui();
        v.widgets.hovered.bg_fill = BG.egui();
        v.widgets.hovered.weak_bg_fill = BG.egui();
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, OWN.egui());
        v.widgets.active.bg_fill = OWN.egui_alpha(0.18);
        v.widgets.active.weak_bg_fill = OWN.egui_alpha(0.18);
        v.widgets.active.bg_stroke = Stroke::new(1.0, OWN.egui());
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE.egui());
    });
}

/// A small upper-case section heading, like the old `h2`.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(12.0)
            .strong()
            .color(TEXT_DIM.egui()),
    );
}

/// A button that shows whether it is on (like `aria-pressed`).
pub fn toggle(ui: &mut egui::Ui, on: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(egui::Button::new(text).selected(on))
}
