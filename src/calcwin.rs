//! Rechner-Fenster (Strg+Leertaste): schnelle Rechnungen, Gleichungen und
//! Funktionen aus dem Dokument. Die eigentliche Mathematik steckt in `calc.rs`.

use crate::calc::{Engine, Kind, Output, Store};
use crate::consume_exact;
use crate::theme::Palette;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::*;

pub const INPUT_ID: &str = "calc_input";
pub const QUERY_ID: &str = "calc_query";

/// Wohin das Ergebnis im Dokument geschrieben wird (Zeichenindizes).
#[derive(Clone, Debug, Default)]
struct Origin {
    /// Auswahl beim Öffnen
    sel: (usize, usize),
    /// Einfügestelle hinter der Zeile bzw. Auswahl (vor `\\`, `$` und Kommentar)
    line_end: usize,
    /// Die Zeile endet schon mit „=“
    ends_with_eq: bool,
    /// Die Zeile enthält Mathe-Dollarzeichen
    has_dollar: bool,
}

pub enum CalcEvent {
    None,
    Insert { from: usize, to: usize, text: String },
    Close,
}

#[derive(Default)]
pub struct CalcWindow {
    pub open: bool,
    input: String,
    prefill: String,
    engine: Engine,
    out: Option<Output>,
    last_input: Option<String>,
    /// Zweites Feld: Fragen zur erkannten Definition (`f(2)`, `f(x)=9`, `f'(x)` …)
    query: String,
    query_out: Option<Output>,
    last_query: Option<String>,
    /// Rechner inkl. der gerade erkannten (noch nicht gemerkten) Definition
    query_engine: Option<Engine>,
    doc_len: usize,
    origin: Origin,
    history: Vec<(String, String)>,
    status: Option<String>,
    request_focus: bool,
    request_query_focus: bool,
    select_all: bool,
    /// egui entzieht einem Feld bei Escape schon zu Frame-Beginn den Fokus –
    /// deshalb merken wir uns, ob es im Frame davor den Fokus hatte.
    had_focus: bool,
    had_query_focus: bool,
    /// Fensterbereich im letzten Frame (für „Klick daneben schließt“ in `main.rs`)
    last_rect: Option<Rect>,
}

#[derive(PartialEq, Clone, Copy)]
enum Action {
    Primary,
    Alt,
    Copy,
    Remember,
}

/// Auf welches Ergebnis bezieht sich eine Aktion?
#[derive(PartialEq, Clone, Copy, Debug)]
enum Target {
    Main,
    Query,
}

/// Index des ersten unmaskierten `%` (LaTeX-Kommentar) in `chars[from..to]`.
fn comment_start(chars: &[char], from: usize, to: usize) -> Option<usize> {
    let mut prev_backslash = false;
    for (k, &c) in chars.iter().enumerate().take(to).skip(from) {
        if c == '%' && !prev_backslash {
            return Some(k);
        }
        prev_backslash = c == '\\' && !prev_backslash;
    }
    None
}

/// Beispielfragen für das zweite Feld, passend zur erkannten Definition.
fn query_hint(out: &Output) -> String {
    match &out.store {
        Some(Store::Func(n, f)) if f.params.len() == 1 => {
            format!("z. B.  {n}(2)  ·  {n}(x)=9  ·  {n}'(x)")
        }
        Some(Store::Func(n, f)) => {
            format!("z. B.  {n}({})", vec!["2"; f.params.len()].join(", "))
        }
        Some(Store::Var(n, _)) => format!("z. B.  {n}*2  ·  2{n}=10"),
        None => String::new(),
    }
}

/// Zeichnet ein Ergebnis (Hauptfeld groß, Antwortfeld etwas kleiner).
fn draw_output(
    ui: &mut Ui,
    pal: &Palette,
    out: &Output,
    error_color: Color32,
    size: f32,
    empty_text: &str,
) {
    match out.kind {
        Kind::Empty => {
            ui.label(RichText::new(empty_text).color(pal.muted));
        }
        Kind::Error => {
            ui.label(RichText::new(&out.main).size(15.0).color(error_color));
        }
        _ => {
            let color = match out.kind {
                Kind::Defined | Kind::Truth => pal.text,
                _ => pal.accent,
            };
            ui.add(Label::new(RichText::new(&out.main).size(size).color(color)).selectable(true));
            for d in &out.details {
                ui.add(Label::new(RichText::new(d).size(14.0).color(pal.muted)).selectable(true));
            }
        }
    }
}

impl CalcWindow {
    pub fn close(&mut self) {
        self.open = false;
        self.last_rect = None;
    }

    /// Fensterbereich des zuletzt gezeichneten Rechners.
    pub fn last_rect(&self) -> Option<Rect> {
        self.open.then_some(self.last_rect).flatten()
    }

    fn main_focused(ctx: &Context) -> bool {
        ctx.memory(|m| m.focused() == Some(Id::new(INPUT_ID)))
    }

    fn query_focused(ctx: &Context) -> bool {
        ctx.memory(|m| m.focused() == Some(Id::new(QUERY_ID)))
    }

    /// Öffnet den Rechner mit der Auswahl bzw. der Cursor-Zeile als Eingabe.
    pub fn open(&mut self, text: &str, sel: Option<(usize, usize)>, comma: bool) {
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        let (a, b) = sel.map_or((n, n), |(a, b)| (a.min(n), b.min(n)));
        let mut origin = Origin {
            sel: (a, b),
            ..Origin::default()
        };
        let input;
        if b > a {
            let s: String = chars[a..b].iter().collect();
            input = s.replace(['\r', '\n'], " ").trim().to_string();
            origin.line_end = b;
            origin.ends_with_eq = input.ends_with('=');
            origin.has_dollar = input.contains('$');
        } else {
            let mut start = a;
            while start > 0 && chars[start - 1] != '\n' {
                start -= 1;
            }
            let mut end = a;
            while end < n && chars[end] != '\n' {
                end += 1;
            }
            if end > start && chars[end - 1] == '\r' {
                end -= 1;
            }
            input = chars[start..end].iter().collect::<String>().trim().to_string();
            origin.has_dollar = chars[start..end].contains(&'$');
            // Einfügestelle: vor Kommentar, `\\` und schließendem `$`
            let mut e = end;
            if let Some(c) = comment_start(&chars, start, end) {
                e = c;
            }
            let trim = |e: &mut usize| {
                while *e > start && chars[*e - 1].is_whitespace() {
                    *e -= 1;
                }
            };
            trim(&mut e);
            if e >= start + 2 && chars[e - 1] == '\\' && chars[e - 2] == '\\' {
                e -= 2;
                trim(&mut e);
            }
            let dollars = chars[start..end].iter().filter(|&&c| c == '$').count();
            if dollars > 0 && dollars % 2 == 0 {
                while e > start && chars[e - 1] == '$' {
                    e -= 1;
                }
                trim(&mut e);
            }
            origin.line_end = e;
            origin.ends_with_eq = e > start && chars[e - 1] == '=';
        }
        self.engine.comma = comma;
        self.engine.scan_document(text);
        self.doc_len = text.len();
        self.out = Some(self.engine.evaluate(&input));
        self.last_input = Some(input.clone());
        self.prefill = input.clone();
        self.input = input;
        self.origin = origin;
        self.status = None;
        self.open = true;
        self.had_focus = false;
        self.had_query_focus = false;
        self.query.clear();
        self.query_out = None;
        self.rebuild_query_engine();
        // Liegt der Cursor auf einer Definition, kommt man direkt zur Frage dazu.
        let on_definition = self.out.as_ref().is_some_and(|o| o.kind == Kind::Defined);
        self.request_query_focus = on_definition;
        self.request_focus = !on_definition;
        self.select_all = !on_definition;
    }

    /// Baut den Rechner für das zweite Feld: bisheriger Stand plus die erkannte Definition.
    fn rebuild_query_engine(&mut self) {
        self.query_engine = match &self.out {
            Some(out) if out.kind == Kind::Defined => {
                let mut e = self.engine.clone();
                e.commit(out);
                Some(e)
            }
            _ => None,
        };
        self.last_query = None;
    }

    fn history_push(&mut self, input: &str, out: &Output) {
        let entry = (input.trim().to_string(), out.main.clone());
        if entry.0.is_empty() || self.history.last() == Some(&entry) {
            return;
        }
        self.history.push(entry);
        if self.history.len() > 30 {
            self.history.remove(0);
        }
    }

    fn act(&mut self, action: Action, target: Target, ctx: &Context, latex_doc: bool) -> CalcEvent {
        let out = match target {
            Target::Main => self.out.clone(),
            Target::Query => self.query_out.clone(),
        };
        let Some(out) = out else {
            return CalcEvent::None;
        };
        let text_of = |ins: &crate::calc::Insert| -> String {
            if latex_doc {
                ins.latex.clone()
            } else {
                ins.plain.clone()
            }
        };
        match action {
            Action::Copy => {
                if let Some(ins) = &out.primary {
                    ctx.copy_text(text_of(ins));
                    self.status = Some("In die Zwischenablage kopiert".into());
                }
                CalcEvent::None
            }
            Action::Remember => {
                // Definition aus dem Hauptfeld für die Sitzung merken
                let Some(main) = self.out.clone().filter(|o| o.kind == Kind::Defined) else {
                    return CalcEvent::None;
                };
                self.engine.commit(&main);
                let key = self.input.clone();
                self.history_push(&key, &main);
                self.status = Some(format!("Gemerkt: {}", main.main));
                self.request_query_focus = true;
                CalcEvent::None
            }
            Action::Primary | Action::Alt => {
                if out.kind == Kind::Defined {
                    // eine Definition lässt sich nur merken, nicht einfügen
                    self.engine.commit(&out);
                    let key = match target {
                        Target::Main => self.input.clone(),
                        Target::Query => self.query.clone(),
                    };
                    self.history_push(&key, &out);
                    self.status = Some(format!("Gemerkt: {}", out.main));
                    self.request_query_focus = target == Target::Main;
                    return CalcEvent::None;
                }
                let ins = if action == Action::Alt {
                    out.alt.as_ref().map(|(_, i)| i)
                } else {
                    out.primary.as_ref()
                };
                let Some(ins) = ins else {
                    self.status = Some("Dafür gibt es nichts einzufügen".into());
                    return CalcEvent::None;
                };
                let text = text_of(ins);
                let o = self.origin.clone();
                let (event, key) = match target {
                    Target::Query => {
                        // Antwort auf die Frage: neue Zeile hinter der Definition
                        let body = if ins.newline {
                            text
                        } else {
                            format!("{} = {}", self.query.trim(), text)
                        };
                        let body = if latex_doc && o.has_dollar {
                            format!("${body}$")
                        } else {
                            body
                        };
                        (
                            CalcEvent::Insert {
                                from: o.line_end,
                                to: o.line_end,
                                text: format!("\n{body}"),
                            },
                            self.query.clone(),
                        )
                    }
                    Target::Main => {
                        let unchanged =
                            !self.prefill.is_empty() && self.input.trim() == self.prefill.trim();
                        let event = if unchanged {
                            let text = if ins.newline && latex_doc && o.has_dollar {
                                format!("${text}$")
                            } else {
                                text
                            };
                            let inserted = if ins.newline {
                                format!("\n{text}")
                            } else if o.ends_with_eq {
                                format!(" {text}")
                            } else {
                                format!(" = {text}")
                            };
                            CalcEvent::Insert {
                                from: o.line_end,
                                to: o.line_end,
                                text: inserted,
                            }
                        } else {
                            CalcEvent::Insert {
                                from: o.sel.0,
                                to: o.sel.1,
                                text,
                            }
                        };
                        (event, self.input.clone())
                    }
                };
                self.engine.commit(&out);
                self.history_push(&key, &out);
                self.open = false;
                event
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        pal: &Palette,
        comma: &mut bool,
        shortcut: &str,
        doc_text: &str,
        latex_doc: bool,
    ) -> CalcEvent {
        if !self.open {
            return CalcEvent::None;
        }
        let id = Id::new(INPUT_ID);
        let qid = Id::new(QUERY_ID);
        let (now_main, now_query) = (Self::main_focused(ctx), Self::query_focused(ctx));
        let focus_query = if now_query {
            true
        } else if now_main {
            false
        } else {
            self.had_query_focus
        };
        let any_focus = now_main || now_query || self.had_focus || self.had_query_focus;
        let (enter, alt_enter, esc) = if any_focus {
            ctx.input_mut(|i| {
                (
                    consume_exact(i, Key::Enter, Modifiers::NONE),
                    consume_exact(i, Key::Enter, Modifiers::SHIFT),
                    consume_exact(i, Key::Escape, Modifiers::NONE),
                )
            })
        } else {
            (false, false, false)
        };
        if esc {
            self.open = false;
            return CalcEvent::Close;
        }

        let mut dirty = self.last_input.is_none();
        if self.engine.comma != *comma {
            self.engine.comma = *comma;
            dirty = true;
        }
        if doc_text.len() != self.doc_len {
            // Das Dokument wurde währenddessen geändert: Funktionen neu einlesen.
            self.engine.scan_document(doc_text);
            self.doc_len = doc_text.len();
            dirty = true;
        }

        let main_defined = self.out.as_ref().is_some_and(|o| o.kind == Kind::Defined);
        let mut request: Option<(Action, Target)> = if enter {
            Some(if focus_query {
                (Action::Primary, Target::Query)
            } else if main_defined {
                (Action::Remember, Target::Main)
            } else {
                (Action::Primary, Target::Main)
            })
        } else if alt_enter {
            Some((
                Action::Alt,
                if focus_query { Target::Query } else { Target::Main },
            ))
        } else {
            None
        };
        let mut open = true;
        let error_color = if pal.dark {
            Color32::from_rgb(232, 118, 126)
        } else {
            Color32::from_rgb(190, 55, 55)
        };
        let mut chosen_history: Option<String> = None;
        let mut comma_changed = false;

        let window = Window::new("Rechner")
            .id(Id::new("calc_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 64.0])
            .show(ctx, |ui| {
                ui.set_width(470.0);
                if std::mem::take(&mut self.select_all) {
                    let mut st = TextEditState::load(ctx, id).unwrap_or_default();
                    let n = self.input.chars().count();
                    st.cursor.set_char_range(Some(CCursorRange::two(
                        CCursor::new(0),
                        CCursor::new(n),
                    )));
                    st.store(ctx, id);
                }
                let resp = ui.add(
                    TextEdit::singleline(&mut self.input)
                        .id(id)
                        .font(FontId::monospace(18.0))
                        .hint_text(
                            RichText::new("z. B.  2+2*2  ·  x²=6  ·  f'(x)  ·  lim")
                                .italics()
                                .size(15.0)
                                .color(pal.muted.gamma_multiply(0.7)),
                        )
                        .desired_width(f32::INFINITY)
                        .margin(vec2(8.0, 6.0)),
                );
                if std::mem::take(&mut self.request_focus) {
                    resp.request_focus();
                }
                if resp.changed() {
                    dirty = true;
                    self.status = None;
                }
                if dirty {
                    self.out = Some(self.engine.evaluate(&self.input));
                    self.last_input = Some(self.input.clone());
                    self.rebuild_query_engine();
                }

                ui.add_space(8.0);
                let main_out = self.out.clone();
                if let Some(out) = &main_out {
                    Frame::none()
                        .fill(pal.bg)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(58.0);
                            draw_output(
                                ui,
                                pal,
                                out,
                                error_color,
                                26.0,
                                "Rechnung, Gleichung, Funktion, Ableitung f'(x) oder Grenzwert \
                                 lim eingeben – die aktuelle Zeile ist schon vorbereitet.",
                            );
                        });
                }

                // ── Zweites Feld: Fragen zur erkannten Definition ──
                let definition = main_out
                    .as_ref()
                    .filter(|o| o.kind == Kind::Defined)
                    .cloned();
                if let Some(def) = &definition {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Frage dazu – sofort, ohne vorher zu merken")
                            .size(12.0)
                            .color(pal.muted),
                    );
                    let qresp = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id(qid)
                            .font(FontId::monospace(18.0))
                            .hint_text(
                                RichText::new(query_hint(def))
                                    .italics()
                                    .size(15.0)
                                    .color(pal.muted.gamma_multiply(0.7)),
                            )
                            .desired_width(f32::INFINITY)
                            .margin(vec2(8.0, 6.0)),
                    );
                    if std::mem::take(&mut self.request_query_focus) {
                        qresp.request_focus();
                    }
                    if qresp.changed() {
                        self.last_query = None;
                        self.status = None;
                    }
                    if self.last_query.as_deref() != Some(self.query.as_str()) {
                        self.query_out = self
                            .query_engine
                            .as_ref()
                            .map(|e| e.evaluate(&self.query));
                        self.last_query = Some(self.query.clone());
                    }
                    if let Some(q) = self.query_out.clone().filter(|q| q.kind != Kind::Empty) {
                        ui.add_space(6.0);
                        Frame::none()
                            .fill(pal.bg)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                draw_output(ui, pal, &q, error_color, 24.0, "");
                            });
                    }
                } else {
                    self.query_out = None;
                }

                // ── Schaltflächen: beziehen sich auf die Antwort, sonst auf das Hauptfeld ──
                ui.add_space(6.0);
                let query_result = definition
                    .as_ref()
                    .and_then(|_| self.query_out.clone())
                    .filter(|q| q.primary.is_some());
                ui.horizontal(|ui| {
                    if let Some(q) = &query_result {
                        if ui
                            .add(Button::new("Einfügen").shortcut_text("Enter"))
                            .clicked()
                        {
                            request = Some((Action::Primary, Target::Query));
                        }
                        if let Some((name, _)) = &q.alt {
                            if ui
                                .add(
                                    Button::new(format!("{name} einfügen"))
                                        .shortcut_text("Umschalt+Enter"),
                                )
                                .clicked()
                            {
                                request = Some((Action::Alt, Target::Query));
                            }
                        }
                        if ui.add(Button::new("Kopieren")).clicked() {
                            request = Some((Action::Copy, Target::Query));
                        }
                        if ui.add(Button::new("Definition merken")).clicked() {
                            request = Some((Action::Remember, Target::Main));
                        }
                    } else if let Some(def) = &definition {
                        let _ = def;
                        if ui
                            .add(Button::new("Merken").shortcut_text("Enter"))
                            .on_hover_text(
                                "Merkt die Definition für diese Sitzung und springt zur Frage.",
                            )
                            .clicked()
                        {
                            request = Some((Action::Remember, Target::Main));
                        }
                    } else if let Some(out) = &main_out {
                        if ui
                            .add_enabled(
                                out.primary.is_some(),
                                Button::new("Einfügen").shortcut_text("Enter"),
                            )
                            .clicked()
                        {
                            request = Some((Action::Primary, Target::Main));
                        }
                        if let Some((name, _)) = &out.alt {
                            if ui
                                .add(
                                    Button::new(format!("{name} einfügen"))
                                        .shortcut_text("Umschalt+Enter"),
                                )
                                .clicked()
                            {
                                request = Some((Action::Alt, Target::Main));
                            }
                        }
                        if ui
                            .add_enabled(out.primary.is_some(), Button::new("Kopieren"))
                            .clicked()
                        {
                            request = Some((Action::Copy, Target::Main));
                        }
                    }
                });
                if let Some(status) = &self.status {
                    ui.label(RichText::new(status).size(13.0).color(pal.accent));
                }

                let doc_defs = self.engine.doc.list();
                // Sitzungsdefinitionen nur zeigen, wenn sie nicht schon im Dokument stehen
                let session_defs: Vec<String> = self
                    .engine
                    .session
                    .list()
                    .into_iter()
                    .filter(|d| !doc_defs.contains(d))
                    .collect();
                if !doc_defs.is_empty() || !session_defs.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.label(RichText::new("Bekannte Definitionen").size(12.0).color(pal.muted));
                    let all: Vec<&String> = doc_defs.iter().chain(session_defs.iter()).collect();
                    let shown: Vec<&str> = all.iter().take(8).map(|s| s.as_str()).collect();
                    let mut line = shown.join("    ·    ");
                    if all.len() > shown.len() {
                        line.push_str(&format!("    · … +{}", all.len() - shown.len()));
                    }
                    ui.label(RichText::new(line).monospace().size(13.0).color(pal.text));
                }
                if !self.history.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.label(RichText::new("Zuletzt").size(12.0).color(pal.muted));
                    for (inp, res) in self.history.iter().rev().take(4) {
                        let r = ui
                            .add(
                                Label::new(
                                    RichText::new(format!("{inp}   →   {res}"))
                                        .size(13.0)
                                        .color(pal.muted),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if r.clicked() {
                            chosen_history = Some(inp.clone());
                        }
                    }
                }
                ui.add_space(4.0);
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(comma, "Dezimalkomma").changed() {
                        comma_changed = true;
                    }
                });
                ui.label(
                    RichText::new(format!("Esc oder {shortcut} schließt ebenfalls"))
                        .size(12.0)
                        .color(pal.muted),
                );
            });

        self.had_focus = Self::main_focused(ctx);
        self.had_query_focus = Self::query_focused(ctx);
        self.last_rect = window.as_ref().map(|w| w.response.rect);
        if comma_changed {
            self.last_input = None;
        }
        if let Some(inp) = chosen_history {
            self.input = inp;
            self.last_input = None;
            self.request_focus = true;
            self.select_all = false;
        }
        if !open {
            self.open = false;
            return CalcEvent::Close;
        }
        if let Some((action, target)) = request {
            let ev = self.act(action, target, ctx, latex_doc);
            if !self.open {
                return match ev {
                    CalcEvent::None => CalcEvent::Close,
                    other => other,
                };
            }
            return ev;
        }
        CalcEvent::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(text: &str, sel: Option<(usize, usize)>) -> CalcWindow {
        let mut w = CalcWindow::default();
        w.open(text, sel, false);
        w
    }

    #[test]
    fn opens_with_the_current_line() {
        let text = "erste Zeile\n2+2*2\nletzte";
        let caret = text.chars().position(|c| c == '+').unwrap();
        let w = opened(text, Some((caret, caret)));
        assert_eq!(w.input, "2+2*2");
        assert_eq!(w.out.as_ref().unwrap().main, "6");
        let line_end = "erste Zeile\n2+2*2".chars().count();
        assert_eq!(w.origin.line_end, line_end);
    }

    #[test]
    fn opens_with_the_selection() {
        let text = "Ergebnis: 3*4 und mehr";
        let a = text.chars().position(|c| c == '3').unwrap();
        let w = opened(text, Some((a, a + 3)));
        assert_eq!(w.input, "3*4");
        assert_eq!(w.out.as_ref().unwrap().main, "12");
        assert_eq!(w.origin.line_end, a + 3);
    }

    #[test]
    fn insertion_point_skips_latex_decoration() {
        let text = "$x^2 = 6$ % Kommentar";
        let w = opened(text, Some((0, 0)));
        assert_eq!(w.input, "$x^2 = 6$ % Kommentar");
        // vor dem schließenden `$` und dem Kommentar
        assert_eq!(w.origin.line_end, "$x^2 = 6".chars().count());
        assert!(w.origin.has_dollar);
        let aligned = opened("2+2 \\\\", Some((0, 0)));
        assert_eq!(aligned.origin.line_end, 3);
        let eq = opened("2+2 =", Some((0, 0)));
        assert!(eq.origin.ends_with_eq);
    }

    #[test]
    fn functions_in_the_document_answer_questions() {
        let mut w = opened("f(x) = x²\nf(x)", Some((0, 0)));
        assert_eq!(w.out.as_ref().unwrap().kind, Kind::Defined);
        w.input = "f(6)".into();
        let out = w.engine.evaluate(&w.input);
        assert_eq!(out.main, "36");
    }

    #[test]
    fn unchanged_line_gets_the_result_appended() {
        let ctx = Context::default();
        let mut w = opened("2+2*2", Some((0, 0)));
        match w.act(Action::Primary, Target::Main, &ctx, false) {
            CalcEvent::Insert { from, to, text } => {
                assert_eq!((from, to), (5, 5));
                assert_eq!(text, " = 6");
            }
            _ => panic!("Einfügen erwartet"),
        }
        assert!(!w.open);
    }

    #[test]
    fn solutions_go_to_a_new_line_and_edited_input_replaces_the_selection() {
        let ctx = Context::default();
        let mut w = opened("$x^2=6$", Some((0, 0)));
        match w.act(Action::Primary, Target::Main, &ctx, true) {
            CalcEvent::Insert { text, .. } => assert_eq!(text, "\n$x = \\pm\\sqrt{6}$"),
            _ => panic!("Einfügen erwartet"),
        }
        let mut w = opened("abc", Some((1, 2)));
        w.input = "7*6".into();
        w.out = Some(w.engine.evaluate(&w.input));
        match w.act(Action::Primary, Target::Main, &ctx, false) {
            CalcEvent::Insert { from, to, text } => {
                assert_eq!((from, to, text.as_str()), (1, 2, "42"));
            }
            _ => panic!("Einfügen erwartet"),
        }
    }

    #[test]
    fn definitions_are_remembered_for_the_session() {
        let ctx = Context::default();
        let mut w = opened("", Some((0, 0)));
        w.input = "g(x) := 2x+1".into();
        w.out = Some(w.engine.evaluate(&w.input));
        assert!(matches!(w.act(Action::Primary, Target::Main, &ctx, false), CalcEvent::None));
        // Die Definition bleibt im Feld stehen (kein Leeren mehr), wird aber gemerkt
        assert!(w.open);
        assert_eq!(w.input, "g(x) := 2x+1");
        assert_eq!(w.engine.evaluate("g(4)").main, "9");
    }

    fn frame(
        ctx: &Context,
        w: &mut CalcWindow,
        events: Vec<Event>,
        comma: &mut bool,
        text: &str,
    ) -> CalcEvent {
        frame_with(ctx, w, events, comma, text)
    }

    fn frame_with(
        ctx: &Context,
        w: &mut CalcWindow,
        events: Vec<Event>,
        comma: &mut bool,
        text: &str,
    ) -> CalcEvent {
        let pal = Palette::new(&crate::theme::Settings::default());
        let mut ev = CalcEvent::None;
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            ev = w.show(ctx, &pal, comma, "Strg+Leertaste", text, false);
        });
        ev
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn window_runs_and_enter_inserts_the_result() {
        let ctx = Context::default();
        let mut comma = false;
        let text = "2+2*2";
        let mut w = CalcWindow::default();
        w.open(text, Some((0, 0)), false);
        // Fokus wird im ersten Frame angefordert und gilt ab dem nächsten
        for _ in 0..3 {
            assert!(matches!(
                frame(&ctx, &mut w, vec![], &mut comma, text),
                CalcEvent::None
            ));
        }
        assert!(CalcWindow::main_focused(&ctx), "Eingabefeld hat keinen Fokus");
        match frame(&ctx, &mut w, vec![key(Key::Enter, Modifiers::NONE)], &mut comma, text) {
            CalcEvent::Insert { from, to, text } => {
                assert_eq!((from, to, text.as_str()), (5, 5, " = 6"));
            }
            _ => panic!("Enter sollte das Ergebnis einfügen"),
        }
        assert!(!w.open);
    }

    #[test]
    fn escape_closes_without_inserting() {
        let ctx = Context::default();
        let mut comma = false;
        let mut w = CalcWindow::default();
        w.open("1+1", Some((0, 0)), false);
        for _ in 0..3 {
            frame(&ctx, &mut w, vec![], &mut comma, "1+1");
        }
        let ev = frame(&ctx, &mut w, vec![key(Key::Escape, Modifiers::NONE)], &mut comma, "1+1");
        assert!(matches!(ev, CalcEvent::Close));
        assert!(!w.open);
    }

    #[test]
    fn enter_in_the_editor_is_not_swallowed_when_the_calculator_has_no_focus() {
        let ctx = Context::default();
        let mut comma = false;
        let mut w = CalcWindow::default();
        w.open("1+1", Some((0, 0)), false);
        // kein Frame vorher → Fokus noch nicht gesetzt: Enter darf nichts auslösen
        let ev = frame(&ctx, &mut w, vec![key(Key::Enter, Modifiers::NONE)], &mut comma, "1+1");
        assert!(matches!(ev, CalcEvent::None));
        assert!(w.open);
    }

    fn click(pos: Pos2) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    #[test]
    fn window_reports_its_rect_and_does_not_close_itself_on_outside_clicks() {
        // „Klick daneben schließt“ ist jetzt eine globale Einstellung (main.rs); der Rechner
        // meldet dafür nur seinen Bereich.
        let ctx = Context::default();
        let mut comma = false;
        let mut w = CalcWindow::default();
        assert!(w.last_rect().is_none());
        w.open("1+1", Some((0, 0)), false);
        for _ in 0..3 {
            frame_with(&ctx, &mut w, vec![], &mut comma, "1+1");
        }
        let rect = w.last_rect().expect("Rechner hat einen Bereich");
        // Fenster liegt oben mittig (Bildschirm 900×700, Breite ≈ 470)
        assert!(rect.contains(pos2(450.0, 110.0)));
        assert!(!rect.contains(pos2(60.0, 500.0)));
        let ev = frame_with(&ctx, &mut w, click(pos2(60.0, 500.0)), &mut comma, "1+1");
        assert!(matches!(ev, CalcEvent::None));
        assert!(w.open, "Der Rechner schließt sich nicht mehr selbst");
        w.close();
        assert!(w.last_rect().is_none());
    }

    #[test]
    fn enter_on_a_definition_remembers_it_and_jumps_to_the_question_field() {
        let ctx = Context::default();
        let mut w = opened("", Some((0, 0)));
        w.input = "f(x) := x^2".into();
        w.out = Some(w.engine.evaluate(&w.input));
        assert!(matches!(
            w.act(Action::Remember, Target::Main, &ctx, false),
            CalcEvent::None
        ));
        // Die Definition bleibt im Feld stehen, die Frage-Zeile bekommt den Fokus
        assert_eq!(w.input, "f(x) := x^2");
        assert!(w.request_query_focus);
        assert!(w.open);
        assert_eq!(w.engine.evaluate("f(2)").main, "4");
        assert_eq!(w.engine.evaluate("f'(x)").main, "f'(x) = 2x");
    }

    #[test]
    fn query_hints_match_the_definition() {
        let e = Engine::default();
        assert_eq!(
            query_hint(&e.evaluate("f(x)=x^2")),
            "z. B.  f(2)  ·  f(x)=9  ·  f'(x)"
        );
        assert_eq!(query_hint(&e.evaluate("g(x,y)=x*y")), "z. B.  g(2, 2)");
        assert_eq!(query_hint(&e.evaluate("a=5")), "z. B.  a*2  ·  2a=10");
        assert_eq!(query_hint(&e.evaluate("2+2")), "");
    }

    #[test]
    fn opening_on_a_definition_line_focuses_the_question_field() {
        let ctx = Context::default();
        let mut comma = false;
        let text = "Sei\nf(x) = x²\nfertig";
        let caret = text.chars().position(|c| c == '²').unwrap();
        let mut w = CalcWindow::default();
        w.open(text, Some((caret, caret)), false);
        assert_eq!(w.out.as_ref().unwrap().kind, Kind::Defined);
        assert!(w.query_engine.is_some());
        for _ in 0..3 {
            frame_with(&ctx, &mut w, vec![], &mut comma, text);
        }
        assert!(CalcWindow::query_focused(&ctx), "Frage-Feld hat keinen Fokus");
        assert!(!CalcWindow::main_focused(&ctx));
        // direkt lostippen
        frame_with(
            &ctx,
            &mut w,
            vec![Event::Text("f(3)".into())],
            &mut comma,
            text,
        );
        frame_with(&ctx, &mut w, vec![], &mut comma, text);
        assert_eq!(w.query, "f(3)");
        assert_eq!(w.query_out.as_ref().unwrap().main, "9");
        // Enter fügt die Antwort in einer neuen Zeile hinter der Definition ein
        let line_end = "Sei\nf(x) = x²".chars().count();
        match frame_with(
            &ctx,
            &mut w,
            vec![key(Key::Enter, Modifiers::NONE)],
            &mut comma,
            text,
        ) {
            CalcEvent::Insert { from, to, text } => {
                assert_eq!((from, to), (line_end, line_end));
                assert_eq!(text, "\nf(3) = 9");
            }
            _ => panic!("Enter im Frage-Feld sollte die Antwort einfügen"),
        }
    }

    #[test]
    fn questions_can_be_equations_derivatives_or_other_values() {
        // Definition nur im Rechner getippt (nicht im Dokument, nicht gemerkt)
        let mut w = opened("", Some((0, 0)));
        w.input = "f(x) = x^2".into();
        w.out = Some(w.engine.evaluate(&w.input));
        w.rebuild_query_engine();
        let ask = |w: &CalcWindow, q: &str| w.query_engine.as_ref().unwrap().evaluate(q);
        assert_eq!(ask(&w, "f(2)").main, "4");
        assert_eq!(ask(&w, "f(x)=9").main, "x₁ = -3     x₂ = 3");
        assert_eq!(ask(&w, "f'(x)").main, "f'(x) = 2x");
        assert_eq!(ask(&w, "f(f(2))").main, "16");
        assert_eq!(ask(&w, "lim(f(x), x, 3)").main, "9");
        // ohne „Merken“ kennt der Hauptrechner f noch nicht – die Frage hat es aber sofort
        assert_eq!(w.engine.evaluate("f(2)").kind, Kind::Error);
        // Variablen werden genauso befragt
        w.input = "a = 5".into();
        w.out = Some(w.engine.evaluate(&w.input));
        w.rebuild_query_engine();
        assert_eq!(ask(&w, "a^2").main, "25");
        assert_eq!(ask(&w, "2a=10").main, "wahr");
    }

    #[test]
    fn answers_become_solution_lines_in_latex_documents() {
        let ctx = Context::default();
        let mut w = opened("$f(x) = x^2$", Some((0, 0)));
        w.query = "f(x)=2".into();
        w.query_out = w.query_engine.as_ref().map(|e| e.evaluate(&w.query));
        match w.act(Action::Primary, Target::Query, &ctx, true) {
            CalcEvent::Insert { from, text, .. } => {
                assert_eq!(from, "$f(x) = x^2".chars().count());
                assert_eq!(text, "\n$x = \\pm\\sqrt{2}$");
            }
            _ => panic!("Einfügen erwartet"),
        }
        let mut w = opened("$f(x) = x^2$", Some((0, 0)));
        w.query = "f(5)".into();
        w.query_out = w.query_engine.as_ref().map(|e| e.evaluate(&w.query));
        match w.act(Action::Primary, Target::Query, &ctx, true) {
            CalcEvent::Insert { text, .. } => assert_eq!(text, "\n$f(5) = 25$"),
            _ => panic!("Einfügen erwartet"),
        }
    }

    #[test]
    fn definition_in_the_question_field_is_remembered_instead_of_inserted() {
        let ctx = Context::default();
        let mut w = opened("a = 5", Some((0, 0)));
        w.query = "g(x) := x+a".into();
        w.query_out = w.query_engine.as_ref().map(|e| e.evaluate(&w.query));
        assert!(matches!(
            w.act(Action::Primary, Target::Query, &ctx, false),
            CalcEvent::None
        ));
        assert!(w.open);
        assert_eq!(w.engine.evaluate("g(1)").main, "6");
    }

    #[test]
    fn question_field_is_hidden_for_plain_calculations() {
        let ctx = Context::default();
        let mut comma = false;
        let mut w = CalcWindow::default();
        w.open("2+2", Some((0, 0)), false);
        assert!(w.query_engine.is_none());
        for _ in 0..3 {
            frame_with(&ctx, &mut w, vec![], &mut comma, "2+2");
        }
        assert!(CalcWindow::main_focused(&ctx));
        assert!(!CalcWindow::query_focused(&ctx));
        assert!(w.query_out.is_none());
    }

}
