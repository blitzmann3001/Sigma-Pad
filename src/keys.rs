//! Einstellbare Tastenkürzel, Auslöser der Kreismenüs und Klick-daneben-Logik.

use eframe::egui::{InputState, Key, Modifiers, Pos2, Rect};
use serde::{Deserialize, Serialize};

/// Welche Taste man gedrückt hält, um ein Kreismenü zu öffnen.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Trigger {
    #[default]
    Ctrl,
    Alt,
    Shift,
}

impl Trigger {
    pub const ALL: [Trigger; 3] = [Trigger::Ctrl, Trigger::Alt, Trigger::Shift];

    pub fn label(self) -> &'static str {
        match self {
            Trigger::Ctrl => "Strg",
            Trigger::Alt => "Alt",
            Trigger::Shift => "Umschalt",
        }
    }

    /// `(Auslöser gehalten, störende andere Taste gehalten)`.
    /// Bei Strg stört Alt (AltGr = Strg+Alt), bei Alt stört Strg usw.
    pub fn state(self, m: &Modifiers) -> (bool, bool) {
        match self {
            Trigger::Ctrl => (m.ctrl, m.alt),
            Trigger::Alt => (m.alt, m.ctrl),
            Trigger::Shift => (m.shift, m.ctrl || m.alt),
        }
    }

    /// Ein anderer Auslöser, der nicht `other` ist (damit beide Kreismenüs verschieden bleiben).
    pub fn different_from(other: Trigger) -> Trigger {
        Trigger::ALL
            .into_iter()
            .find(|t| *t != other)
            .unwrap_or(Trigger::Alt)
    }
}

/// Ein Tastenkürzel: Modifier + Taste. `ctrl` ist die Befehlstaste (Strg, am Mac Cmd).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

/// Tastenkürzel, die fest im Programm stehen (und nicht belegt werden dürfen).
const RESERVED: &[(bool, bool, bool, &str)] = &[
    (true, false, false, "N"),
    (true, false, false, "O"),
    (true, false, false, "S"),
    (true, false, true, "S"),
    (true, false, false, "W"),
    (true, false, false, "Z"),
    (true, false, true, "Z"),
    (true, false, false, "Y"),
    (true, false, false, "H"),
    (true, false, false, "C"),
    (true, false, false, "X"),
    (true, false, false, "V"),
    (true, false, false, "A"),
    (true, false, false, "Tab"),
    (true, false, true, "Tab"),
    (false, false, false, "F3"),
    (false, false, true, "F3"),
];

impl Shortcut {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: Key) -> Self {
        Shortcut {
            ctrl,
            alt,
            shift,
            key: key.name().to_string(),
        }
    }

    pub fn key(&self) -> Option<Key> {
        Key::from_name(&self.key)
    }

    pub fn modifiers(&self) -> Modifiers {
        Modifiers {
            alt: self.alt,
            shift: self.shift,
            command: self.ctrl,
            ..Modifiers::NONE
        }
    }

    /// Verbraucht die Tastenkombination, wenn sie in diesem Frame gedrückt wurde.
    pub fn consume(&self, input: &mut InputState) -> bool {
        match self.key() {
            Some(k) => crate::consume_exact(input, k, self.modifiers()),
            None => false,
        }
    }

    /// Lesbare Schreibweise, z. B. „Strg+Umschalt+Leertaste“.
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Strg".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Umschalt".into());
        }
        parts.push(key_label(&self.key));
        parts.join("+")
    }

    fn is_function_key(&self) -> bool {
        self.key.len() >= 2
            && self.key.starts_with('F')
            && self.key[1..].chars().all(|c| c.is_ascii_digit())
    }

    /// Prüft, ob die Kombination sinnvoll belegt werden kann.
    /// Fehlermeldung auf Deutsch, wenn nicht.
    pub fn validate(&self, others: &[&Shortcut]) -> Result<(), String> {
        if self.key().is_none() {
            return Err("Diese Taste wird nicht unterstützt.".into());
        }
        if !(self.ctrl || self.alt) && !self.is_function_key() {
            return Err(
                "Bitte Strg oder Alt dazunehmen – sonst würde das Tippen gestört.".into(),
            );
        }
        if RESERVED
            .iter()
            .any(|(c, a, s, k)| *c == self.ctrl && *a == self.alt && *s == self.shift && *k == self.key)
        {
            return Err(format!("{} ist schon fest belegt.", self.label()));
        }
        if others.iter().any(|o| *o == self) {
            return Err(format!("{} wird schon für etwas anderes verwendet.", self.label()));
        }
        Ok(())
    }
}

fn key_label(name: &str) -> String {
    match name {
        "Space" => "Leertaste".into(),
        "Escape" => "Esc".into(),
        "Comma" => ",".into(),
        "Period" => ".".into(),
        "Minus" => "-".into(),
        "Plus" => "+".into(),
        "Semicolon" => ";".into(),
        "Slash" => "/".into(),
        "Backslash" => "\\".into(),
        "Backtick" => "`".into(),
        "OpenBracket" => "[".into(),
        "CloseBracket" => "]".into(),
        "Backspace" => "Rücktaste".into(),
        "Delete" => "Entf".into(),
        "Insert" => "Einfg".into(),
        "PageUp" => "Bild↑".into(),
        "PageDown" => "Bild↓".into(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        other => other.to_string(),
    }
}

/// Alle einstellbaren Tastenkürzel.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Shortcuts {
    pub calc: Shortcut,
    pub find: Shortcut,
    pub settings: Shortcut,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts {
            calc: Shortcut::new(true, false, false, Key::Space),
            find: Shortcut::new(true, false, false, Key::F),
            settings: Shortcut::new(true, false, false, Key::Comma),
        }
    }
}

/// Welches Kürzel wird gerade neu aufgenommen?
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Calc,
    Find,
    Settings,
}

impl Slot {
    pub const ALL: [Slot; 3] = [Slot::Calc, Slot::Find, Slot::Settings];

    pub fn label(self) -> &'static str {
        match self {
            Slot::Calc => "Rechner öffnen/schließen",
            Slot::Find => "Suchen / Ersetzen",
            Slot::Settings => "Einstellungen öffnen",
        }
    }
}

impl Shortcuts {
    pub fn get(&self, slot: Slot) -> &Shortcut {
        match slot {
            Slot::Calc => &self.calc,
            Slot::Find => &self.find,
            Slot::Settings => &self.settings,
        }
    }

    pub fn get_mut(&mut self, slot: Slot) -> &mut Shortcut {
        match slot {
            Slot::Calc => &mut self.calc,
            Slot::Find => &mut self.find,
            Slot::Settings => &mut self.settings,
        }
    }

    /// Setzt `slot` auf `new`, sofern die Kombination zulässig ist.
    pub fn assign(&mut self, slot: Slot, new: Shortcut) -> Result<(), String> {
        let others: Vec<&Shortcut> = Slot::ALL
            .into_iter()
            .filter(|s| *s != slot)
            .map(|s| self.get(s))
            .collect();
        new.validate(&others)?;
        *self.get_mut(slot) = new;
        Ok(())
    }

    pub fn reset(&mut self, slot: Slot) {
        *self.get_mut(slot) = Shortcuts::default().get(slot).clone();
    }
}

/// Aus einem Tastendruck ein Kürzel machen (für „Taste drücken …“). `None` bei reinen Modifier-Tasten.
pub fn capture(key: Key, m: &Modifiers) -> Shortcut {
    Shortcut::new(m.command || m.ctrl, m.alt, m.shift, key)
}

/// Wurde außerhalb aller Fenster geklickt?
pub fn pressed_outside(pressed: bool, pos: Option<Pos2>, rects: &[Rect]) -> bool {
    pressed && pos.is_some_and(|p| !rects.iter().any(|r| r.contains(p)))
}

/// Dateiendung für das Menü „Als … speichern“ bereinigen (`.TXT` → `txt`).
pub fn clean_format(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('.').to_lowercase();
    let ok = !s.is_empty()
        && s.chars().count() <= 12
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'));
    ok.then_some(s)
}

/// Voreingestellte Dateiformate für „Als … speichern“.
pub fn default_formats() -> Vec<String> {
    ["bat", "txt", "rtf", "md", "tex"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn default_shortcuts_and_labels() {
        let d = Shortcuts::default();
        assert_eq!(d.calc.label(), "Strg+Leertaste");
        assert_eq!(d.find.label(), "Strg+F");
        assert_eq!(d.settings.label(), "Strg+,");
        assert_eq!(
            Shortcut::new(true, false, true, Key::Enter).label(),
            "Strg+Umschalt+Enter"
        );
        assert_eq!(Shortcut::new(false, true, false, Key::F2).label(), "Alt+F2");
    }

    #[test]
    fn shortcuts_survive_json_and_missing_fields() {
        let d = Shortcuts::default();
        let json = serde_json::to_string(&d).unwrap();
        let back: Shortcuts = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        // Fehlende Felder bekommen die Standardwerte
        let partial: Shortcuts =
            serde_json::from_str(r#"{"calc":{"ctrl":true,"alt":false,"shift":false,"key":"K"}}"#)
                .unwrap();
        assert_eq!(partial.calc.label(), "Strg+K");
        assert_eq!(partial.find, Shortcuts::default().find);
    }

    #[test]
    fn key_names_round_trip_to_keys() {
        for k in [Key::Space, Key::K, Key::F2, Key::Comma, Key::Enter, Key::Num5] {
            let s = Shortcut::new(true, false, false, k);
            assert_eq!(s.key(), Some(k), "{}", s.key);
        }
        assert_eq!(
            Shortcut {
                ctrl: true,
                alt: false,
                shift: false,
                key: "Unsinn".into()
            }
            .key(),
            None
        );
    }

    #[test]
    fn assignment_rejects_conflicts_and_typing_keys() {
        let mut d = Shortcuts::default();
        // fest belegt
        assert!(d
            .assign(Slot::Calc, Shortcut::new(true, false, false, Key::S))
            .is_err());
        // schon vom Suchen belegt
        let err = d
            .assign(Slot::Calc, Shortcut::new(true, false, false, Key::F))
            .unwrap_err();
        assert!(err.contains("schon"), "{err}");
        // nackte Buchstaben würden das Tippen stören
        assert!(d
            .assign(Slot::Calc, Shortcut::new(false, false, false, Key::K))
            .is_err());
        assert!(d
            .assign(Slot::Calc, Shortcut::new(false, false, true, Key::K))
            .is_err());
        // F-Tasten gehen auch ohne Modifier
        assert!(d
            .assign(Slot::Calc, Shortcut::new(false, false, false, Key::F2))
            .is_ok());
        assert_eq!(d.calc.label(), "F2");
        // normale Kombination
        assert!(d
            .assign(Slot::Settings, Shortcut::new(true, true, false, Key::P))
            .is_ok());
        // das eigene Kürzel erneut zu setzen ist erlaubt
        let same = d.settings.clone();
        assert!(d.assign(Slot::Settings, same).is_ok());
        d.reset(Slot::Calc);
        assert_eq!(d.calc, Shortcuts::default().calc);
    }

    #[test]
    fn capture_builds_a_shortcut_from_a_key_press() {
        let m = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        let s = capture(Key::K, &m);
        assert!(s.ctrl && !s.alt && !s.shift);
        assert_eq!(s.label(), "Strg+K");
    }

    #[test]
    fn trigger_state_ignores_the_wrong_modifiers() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        };
        let altgr = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::NONE
        };
        assert_eq!(Trigger::Ctrl.state(&ctrl), (true, false));
        assert_eq!(Trigger::Ctrl.state(&altgr), (true, true));
        assert_eq!(Trigger::Alt.state(&altgr), (true, true));
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        assert_eq!(Trigger::Shift.state(&shift), (true, false));
        assert_eq!(Trigger::Ctrl.state(&shift), (false, false));
        assert_ne!(Trigger::different_from(Trigger::Ctrl), Trigger::Ctrl);
        assert_ne!(Trigger::different_from(Trigger::Alt), Trigger::Alt);
    }

    #[test]
    fn click_outside_of_all_windows() {
        let a = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 100.0));
        let b = Rect::from_min_size(pos2(400.0, 100.0), vec2(200.0, 100.0));
        assert!(!pressed_outside(true, Some(pos2(150.0, 150.0)), &[a, b]));
        assert!(!pressed_outside(true, Some(pos2(450.0, 150.0)), &[a, b]));
        assert!(pressed_outside(true, Some(pos2(350.0, 150.0)), &[a, b]));
        assert!(!pressed_outside(false, Some(pos2(350.0, 150.0)), &[a, b]));
        assert!(!pressed_outside(true, None, &[a, b]));
        assert!(pressed_outside(true, Some(pos2(1.0, 1.0)), &[]));
    }

    #[test]
    fn save_formats_are_cleaned_up() {
        assert_eq!(clean_format(".TXT"), Some("txt".into()));
        assert_eq!(clean_format("  md "), Some("md".into()));
        assert_eq!(clean_format("c++"), Some("c++".into()));
        assert_eq!(clean_format(""), None);
        assert_eq!(clean_format("."), None);
        assert_eq!(clean_format("a b"), None);
        assert_eq!(clean_format("a/b"), None);
        assert_eq!(clean_format("viel_zu_langes_format"), None);
        assert_eq!(default_formats(), vec!["bat", "txt", "rtf", "md", "tex"]);
    }
}
