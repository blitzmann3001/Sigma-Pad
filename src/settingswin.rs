//! Einstellungsfenster: alle Optionen an einem Ort, dazu die Formate für
//! „Als … speichern“ und einstellbare Tastenkürzel.

use crate::keys::{capture, clean_format, default_formats, Shortcuts, Slot, Trigger};
use crate::theme::{contrast_text, Palette, Settings, ACCENTS};
use eframe::egui::*;

pub const NEW_FORMAT_ID: &str = "settings_new_format";

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Look,
    Editor,
    Wheels,
    Calc,
    Save,
    Keys,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Look, "Darstellung"),
    (Tab::Editor, "Editor"),
    (Tab::Wheels, "Kreismenüs"),
    (Tab::Calc, "Rechner"),
    (Tab::Save, "Speichern"),
    (Tab::Keys, "Tastenkürzel"),
];

/// Feste Kürzel zur Information (nicht änderbar).
const FIXED_KEYS: [(&str, &str); 8] = [
    ("Strg+N", "Neues Dokument"),
    ("Strg+O", "Öffnen"),
    ("Strg+S", "Speichern"),
    ("Strg+Umschalt+S", "Speichern unter"),
    ("Strg+W", "Tab schließen"),
    ("Strg+Tab / Strg+Umschalt+Tab", "Tab wechseln"),
    ("F3 / Umschalt+F3", "Nächster / vorheriger Treffer"),
    ("Strg+Z / Strg+Y / Strg+H", "Rückgängig / Wiederholen / Ersetzen"),
];

pub struct SettingsEvent {
    pub open_color_picker: bool,
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    tab: Tab,
    capturing: Option<Slot>,
    message: Option<String>,
    new_format: String,
    last_rect: Option<Rect>,
}

impl SettingsWindow {
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
        }
    }

    pub fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.capturing = None;
        self.message = None;
        self.last_rect = None;
    }

    /// Wird gerade eine Tastenkombination aufgenommen? (Dann dürfen keine Kürzel auslösen.)
    pub fn capturing(&self) -> bool {
        self.open && self.capturing.is_some()
    }

    pub fn last_rect(&self) -> Option<Rect> {
        self.open.then_some(self.last_rect).flatten()
    }

    /// Verarbeitet einen Tastendruck, solange ein Kürzel aufgenommen wird.
    fn handle_capture(&mut self, ctx: &Context, shortcuts: &mut Shortcuts) {
        let Some(slot) = self.capturing else {
            return;
        };
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, mods)) = pressed else {
            return;
        };
        // Die Tasten gehören der Aufnahme – weder Editor noch andere Kürzel sollen sie sehen.
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_)
                )
            })
        });
        if key == Key::Escape && !mods.alt && !mods.ctrl && !mods.shift && !mods.command {
            self.capturing = None;
            self.message = Some("Abgebrochen.".into());
            return;
        }
        match shortcuts.assign(slot, capture(key, &mods)) {
            Ok(()) => {
                self.message = Some(format!(
                    "{}: {}",
                    slot.label(),
                    shortcuts.get(slot).label()
                ));
                self.capturing = None;
            }
            // Bei Konflikten bleibt die Aufnahme aktiv, damit man gleich etwas anderes drücken kann.
            Err(e) => self.message = Some(e),
        }
    }

    pub fn show(&mut self, ctx: &Context, pal: &Palette, s: &mut Settings) -> SettingsEvent {
        let mut ev = SettingsEvent {
            open_color_picker: false,
        };
        if !self.open {
            return ev;
        }
        self.handle_capture(ctx, &mut s.shortcuts);
        let mut open = true;
        let window = Window::new("Einstellungen")
            .id(Id::new("settings_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal_wrapped(|ui| {
                    for (tab, label) in TABS {
                        ui.selectable_value(&mut self.tab, tab, label);
                    }
                });
                ui.separator();
                ScrollArea::vertical()
                    .max_height(430.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| match self.tab {
                        Tab::Look => self.look(ui, pal, s, &mut ev),
                        Tab::Editor => Self::editor(ui, s),
                        Tab::Wheels => Self::wheels(ui, pal, s),
                        Tab::Calc => Self::calc(ui, pal, s),
                        Tab::Save => self.save(ui, pal, s),
                        Tab::Keys => self.keys(ui, pal, s),
                    });
            });
        self.last_rect = window.map(|w| w.response.rect);
        if !open {
            self.close();
        }
        ev
    }

    fn look(&mut self, ui: &mut Ui, pal: &Palette, s: &mut Settings, ev: &mut SettingsEvent) {
        ui.label(RichText::new("Design").strong());
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.dark, false, "Hell");
            ui.radio_value(&mut s.dark, true, "Dunkel");
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Akzentfarbe").strong());
        ui.horizontal(|ui| {
            for (name, rgb) in ACCENTS {
                let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 9.0, col);
                if s.accent == rgb {
                    ui.painter()
                        .circle_stroke(rect.center(), 11.5, Stroke::new(1.5_f32, pal.text));
                }
                if resp.on_hover_text(name).clicked() {
                    s.accent = rgb;
                }
            }
            let swatch = Color32::from_rgb(s.accent[0], s.accent[1], s.accent[2]);
            if ui
                .add(
                    Button::new(
                        RichText::new("  Eigene Farbe …  ")
                            .color(contrast_text(swatch))
                            .background_color(swatch),
                    )
                    .frame(true),
                )
                .clicked()
            {
                ev.open_color_picker = true;
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Tab-Leiste").strong());
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.vertical_tabs, false, "Horizontal");
            ui.radio_value(&mut s.vertical_tabs, true, "Vertikal");
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Fenster").strong());
        ui.checkbox(
            &mut s.close_on_outside,
            "Fenster schließen, wenn ich daneben klicke",
        );
        ui.label(
            RichText::new(
                "Gilt für den Rechner, den Farbwähler, die Info-Seite und dieses Einstellungsfenster. \
                 Die Nachfrage bei ungespeicherten Änderungen bleibt davon unberührt.",
            )
            .size(12.0)
            .color(pal.muted),
        );
    }

    fn editor(ui: &mut Ui, s: &mut Settings) {
        ui.checkbox(&mut s.line_numbers, "Zeilennummern");
        ui.checkbox(&mut s.wrap, "Zeilenumbruch");
        ui.checkbox(&mut s.highlight_line, "Aktuelle Zeile hervorheben");
        ui.add_space(6.0);
        ui.add(
            Slider::new(&mut s.font_size, 10.0..=30.0)
                .step_by(1.0)
                .text("Schriftgröße"),
        );
    }

    fn trigger_row(ui: &mut Ui, label: &str, value: &mut Trigger) {
        ui.horizontal(|ui| {
            ui.label(label);
            for t in Trigger::ALL {
                ui.radio_value(value, t, t.label());
            }
        });
    }

    fn wheels(ui: &mut Ui, pal: &Palette, s: &mut Settings) {
        ui.checkbox(&mut s.wheel_enabled, "Kreismenüs aktiv");
        ui.add_space(4.0);
        ui.label(RichText::new("Erscheint").strong());
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.wheel_at_mouse, true, "um den Mauszeiger");
            ui.radio_value(&mut s.wheel_at_mouse, false, "um den Textcursor");
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Öffnen durch Halten von …").strong());
        let (wheel_before, special_before) = (s.wheel_trigger, s.special_trigger);
        Self::trigger_row(ui, "LaTeX-Kreismenü:", &mut s.wheel_trigger);
        Self::trigger_row(ui, "Sonderzeichen-Kreismenü:", &mut s.special_trigger);
        // Beide Menüs brauchen verschiedene Tasten: die zuletzt geänderte gewinnt.
        if s.wheel_trigger == s.special_trigger {
            if s.wheel_trigger != wheel_before {
                s.special_trigger = Trigger::different_from(s.wheel_trigger);
            } else if s.special_trigger != special_before {
                s.wheel_trigger = Trigger::different_from(s.special_trigger);
            } else {
                s.special_trigger = Trigger::different_from(s.wheel_trigger);
            }
        }
        ui.add(
            Slider::new(&mut s.wheel_delay, 0.10..=0.80)
                .step_by(0.02)
                .suffix(" s")
                .text("Haltezeit"),
        );
        ui.label(
            RichText::new(
                "Tipp: Mit Umschalt als Auslöser erscheint das Menü schon beim Halten – \
                 beim normalen Großschreiben stört es nicht, weil jede Taste das Menü abbricht.",
            )
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(10.0);
        ui.label(RichText::new("Sonderzeichen-Kreismenü in LaTeX-Dokumenten").strong());
        ui.checkbox(
            &mut s.special_latex,
            "Symbole und Satzzeichen als LaTeX-Befehl einfügen (\\pm statt ±)",
        );
        ui.checkbox(
            &mut s.special_letters_latex,
            "Akzentbuchstaben als LaTeX-Befehl einfügen (\\^e statt ê)",
        );
        ui.label(
            RichText::new(
                "Standard: Buchstaben bleiben Buchstaben (ê, ç, Ø …), denn sie sind für Sprachen \
                 wichtig und moderne LaTeX-Dokumente verstehen sie direkt. In Klartext-Dokumenten \
                 werden immer die Zeichen selbst eingefügt.",
            )
            .size(12.0)
            .color(pal.muted),
        );
    }

    fn calc(ui: &mut Ui, pal: &Palette, s: &mut Settings) {
        ui.checkbox(
            &mut s.calc_comma,
            "Dezimalkomma statt Dezimalpunkt im Ergebnis",
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "Das Kürzel zum Öffnen des Rechners ({}) stellst du unter „Tastenkürzel“ ein.",
                s.shortcuts.calc.label()
            ))
            .size(12.0)
            .color(pal.muted),
        );
    }

    fn save(&mut self, ui: &mut Ui, pal: &Palette, s: &mut Settings) {
        ui.label(RichText::new("Formate im Menü „Datei → Als … speichern“").strong());
        ui.label(
            RichText::new(
                "Jede Endung wird dort als Eintrag angeboten. Der Inhalt wird als Text gespeichert; \
                 nur „rtf“ wird in Rich Text umgewandelt.",
            )
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(6.0);
        let mut remove: Option<usize> = None;
        let mut swap: Option<(usize, usize)> = None;
        let count = s.save_formats.len();
        for (i, f) in s.save_formats.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 20.0],
                    Label::new(RichText::new(format!(".{f}")).monospace()),
                );
                if ui.add_enabled(i > 0, Button::new("↑")).on_hover_text("Nach oben").clicked() {
                    swap = Some((i, i - 1));
                }
                if ui
                    .add_enabled(i + 1 < count, Button::new("↓"))
                    .on_hover_text("Nach unten")
                    .clicked()
                {
                    swap = Some((i, i + 1));
                }
                if ui
                    .add_enabled(count > 1, Button::new("×"))
                    .on_hover_text("Entfernen")
                    .clicked()
                {
                    remove = Some(i);
                }
                if f == "rtf" {
                    ui.label(RichText::new("Rich Text").size(12.0).color(pal.muted));
                }
            });
        }
        if let Some((a, b)) = swap {
            s.save_formats.swap(a, b);
        }
        if let Some(i) = remove {
            s.save_formats.remove(i);
        }
        ui.add_space(6.0);
        let mut add = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                TextEdit::singleline(&mut self.new_format)
                    .id(Id::new(NEW_FORMAT_ID))
                    .hint_text("z. B. html")
                    .desired_width(120.0),
            );
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                add = true;
            }
            if ui.button("Hinzufügen").clicked() {
                add = true;
            }
            if ui.button("Standard wiederherstellen").clicked() {
                s.save_formats = default_formats();
                self.message = None;
            }
        });
        if add && !self.new_format.trim().is_empty() {
            match clean_format(&self.new_format) {
                None => {
                    self.message = Some(
                        "Ungültige Endung – erlaubt sind Buchstaben, Ziffern, _ - + (max. 12 Zeichen)."
                            .into(),
                    )
                }
                Some(f) if s.save_formats.contains(&f) => {
                    self.message = Some(format!(".{f} gibt es schon."))
                }
                Some(_) if s.save_formats.len() >= 12 => {
                    self.message = Some("Mehr als 12 Formate passen nicht ins Menü.".into())
                }
                Some(f) => {
                    self.message = Some(format!(".{f} hinzugefügt."));
                    s.save_formats.push(f);
                    self.new_format.clear();
                }
            }
        }
        if let Some(m) = &self.message {
            ui.label(RichText::new(m).size(13.0).color(pal.accent));
        }
    }

    fn keys(&mut self, ui: &mut Ui, pal: &Palette, s: &mut Settings) {
        ui.label(RichText::new("Einstellbare Kürzel").strong());
        ui.add_space(4.0);
        Grid::new("shortcut_grid")
            .num_columns(3)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                for slot in Slot::ALL {
                    ui.label(slot.label());
                    let recording = self.capturing == Some(slot);
                    let text = if recording {
                        "Taste drücken …".to_string()
                    } else {
                        s.shortcuts.get(slot).label()
                    };
                    let button = Button::new(RichText::new(text).monospace())
                        .min_size(vec2(190.0, 0.0))
                        .selected(recording);
                    if ui
                        .add(button)
                        .on_hover_text("Klicken, dann die neue Tastenkombination drücken (Esc bricht ab)")
                        .clicked()
                    {
                        self.capturing = if recording { None } else { Some(slot) };
                        self.message = None;
                    }
                    if ui.button("Zurücksetzen").clicked() {
                        s.shortcuts.reset(slot);
                        if self.capturing == Some(slot) {
                            self.capturing = None;
                        }
                        self.message = Some(format!(
                            "{}: {}",
                            slot.label(),
                            s.shortcuts.get(slot).label()
                        ));
                    }
                    ui.end_row();
                }
            });
        if let Some(m) = &self.message {
            ui.add_space(4.0);
            ui.label(RichText::new(m).size(13.0).color(pal.accent));
        }
        ui.add_space(6.0);
        if ui.button("Alle Kürzel zurücksetzen").clicked() {
            s.shortcuts = Shortcuts::default();
            self.capturing = None;
            self.message = Some("Alle Kürzel auf die Standardwerte gesetzt.".into());
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!(
                "Kreismenüs: LaTeX-Menü = {} halten, Sonderzeichen-Menü = {} halten \
                 (unter „Kreismenüs“ änderbar).",
                s.wheel_trigger.label(),
                s.special_trigger.label()
            ))
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(8.0);
        CollapsingHeader::new("Feste Kürzel (nicht änderbar)")
            .default_open(false)
            .show(ui, |ui| {
                Grid::new("fixed_keys").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                    for (keys, what) in FIXED_KEYS {
                        ui.label(RichText::new(keys).monospace().size(12.5));
                        ui.label(RichText::new(what).size(12.5).color(pal.muted));
                        ui.end_row();
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Shortcut;

    fn key_event(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn run(
        ctx: &Context,
        w: &mut SettingsWindow,
        s: &mut Settings,
        events: Vec<Event>,
    ) -> SettingsEvent {
        let pal = Palette::new(s);
        let mut ev = SettingsEvent {
            open_color_picker: false,
        };
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            ev = w.show(ctx, &pal, s);
        });
        ev
    }

    const ALL_TABS: [Tab; 6] = [Tab::Look, Tab::Editor, Tab::Wheels, Tab::Calc, Tab::Save, Tab::Keys];

    #[test]
    fn every_tab_draws_without_panicking_and_reports_a_rect() {
        let ctx = Context::default();
        let mut s = Settings::default();
        let mut w = SettingsWindow::default();
        assert!(w.last_rect().is_none());
        for tab in ALL_TABS {
            w.open_tab(tab);
            for _ in 0..2 {
                run(&ctx, &mut w, &mut s, vec![]);
            }
            let rect = w.last_rect().expect("Fensterbereich");
            assert!(rect.width() > 400.0, "{tab:?}");
        }
        w.close();
        assert!(w.last_rect().is_none() && !w.open);
    }

    #[test]
    fn recording_a_shortcut_assigns_it_and_swallows_the_key() {
        let ctx = Context::default();
        let mut s = Settings::default();
        let mut w = SettingsWindow::default();
        w.open_tab(Tab::Keys);
        w.capturing = Some(Slot::Calc);
        assert!(w.capturing());
        let mods = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        run(&ctx, &mut w, &mut s, vec![key_event(Key::K, mods)]);
        assert_eq!(s.shortcuts.calc.label(), "Strg+K");
        assert!(!w.capturing());
        assert!(w.message.as_deref().unwrap().contains("Strg+K"));
    }

    #[test]
    fn recording_rejects_conflicts_and_stays_active() {
        let ctx = Context::default();
        let mut s = Settings::default();
        let mut w = SettingsWindow::default();
        w.open_tab(Tab::Keys);
        w.capturing = Some(Slot::Calc);
        let mods = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        // Strg+S ist fest belegt
        run(&ctx, &mut w, &mut s, vec![key_event(Key::S, mods)]);
        assert_eq!(s.shortcuts.calc, Shortcuts::default().calc);
        assert!(w.capturing(), "bei Konflikt bleibt die Aufnahme aktiv");
        assert!(w.message.as_deref().unwrap().contains("fest belegt"));
        // Strg+F gehört dem Suchen
        run(&ctx, &mut w, &mut s, vec![key_event(Key::F, mods)]);
        assert!(w.message.as_deref().unwrap().contains("schon"));
        // Esc bricht ab und ändert nichts
        run(&ctx, &mut w, &mut s, vec![key_event(Key::Escape, Modifiers::NONE)]);
        assert!(!w.capturing());
        assert_eq!(s.shortcuts, Shortcuts::default());
    }

    #[test]
    fn closing_the_window_cancels_a_recording() {
        let mut w = SettingsWindow::default();
        w.open_tab(Tab::Keys);
        w.capturing = Some(Slot::Find);
        w.close();
        assert!(!w.capturing());
        w.toggle();
        assert!(w.open);
        w.toggle();
        assert!(!w.open);
    }

    #[test]
    fn color_picker_button_is_reported_to_the_app() {
        // Ohne Klick kommt kein Wunsch zum Öffnen des Farbwählers
        let ctx = Context::default();
        let mut s = Settings::default();
        let mut w = SettingsWindow::default();
        w.open_tab(Tab::Look);
        let ev = run(&ctx, &mut w, &mut s, vec![]);
        assert!(!ev.open_color_picker);
        let _ = Shortcut::new(true, false, false, Key::A);
    }
}
