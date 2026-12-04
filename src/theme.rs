//! Einstellungen, Farbpalette (hell/dunkel + Akzentfarbe) und egui-Stil.

use eframe::egui::{vec2, Color32, Context, Rounding, Stroke, Visuals};
use crate::keys::{clean_format, default_formats, Shortcut, Shortcuts, Slot, Trigger};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub accent: [u8; 3],
    pub vertical_tabs: bool,
    pub wrap: bool,
    pub line_numbers: bool,
    pub highlight_line: bool,
    pub font_size: f32,
    pub wheel_enabled: bool,
    pub wheel_at_mouse: bool,
    pub calc_comma: bool,
    /// Fenster (Rechner, Farbwähler, Info, Einstellungen) schließen bei Klick daneben
    pub close_on_outside: bool,
    /// Alt-Menü: Symbole und Satzzeichen als LaTeX-Befehle (`\pm`, `\ldots`) einfügen
    pub special_latex: bool,
    /// Alt-Menü: Akzentbuchstaben als LaTeX-Befehle (`\^e`) statt als Buchstabe (`ê`)
    pub special_letters_latex: bool,
    /// Endungen im Menü „Als … speichern“
    pub save_formats: Vec<String>,
    pub shortcuts: Shortcuts,
    /// Halten dieser Taste öffnet das LaTeX-Kreismenü / das Alt-Kreismenü
    pub wheel_trigger: Trigger,
    pub special_trigger: Trigger,
    /// Haltezeit in Sekunden, bevor ein Kreismenü erscheint
    pub wheel_delay: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            accent: ACCENTS[0].1,
            vertical_tabs: false,
            wrap: true,
            line_numbers: true,
            highlight_line: true,
            font_size: 15.0,
            wheel_enabled: true,
            wheel_at_mouse: true,
            calc_comma: true,
            close_on_outside: true,
            special_latex: true,
            special_letters_latex: false,
            save_formats: default_formats(),
            shortcuts: Shortcuts::default(),
            wheel_trigger: Trigger::Ctrl,
            special_trigger: Trigger::Alt,
            wheel_delay: 0.28,
        }
    }
}

impl Settings {
    /// Macht Werte aus einer beschädigten oder handbearbeiteten Einstellungsdatei brauchbar.
    pub fn sanitize(&mut self) {
        if self.wheel_trigger == self.special_trigger {
            self.special_trigger = Trigger::different_from(self.wheel_trigger);
        }
        self.wheel_delay = if self.wheel_delay.is_finite() {
            self.wheel_delay.clamp(0.05, 2.0)
        } else {
            0.28
        };
        self.font_size = if self.font_size.is_finite() {
            self.font_size.clamp(8.0, 40.0)
        } else {
            16.0
        };
        let mut formats: Vec<String> = Vec::new();
        for f in &self.save_formats {
            if let Some(c) = clean_format(f) {
                if !formats.contains(&c) {
                    formats.push(c);
                }
            }
        }
        formats.truncate(12);
        if formats.is_empty() {
            formats = default_formats();
        }
        self.save_formats = formats;
        // Unbrauchbare oder doppelt belegte Kürzel auf den Standard zurücksetzen
        let defaults = Shortcuts::default();
        for slot in Slot::ALL {
            let others: Vec<Shortcut> = Slot::ALL
                .iter()
                .filter(|s| **s != slot)
                .map(|s| self.shortcuts.get(*s).clone())
                .collect();
            let refs: Vec<&Shortcut> = others.iter().collect();
            if self.shortcuts.get(slot).validate(&refs).is_err() {
                *self.shortcuts.get_mut(slot) = defaults.get(slot).clone();
            }
        }
    }
}

pub const ACCENTS: [(&str, [u8; 3]); 6] = [
    ("Blau", [91, 141, 239]),
    ("Violett", [155, 113, 235]),
    ("Grün", [62, 175, 124]),
    ("Orange", [240, 145, 60]),
    ("Rot", [232, 93, 93]),
    ("Türkis", [38, 176, 190]),
];

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub border: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub math: Color32,
    pub comment: Color32,
    pub line_hl: Color32,
}

pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn contrast_text(c: Color32) -> Color32 {
    let luminance = 0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b());
    if luminance > 150.0 {
        Color32::from_rgb(24, 26, 32)
    } else {
        Color32::WHITE
    }
}

impl Palette {
    pub fn new(s: &Settings) -> Self {
        let accent = Color32::from_rgb(s.accent[0], s.accent[1], s.accent[2]);
        let c = Color32::from_rgb;
        if s.dark {
            Self {
                dark: true,
                bg: c(30, 31, 36),
                panel: c(23, 24, 28),
                border: c(46, 48, 56),
                hover: c(40, 42, 50),
                text: c(215, 218, 224),
                muted: c(125, 130, 142),
                accent,
                math: c(224, 175, 104),
                comment: c(98, 133, 92),
                line_hl: Color32::from_white_alpha(9),
            }
        } else {
            Self {
                dark: false,
                bg: c(255, 255, 255),
                panel: c(245, 246, 248),
                border: c(226, 228, 232),
                hover: c(235, 237, 241),
                text: c(36, 39, 46),
                muted: c(138, 143, 155),
                accent,
                math: c(176, 104, 18),
                comment: c(96, 130, 84),
                line_hl: Color32::from_black_alpha(10),
            }
        }
    }
}

/// Überträgt die Palette auf egui (flache Buttons, Akzentfarbe für Auswahl).
pub fn apply(ctx: &Context, p: &Palette) {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.hover;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = alpha(p.accent, 90);
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(8.0);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);

    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = p.hover;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.active.weak_bg_fill = p.border;
    v.widgets.active.bg_fill = p.border;
    v.widgets.open.weak_bg_fill = p.hover;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = Rounding::same(6.0);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 5.0);
        s.spacing.button_padding = vec2(8.0, 3.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_files_still_load_with_new_defaults() {
        // Eine Einstellungsdatei aus 1.9.2 (ohne die neuen Felder, mit dem entfernten Rechner-Schalter)
        let old = r#"{"dark":false,"font_size":18.0,"wheel_enabled":true,"calc_close_outside":false,"special_latex":false}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert!(!s.dark);
        assert_eq!(s.font_size, 18.0);
        assert!(!s.special_latex, "bestehende Wahl bleibt erhalten");
        assert!(s.close_on_outside, "neuer Schalter ist standardmäßig an");
        assert!(!s.special_letters_latex, "Akzentbuchstaben standardmäßig als Buchstabe");
        assert_eq!(s.save_formats, default_formats());
        assert_eq!(s.wheel_trigger, Trigger::Ctrl);
        assert_eq!(s.special_trigger, Trigger::Alt);
        assert!((s.wheel_delay - 0.28).abs() < 1e-6);
        assert_eq!(s.shortcuts.calc.label(), "Strg+Leertaste");
    }

    #[test]
    fn settings_round_trip_through_json() {
        let mut s = Settings::default();
        s.special_letters_latex = true;
        s.save_formats = vec!["txt".into(), "html".into()];
        s.wheel_trigger = Trigger::Shift;
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.special_letters_latex);
        assert_eq!(back.save_formats, vec!["txt", "html"]);
        assert_eq!(back.wheel_trigger, Trigger::Shift);
    }

    #[test]
    fn sanitize_repairs_broken_values() {
        let mut s = Settings::default();
        s.wheel_trigger = Trigger::Alt;
        s.special_trigger = Trigger::Alt;
        s.wheel_delay = f32::NAN;
        s.font_size = 500.0;
        s.save_formats = vec![".TXT".into(), "txt".into(), "a b".into(), "md".into()];
        s.shortcuts.calc.key = "Unsinn".into();
        s.shortcuts.find = s.shortcuts.settings.clone();
        s.sanitize();
        assert_ne!(s.wheel_trigger, s.special_trigger);
        assert!((s.wheel_delay - 0.28).abs() < 1e-6);
        assert_eq!(s.font_size, 40.0);
        assert_eq!(s.save_formats, vec!["txt", "md"]);
        assert_eq!(s.shortcuts, Shortcuts::default());
        // leere Formatliste → Standard
        s.save_formats.clear();
        s.sanitize();
        assert_eq!(s.save_formats, default_formats());
        // gültige Änderungen bleiben erhalten
        let mut ok = Settings::default();
        ok.shortcuts.calc = Shortcut::new(true, true, false, eframe::egui::Key::K);
        ok.wheel_delay = 0.5;
        let before = ok.clone();
        ok.sanitize();
        assert_eq!(ok.shortcuts, before.shortcuts);
        assert_eq!(ok.wheel_delay, 0.5);
    }

}
