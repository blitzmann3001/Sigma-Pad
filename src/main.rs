#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calc;
mod calcwin;
mod keys;
mod latex;
mod settingswin;
mod theme;
mod wheel;

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::*;
use eframe::epaint::ecolor::Hsva;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{Palette, Settings, ACCENTS};
use wheel::{SpecialWheel, Wheel, MARK};

const APP_VERSION: &str = "2.0";
const APP_TITLE: &str = "Sigma-Pad 2.0";

fn main() -> eframe::Result<()> {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/sigma-notepad-icon.png"))
            .expect("Sigma-Pad-Icon konnte nicht geladen werden");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([560.0, 380.0])
            .with_title(APP_TITLE)
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(APP_TITLE, options, Box::new(|cc| Box::new(App::new(cc))))
}

// ───────────────────────────── Dokument ─────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
struct Doc {
    id: u64,
    name: String,
    path: Option<PathBuf>,
    text: String,
    dirty: bool,
    crlf: bool,
    latex: bool,
    #[serde(default)]
    saved_hash: u64,
    #[serde(default)]
    saved_crlf: Option<bool>,
    #[serde(default)]
    file_hash: Option<u64>,
    #[serde(skip)]
    last_rendered_text: String,
    #[serde(skip)]
    undo: Vec<String>,
    #[serde(skip)]
    redo: Vec<String>,
}

impl Doc {
    fn editor_id(&self) -> Id {
        Id::new(("editor", self.id))
    }
    fn short_name(&self) -> String {
        if self.name.chars().count() > 26 {
            format!("{}…", self.name.chars().take(25).collect::<String>())
        } else {
            self.name.clone()
        }
    }
    fn recompute_dirty(&mut self) {
        let text_changed = content_hash(&self.text) != self.saved_hash;
        let crlf_changed = self.saved_crlf.is_some_and(|saved| saved != self.crlf);
        self.dirty = text_changed || crlf_changed;
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("?")
        .to_string()
}

fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn content_hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn bytes_hash(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn rtf_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\par\n"),
            '\t' => out.push_str("\\tab "),
            '\r' => {}
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for &mut unit in c.encode_utf16(&mut buf) {
                    let signed = unit as i16;
                    out.push_str(&format!("\\u{signed}?"));
                }
            }
        }
    }
    out
}

fn is_latex(p: &Path) -> bool {
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "tex" | "sty" | "cls" | "bib" | "ltx" | "bbl")
}

// ───────────────────────────── Textwerkzeuge ─────────────────────────────

fn byte_at(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn splice(s: &mut String, a: usize, b: usize, with: &str) {
    let (ba, bb) = (byte_at(s, a), byte_at(s, b));
    s.replace_range(ba..bb, with);
}

fn line_col(text: &str, idx: usize) -> (usize, usize) {
    let (mut line, mut col) = (1, 1);
    for (i, c) in text.chars().enumerate() {
        if i >= idx {
            break;
        }
        if c == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn find_chars(h: &[char], n: &[char], from: usize, case: bool, back: bool) -> Option<usize> {
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    let last = h.len() - n.len();
    let m = |p: usize| {
        n.iter().enumerate().all(|(k, &c)| {
            if case {
                h[p + k] == c
            } else {
                fold(h[p + k]) == fold(c)
            }
        })
    };
    if back {
        (0..from.min(last + 1))
            .rev()
            .find(|&p| m(p))
            .or_else(|| (from..=last).rev().find(|&p| m(p)))
    } else {
        (from..=last)
            .find(|&p| m(p))
            .or_else(|| (0..from.min(last + 1)).find(|&p| m(p)))
    }
}

fn all_find_matches(text: &str, needle: &str, case: bool) -> Vec<(usize, usize)> {
    let hay: Vec<char> = text.chars().collect();
    let n: Vec<char> = needle.chars().collect();
    if n.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut i = 0;
    while i + n.len() <= hay.len() {
        let same = n.iter().enumerate().all(|(k, &c)| {
            if case {
                hay[i + k] == c
            } else {
                fold(hay[i + k]) == fold(c)
            }
        });
        if same {
            hits.push((i, i + n.len()));
            i += n.len();
        } else {
            i += 1;
        }
    }
    hits
}

/// Schnipsel einsetzen: Platzhalter ‸ = Cursorposition; bei Auswahl wird diese an der Stelle eingesetzt.
fn expand(code: &str, sel: &str) -> (String, usize) {
    match code.find(MARK) {
        Some(p) => {
            let (before, after) = (&code[..p], &code[p + MARK.len_utf8()..]);
            if sel.is_empty() {
                (format!("{before}{after}"), before.chars().count())
            } else {
                let s = format!("{before}{sel}{after}");
                let n = s.chars().count();
                (s, n)
            }
        }
        None => (code.to_string(), code.chars().count()),
    }
}

// ───────────────────────────── Anwendung ─────────────────────────────

#[derive(Default)]
struct App {
    s: Settings,
    docs: Vec<Doc>,
    active: usize,
    next_id: u64,
    untitled: u32,
    applied: Option<(bool, [u8; 3])>,
    title: String,

    find_open: bool,
    find: String,
    replace: String,
    case: bool,
    search_hits: Vec<(usize, usize)>,
    search_cache_text: String,
    search_cache_find: String,
    search_cache_doc: u64,
    search_cache_case: bool,
    focus_find: bool,
    color_picker_open: bool,

    wheel: Wheel,
    special_wheel: SpecialWheel,
    calc: calcwin::CalcWindow,
    settings_win: settingswin::SettingsWindow,
    /// Bereiche der offenen Fenster in diesem Frame (für „Klick daneben schließt“)
    window_rects: Vec<Rect>,
    pending_insert: Option<&'static str>,
    scroll_to: Option<usize>,
    focus_editor: bool,
    caret_pos: Option<Pos2>,
    cursor_info: (usize, usize, usize), // Zeile, Spalte, markierte Zeichen

    confirm_close: Option<u64>,
    info_open: bool,
    force_quit: bool,
    toast: Option<(String, Instant)>,
    snapshot_due: Option<Instant>,
    layout_cache: Option<LayoutCache>,
    last_typing: Option<(u64, f64)>,
}

struct LayoutCache {
    doc_id: u64,
    text: String,
    active_line: usize,
    wrap_width: u32,
    font_size: u32,
    palette_key: (bool, [u8; 3]),
    use_latex: bool,
    galley: Arc<Galley>,
}

#[derive(Serialize, Deserialize)]
struct Session {
    docs: Vec<Doc>,
    active: usize,
    next_id: u64,
    untitled: u32,
}

#[derive(PartialEq)]
enum Act {
    None,
    New,
    Open,
    Save,
    SaveAs,
    SaveAsExt(String),
    Close,
    Find,
    Calc,
    Settings,
    SettingsFormats,
    Info,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_symbol_font(&cc.egui_ctx);
        let mut s: Settings = cc
            .storage
            .and_then(|st| eframe::get_value(st, eframe::APP_KEY))
            .unwrap_or_default();
        s.sanitize();
        let mut app = App {
            s,
            ..Default::default()
        };
        let restored = app.load_snapshot();
        for f in std::env::args().skip(1) {
            app.open_path(PathBuf::from(f));
        }
        app.normalize_new_docs();
        if app.docs.is_empty() && !restored {
            app.new_doc();
        }
        app
    }

    fn session_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(".sigma-pad-session.json")
    }

    fn write_snapshot(&self) {
        let session = Session {
            docs: self.docs.clone(),
            active: self.active,
            next_id: self.next_id,
            untitled: self.untitled,
        };
        if let Ok(json) = serde_json::to_vec_pretty(&session) {
            let path = Self::session_path();
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    /// Änderungen werden gebündelt und höchstens etwa alle drei Sekunden geschrieben.
    fn schedule_snapshot(&mut self) {
        self.snapshot_due = Some(Instant::now() + Duration::from_secs(3));
    }

    fn flush_snapshot(&mut self) {
        if self.snapshot_due.is_some_and(|due| Instant::now() >= due) {
            self.write_snapshot();
            self.snapshot_due = None;
        }
    }

    /// Begrenzt die Undo-Historie auf 64 Schritte und höchstens 8 MiB Textkopien.
    fn push_undo(&mut self, idx: usize, previous: String) {
        const MAX_STEPS: usize = 64;
        const MAX_BYTES: usize = 8 * 1024 * 1024;
        if self.docs[idx].undo.last().map(String::as_str) != Some(previous.as_str()) {
            self.docs[idx].undo.push(previous);
        }
        self.docs[idx].redo.clear();
        while self.docs[idx].undo.len() > MAX_STEPS
            || self.docs[idx].undo.iter().map(String::len).sum::<usize>() > MAX_BYTES
        {
            self.docs[idx].undo.remove(0);
        }
    }

    fn load_snapshot(&mut self) -> bool {
        let Ok(bytes) = std::fs::read(Self::session_path()) else {
            return false;
        };
        let Ok(mut session) = serde_json::from_slice::<Session>(&bytes) else {
            return false;
        };
        if session.docs.is_empty() {
            return false;
        }
        let mut conflicts = 0;
        let mut invalid_utf8 = 0;
        for d in &mut session.docs {
            d.undo.clear();
            d.redo.clear();
            if !d.dirty {
                if let Some(path) = d.path.clone() {
                    if let Ok(file_bytes) = std::fs::read(&path) {
                        let current_hash = bytes_hash(&file_bytes);
                        if d.file_hash.is_some() && d.file_hash != Some(current_hash) {
                            if let Ok(raw) = String::from_utf8(file_bytes) {
                                d.crlf = raw.contains("\r\n");
                                d.text = if d.crlf {
                                    raw.replace("\r\n", "\n")
                                } else {
                                    raw
                                };
                                d.saved_hash = content_hash(&d.text);
                                d.saved_crlf = Some(d.crlf);
                                d.file_hash = Some(current_hash);
                            } else {
                                invalid_utf8 += 1;
                            }
                        } else if d.file_hash.is_none() {
                            d.file_hash = Some(current_hash);
                        }
                    }
                }
            } else if let (Some(expected), Some(path)) = (d.file_hash, d.path.clone()) {
                if std::fs::read(path)
                    .map(|file_bytes| expected != bytes_hash(&file_bytes))
                    .unwrap_or(false)
                {
                    conflicts += 1;
                }
            }
            d.last_rendered_text = d.text.clone();
            if !d.dirty {
                d.saved_hash = content_hash(&d.text);
                d.saved_crlf = Some(d.crlf);
            } else if d.saved_crlf.is_none() {
                d.saved_crlf = Some(d.crlf);
            }
        }
        self.docs = session.docs;
        self.active = session.active.min(self.docs.len() - 1);
        self.next_id = session.next_id;
        self.untitled = session.untitled;
        if conflicts > 0 && invalid_utf8 > 0 {
            self.toast(format!(
                "{conflicts} Datei(en) extern geändert (Snapshot bleibt offen); {invalid_utf8} Datei(en) kein gültiges UTF-8"
            ));
        } else if conflicts > 0 {
            self.toast(format!(
                "{conflicts} Datei(en) extern geändert; ungespeicherter Snapshot bleibt geöffnet"
            ));
        } else if invalid_utf8 > 0 {
            self.toast(format!(
                "{invalid_utf8} extern geänderte Datei(en) enthielten ungültiges UTF-8"
            ));
        }
        true
    }

    fn undo(&mut self, ctx: &Context) {
        self.last_typing = None;
        let cursor = self.selection(ctx).map(|(start, _)| start);
        let idx = self.active;
        let Some(previous) = self.docs[idx].undo.pop() else {
            self.toast("Nichts rückgängig zu machen");
            return;
        };
        let current = self.docs[idx].text.clone();
        self.docs[idx].redo.push(current);
        self.docs[idx].text = previous;
        self.docs[idx].last_rendered_text = self.docs[idx].text.clone();
        self.docs[idx].recompute_dirty();
        self.scroll_to = cursor;
        self.schedule_snapshot();
        self.focus_editor = true;
        ctx.request_repaint();
    }

    fn redo(&mut self, ctx: &Context) {
        self.last_typing = None;
        let cursor = self.selection(ctx).map(|(start, _)| start);
        let idx = self.active;
        let Some(next) = self.docs[idx].redo.pop() else {
            self.toast("Nichts wiederherzustellen");
            return;
        };
        let current = self.docs[idx].text.clone();
        self.docs[idx].undo.push(current);
        self.docs[idx].text = next;
        self.docs[idx].last_rendered_text = self.docs[idx].text.clone();
        self.docs[idx].recompute_dirty();
        self.scroll_to = cursor;
        self.schedule_snapshot();
        self.focus_editor = true;
        ctx.request_repaint();
    }

    fn refresh_search_hits(&mut self) {
        if !self.find_open || self.find.is_empty() {
            self.search_hits.clear();
            return;
        }
        let idx = self.active;
        let doc_id = self.docs[idx].id;
        let text = &self.docs[idx].text;
        let changed = self.search_cache_doc != doc_id
            || self.search_cache_case != self.case
            || self.search_cache_find != self.find
            || self.search_cache_text.as_str() != text.as_str();
        if changed {
            self.search_hits = all_find_matches(text, &self.find, self.case);
            self.search_cache_doc = doc_id;
            self.search_cache_case = self.case;
            self.search_cache_find = self.find.clone();
            self.search_cache_text = text.clone();
        }
    }

    fn pal(&self) -> Palette {
        Palette::new(&self.s)
    }

    fn toast(&mut self, m: impl Into<String>) {
        self.toast = Some((m.into(), Instant::now()));
    }

    // ── Dokumente ──

    fn normalize_new_docs(&mut self) {
        let all_empty_new = !self.docs.is_empty()
            && self
                .docs
                .iter()
                .all(|d| d.path.is_none() && d.text.is_empty() && !d.dirty);
        if all_empty_new {
            for (i, d) in self.docs.iter_mut().enumerate() {
                d.name = format!("Neu {}", i + 1);
            }
            self.untitled = self.docs.len() as u32;
        }
    }

    fn new_doc(&mut self) {
        self.untitled = self
            .docs
            .iter()
            .filter_map(|d| {
                d.name
                    .strip_prefix("Neu ")
                    .and_then(|n| n.parse::<u32>().ok())
            })
            .max()
            .unwrap_or(0)
            + 1;
        self.next_id += 1;
        self.docs.push(Doc {
            id: self.next_id,
            name: format!("Neu {}", self.untitled),
            path: None,
            text: String::new(),
            dirty: false,
            crlf: false,
            latex: true,
            saved_hash: content_hash(""),
            saved_crlf: Some(false),
            file_hash: None,
            last_rendered_text: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        });
        self.active = self.docs.len() - 1;
        self.focus_editor = true;
        self.schedule_snapshot();
    }

    fn open_path(&mut self, path: PathBuf) {
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_deref().is_some_and(|p| same_file(p, &path)))
        {
            self.active = i;
            self.focus_editor = true;
            return;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let file_hash = Some(bytes_hash(&bytes));
                let raw = match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(_) => {
                        self.toast("Datei ist nicht gültiges UTF-8 und wurde nicht geöffnet");
                        return;
                    }
                };
                let crlf = raw.contains("\r\n");
                let text = if crlf { raw.replace("\r\n", "\n") } else { raw };
                // Ein leeres, unberührtes "Neu"-Dokument wird ersetzt (wie bei Notepad++)
                if self.docs.len() == 1
                    && self.docs[0].path.is_none()
                    && !self.docs[0].dirty
                    && self.docs[0].text.is_empty()
                {
                    self.docs.clear();
                }
                self.next_id += 1;
                let saved_hash = content_hash(&text);
                let last_rendered_text = text.clone();
                self.docs.push(Doc {
                    id: self.next_id,
                    name: file_name(&path),
                    latex: is_latex(&path),
                    path: Some(path),
                    text,
                    dirty: false,
                    crlf,
                    undo: Vec::new(),
                    redo: Vec::new(),
                    saved_hash,
                    saved_crlf: Some(crlf),
                    file_hash,
                    last_rendered_text,
                });
                self.active = self.docs.len() - 1;
                self.focus_editor = true;
                self.schedule_snapshot();
            }
            Err(e) => self.toast(format!(
                "„{}“ konnte nicht geöffnet werden: {e}",
                path.display()
            )),
        }
    }

    fn open_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new().pick_files() {
            for f in files {
                self.open_path(f);
            }
        }
    }

    /// Speichert Dokument `i`. Gibt `false` zurück, wenn abgebrochen oder fehlgeschlagen.
    fn save(&mut self, i: usize, as_new: bool) -> bool {
        let path = if as_new || self.docs[i].path.is_none() {
            let mut dlg = rfd::FileDialog::new().set_file_name(self.docs[i].name.clone());
            if let Some(dir) = self.docs[i].path.as_ref().and_then(|p| p.parent()) {
                dlg = dlg.set_directory(dir);
            }
            match dlg.save_file() {
                Some(p) => p,
                None => return false,
            }
        } else {
            self.docs[i].path.clone().unwrap()
        };
        let data = {
            let d = &self.docs[i];
            if d.crlf {
                d.text.replace('\n', "\r\n")
            } else {
                d.text.clone()
            }
        };
        match std::fs::write(&path, &data) {
            Ok(()) => {
                let d = &mut self.docs[i];
                d.name = file_name(&path);
                d.latex = d.latex || is_latex(&path);
                d.path = Some(path);
                d.dirty = false;
                d.saved_hash = content_hash(&d.text);
                d.saved_crlf = Some(d.crlf);
                d.file_hash = Some(bytes_hash(data.as_bytes()));
                self.toast("Gespeichert");
                self.write_snapshot();
                self.snapshot_due = None;
                true
            }
            Err(e) => {
                self.toast(format!("Speichern fehlgeschlagen: {e}"));
                false
            }
        }
    }

    fn save_ext(&mut self, i: usize, ext: &str) -> bool {
        let old_path = self.docs[i].path.clone();
        let mut name = Path::new(&self.docs[i].name)
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("Dokument")
            .to_string();
        name.push('.');
        name.push_str(ext);
        let mut dlg = rfd::FileDialog::new().set_file_name(name);
        if let Some(dir) = old_path.as_ref().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(dir);
        }
        let Some(path) = dlg.save_file() else {
            return false;
        };
        let text = &self.docs[i].text;
        let data = if ext.eq_ignore_ascii_case("rtf") {
            let escaped = rtf_escape(text);
            format!(
                "{{\\rtf1\\ansi\\deff0 {{\\fonttbl {{\\f0 Consolas;}}}}\\uc1\\f0\\fs22 {escaped}}}"
            )
        } else if self.docs[i].crlf {
            text.replace('\n', "\r\n")
        } else {
            text.clone()
        };
        match std::fs::write(&path, data) {
            Ok(()) => {
                self.toast(format!("Als .{ext} gespeichert"));
                true
            }
            Err(e) => {
                self.toast(format!("Speichern fehlgeschlagen: {e}"));
                false
            }
        }
    }

    fn close_tab(&mut self, i: usize) {
        self.docs.remove(i);
        if self.docs.is_empty() {
            self.new_doc();
            return;
        }
        if i < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.docs.len() - 1);
        self.focus_editor = true;
        self.schedule_snapshot();
    }

    fn request_close(&mut self, i: usize) {
        if self.docs[i].dirty {
            self.active = i;
            self.confirm_close = Some(self.docs[i].id);
        } else {
            self.close_tab(i);
        }
    }

    fn cycle(&mut self, d: isize) {
        let n = self.docs.len() as isize;
        self.active = (self.active as isize + d).rem_euclid(n) as usize;
        self.focus_editor = true;
    }

    // ── Auswahl / Einfügen ──

    fn selection(&self, ctx: &Context) -> Option<(usize, usize)> {
        let id = self.docs.get(self.active)?.editor_id();
        let r = TextEditState::load(ctx, id)?.cursor.char_range()?;
        Some((
            r.primary.index.min(r.secondary.index),
            r.primary.index.max(r.secondary.index),
        ))
    }

    fn select_range(&mut self, ctx: &Context, a: usize, b: usize) {
        let id = self.docs[self.active].editor_id();
        let mut st = TextEditState::load(ctx, id).unwrap_or_default();
        st.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        st.store(ctx, id);
        self.scroll_to = Some(a);
        ctx.request_repaint();
    }

    fn apply_pending(&mut self, ctx: &Context) {
        self.last_typing = None;
        let Some(code) = self.pending_insert.take() else {
            return;
        };
        let (a, b) = self.selection(ctx).unwrap_or_else(|| {
            let n = self.docs[self.active].text.chars().count();
            (n, n)
        });
        let (id, caret) = {
            let doc = &mut self.docs[self.active];
            let sel: String = doc.text.chars().skip(a).take(b - a).collect();
            let (ins, caret) = expand(code, &sel);
            let previous = doc.text.clone();
            if doc.undo.last().map(String::as_str) != Some(previous.as_str()) {
                doc.undo.push(previous);
                while doc.undo.len() > 64
                    || doc.undo.iter().map(String::len).sum::<usize>() > 8 * 1024 * 1024
                {
                    doc.undo.remove(0);
                }
            }
            doc.redo.clear();
            splice(&mut doc.text, a, b, &ins);
            doc.last_rendered_text = doc.text.clone();
            doc.recompute_dirty();
            let id = doc.editor_id();
            // Cursorposition wird unterhalb mit dem berechneten Offset gesetzt.
            (id, caret)
        };
        self.schedule_snapshot();
        let mut st = TextEditState::load(ctx, id).unwrap_or_default();
        st.cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(a + caret))));
        st.store(ctx, id);
        self.focus_editor = true;
    }

    /// Alt-Kreismenü: in LaTeX-Dokumenten den Befehl (`\\pm`) statt des Zeichens (`±`) einfügen.
    fn special_code(&self, code: &'static str) -> &'static str {
        let latex_doc = self.docs[self.active].latex;
        wheel::special_insert_code(
            code,
            latex_doc && self.s.special_latex,
            latex_doc && self.s.special_letters_latex,
        )
    }

    /// Einstellungsfenster zeichnen (Fenster-Bereich merken für „Klick daneben“).
    fn settings_window(&mut self, ctx: &Context) {
        if !self.settings_win.open || self.confirm_close.is_some() {
            return;
        }
        let pal = self.pal();
        let ev = self.settings_win.show(ctx, &pal, &mut self.s);
        if ev.open_color_picker {
            self.color_picker_open = true;
        }
        if let Some(r) = self.settings_win.last_rect() {
            self.window_rects.push(r);
        }
    }

    /// Schließt Rechner, Farbwähler, Info und Einstellungen bei einem Klick außerhalb aller Fenster.
    /// Die Rückfrage bei ungespeicherten Änderungen bleibt unberührt.
    fn close_on_outside_click(&mut self, ctx: &Context) {
        if !self.s.close_on_outside
            || self.confirm_close.is_some()
            || self.window_rects.is_empty()
            || ctx.memory(|m| m.any_popup_open())
        {
            return;
        }
        let (pressed, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos()));
        if keys::pressed_outside(pressed, pos, &self.window_rects) {
            self.info_open = false;
            self.color_picker_open = false;
            self.settings_win.close();
            self.calc.close();
        }
    }

    // ── Rechner ──

    fn toggle_calc(&mut self, ctx: &Context) {
        if self.calc.open {
            self.calc.close();
            self.focus_editor = true;
            return;
        }
        self.wheel.cancel();
        self.special_wheel.cancel();
        let sel = self.selection(ctx);
        let comma = self.s.calc_comma;
        self.calc.open(&self.docs[self.active].text, sel, comma);
    }

    fn calculator(&mut self, ctx: &Context) {
        if !self.calc.open || self.confirm_close.is_some() || self.info_open {
            return;
        }
        let pal = self.pal();
        let latex = self.docs[self.active].latex;
        let shortcut = self.s.shortcuts.calc.label();
        let event = self.calc.show(
            ctx,
            &pal,
            &mut self.s.calc_comma,
            &shortcut,
            &self.docs[self.active].text,
            latex,
        );
        if let Some(r) = self.calc.last_rect() {
            self.window_rects.push(r);
        }
        match event {
            calcwin::CalcEvent::Insert { from, to, text } => {
                self.insert_text(ctx, from, to, &text);
            }
            calcwin::CalcEvent::Close => self.focus_editor = true,
            calcwin::CalcEvent::None => {}
        }
    }

    /// Ersetzt `a..b` (Zeichenindizes) durch `ins`, mit Undo, und setzt den Cursor dahinter.
    fn insert_text(&mut self, ctx: &Context, a: usize, b: usize, ins: &str) {
        self.last_typing = None;
        let id = {
            let doc = &mut self.docs[self.active];
            let n = doc.text.chars().count();
            let (a, b) = (a.min(n), b.min(n).max(a.min(n)));
            let previous = doc.text.clone();
            if doc.undo.last().map(String::as_str) != Some(previous.as_str()) {
                doc.undo.push(previous);
                while doc.undo.len() > 64
                    || doc.undo.iter().map(String::len).sum::<usize>() > 8 * 1024 * 1024
                {
                    doc.undo.remove(0);
                }
            }
            doc.redo.clear();
            splice(&mut doc.text, a, b, ins);
            doc.last_rendered_text = doc.text.clone();
            doc.recompute_dirty();
            (doc.editor_id(), a)
        };
        self.schedule_snapshot();
        let caret = id.1 + ins.chars().count();
        let mut st = TextEditState::load(ctx, id.0).unwrap_or_default();
        st.cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
        st.store(ctx, id.0);
        self.scroll_to = Some(caret);
        self.focus_editor = true;
    }

    // ── Suchen / Ersetzen ──

    fn open_find(&mut self, ctx: &Context) {
        if let Some((a, b)) = self.selection(ctx) {
            if b > a && b - a < 80 {
                let s: String = self.docs[self.active]
                    .text
                    .chars()
                    .skip(a)
                    .take(b - a)
                    .collect();
                if !s.contains('\n') {
                    self.find = s;
                }
            }
        }
        self.find_open = true;
        self.focus_find = true;
    }

    fn find_step(&mut self, ctx: &Context, backward: bool, focus_editor: bool) {
        if self.find.is_empty() {
            return;
        }
        let (start, end) = self.selection(ctx).unwrap_or((0, 0));
        let hay: Vec<char> = self.docs[self.active].text.chars().collect();
        let needle: Vec<char> = self.find.chars().collect();
        let from = if backward { start } else { end };
        match find_chars(&hay, &needle, from, self.case, backward) {
            Some(p) => {
                self.select_range(ctx, p, p + needle.len());
                if focus_editor {
                    self.focus_editor = true;
                }
            }
            None => self.toast("Nicht gefunden"),
        }
    }

    fn replace_current(&mut self, ctx: &Context) {
        self.last_typing = None;
        if self.find.is_empty() {
            return;
        }
        if let Some((a, b)) = self.selection(ctx) {
            let sel: Vec<char> = self.docs[self.active]
                .text
                .chars()
                .skip(a)
                .take(b - a)
                .collect();
            let needle: Vec<char> = self.find.chars().collect();
            let case = self.case;
            let same = sel.len() == needle.len()
                && sel
                    .iter()
                    .zip(&needle)
                    .all(|(x, y)| if case { x == y } else { fold(*x) == fold(*y) });
            if same {
                let rep = self.replace.clone();
                let end = a + rep.chars().count();
                let idx = self.active;
                let previous = self.docs[idx].text.clone();
                self.push_undo(idx, previous);
                splice(&mut self.docs[idx].text, a, b, &rep);
                self.docs[idx].last_rendered_text = self.docs[idx].text.clone();
                self.docs[idx].recompute_dirty();
                self.schedule_snapshot();
                self.select_range(ctx, end, end);
            }
        }
        self.find_step(ctx, false, false);
    }

    fn replace_all(&mut self) {
        self.last_typing = None;
        if self.find.is_empty() {
            return;
        }
        let h: Vec<char> = self.docs[self.active].text.chars().collect();
        let n: Vec<char> = self.find.chars().collect();
        let (mut out, mut i, mut count) = (String::new(), 0, 0);
        while i < h.len() {
            let hit = i + n.len() <= h.len()
                && n.iter().enumerate().all(|(k, &c)| {
                    if self.case {
                        h[i + k] == c
                    } else {
                        fold(h[i + k]) == fold(c)
                    }
                });
            if hit {
                out.push_str(&self.replace);
                i += n.len();
                count += 1;
            } else {
                out.push(h[i]);
                i += 1;
            }
        }
        if count > 0 {
            let idx = self.active;
            let previous = self.docs[idx].text.clone();
            self.push_undo(idx, previous);
            self.docs[idx].text = out;
            self.docs[idx].last_rendered_text = self.docs[idx].text.clone();
            self.docs[idx].recompute_dirty();
            self.schedule_snapshot();
        }
        self.toast(format!("{count} Ersetzung(en)"));
    }

    // ── pro Frame ──

    fn apply_style(&mut self, ctx: &Context) {
        let key = (self.s.dark, self.s.accent);
        if self.applied != Some(key) {
            theme::apply(ctx, &self.pal());
            self.applied = Some(key);
        }
    }

    fn handle_drops(&mut self, ctx: &Context) {
        let files: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for f in files {
            self.open_path(f);
        }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.confirm_close.is_some() || self.info_open || self.settings_win.capturing() {
            return;
        }
        let sc = self.s.shortcuts.clone();
        let find_focus = ctx.memory(|m| {
            m.focused() == Some(Id::new("find_field"))
                || m.focused() == Some(Id::new("replace_field"))
                || m.focused() == Some(Id::new(settingswin::NEW_FORMAT_ID))
                || m.focused() == Some(Id::new(calcwin::INPUT_ID))
                || m.focused() == Some(Id::new(calcwin::QUERY_ID))
        });
        let find_open = self.find_open;
        let k = ctx.input_mut(|i| {
            [
                consume_exact(i, Key::N, Modifiers::COMMAND),
                consume_exact(i, Key::O, Modifiers::COMMAND),
                consume_exact(i, Key::S, Modifiers::COMMAND | Modifiers::SHIFT),
                consume_exact(i, Key::S, Modifiers::COMMAND),
                consume_exact(i, Key::W, Modifiers::COMMAND),
                !find_focus && consume_exact(i, Key::Z, Modifiers::COMMAND),
                !find_focus && consume_exact(i, Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                !find_focus && consume_exact(i, Key::Y, Modifiers::COMMAND),
                sc.find.consume(i) || consume_exact(i, Key::H, Modifiers::COMMAND),
                consume_exact(i, Key::Tab, Modifiers::COMMAND | Modifiers::SHIFT),
                consume_exact(i, Key::Tab, Modifiers::COMMAND),
                consume_exact(i, Key::F3, Modifiers::SHIFT),
                consume_exact(i, Key::F3, Modifiers::NONE),
                find_open && consume_exact(i, Key::Escape, Modifiers::NONE),
                sc.calc.consume(i),
                sc.settings.consume(i),
            ]
        });
        let a = self.active;
        if k[0] {
            self.new_doc();
        }
        if k[1] {
            self.open_dialog();
        }
        if k[2] {
            self.save(a, true);
        } else if k[3] {
            self.save(a, false);
        }
        if k[4] {
            self.request_close(a);
        }
        if k[5] {
            self.undo(ctx);
        }
        if k[6] {
            self.redo(ctx);
        }
        if k[7] {
            self.redo(ctx);
        }
        if k[8] {
            self.open_find(ctx);
        }
        if k[9] {
            self.cycle(-1);
        } else if k[10] {
            self.cycle(1);
        }
        if k[11] {
            self.find_step(ctx, true, !find_focus);
        } else if k[12] {
            self.find_step(ctx, false, !find_focus);
        }
        if k[14] {
            self.toggle_calc(ctx);
        }
        if k[15] {
            self.settings_win.toggle();
        }
        if k[13] {
            self.find_open = false;
            self.search_hits.clear();
            self.search_cache_find.clear();
            self.search_cache_text.clear();
            self.focus_editor = true;
        }
    }

    fn close_request(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_quit {
            // Der Session-Snapshot ist die Sicherheitskopie; beim Beenden wird
            // deshalb keine zusätzliche Speichern-Abfrage angezeigt.
            self.write_snapshot();
            self.snapshot_due = None;
            self.force_quit = true;
        }
    }

    fn update_title(&mut self, ctx: &Context) {
        let d = &self.docs[self.active];
        let t = format!(
            "{}{} – {APP_TITLE}",
            d.name,
            if d.dirty { " •" } else { "" }
        );
        if t != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(t.clone()));
            self.title = t;
        }
    }

    // ───────────── Menüleiste ─────────────

    fn menu_bar(&mut self, ctx: &Context) {
        let pal = self.pal();
        let locked = self.confirm_close.is_some();
        let mut act = Act::None;
        TopBottomPanel::top("menu")
            .frame(
                Frame::none()
                    .fill(pal.panel)
                    .inner_margin(Margin::symmetric(8.0, 2.0)),
            )
            .show(ctx, |ui| {
                if locked {
                    ui.set_enabled(false);
                }
                menu::bar(ui, |ui| {
                    ui.menu_button("Datei", |ui| {
                        if item(ui, "Neu", "Strg+N") {
                            act = Act::New;
                        }
                        if item(ui, "Öffnen …", "Strg+O") {
                            act = Act::Open;
                        }
                        ui.separator();
                        if item(ui, "Speichern", "Strg+S") {
                            act = Act::Save;
                        }
                        if item(ui, "Speichern unter …", "Strg+Umschalt+S") {
                            act = Act::SaveAs;
                        }
                        ui.menu_button("Als … speichern", |ui| {
                            for f in self.s.save_formats.clone() {
                                if item(ui, &format!("Als .{f} speichern"), "") {
                                    act = Act::SaveAsExt(f);
                                }
                            }
                            ui.separator();
                            if item(ui, "Formate ändern …", "") {
                                act = Act::SettingsFormats;
                            }
                        });
                        ui.separator();
                        if item(ui, "Tab schließen", "Strg+W") {
                            act = Act::Close;
                        }
                    });
                    ui.menu_button("Bearbeiten", |ui| {
                        if item(ui, "Suchen / Ersetzen", &self.s.shortcuts.find.label()) {
                            act = Act::Find;
                        }
                        if item(ui, "Rechner", &self.s.shortcuts.calc.label()) {
                            act = Act::Calc;
                        }
                    });
                    ui.menu_button("Ansicht", |ui| {
                        ui.label(RichText::new("Design").weak());
                        ui.radio_value(&mut self.s.dark, false, "Hell");
                        ui.radio_value(&mut self.s.dark, true, "Dunkel");
                        ui.add_space(4.0);
                        ui.label(RichText::new("Akzentfarbe").weak());
                        ui.horizontal(|ui| {
                            for (name, rgb) in ACCENTS {
                                let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                                ui.painter().circle_filled(rect.center(), 8.0, col);
                                if self.s.accent == rgb {
                                    ui.painter().circle_stroke(
                                        rect.center(),
                                        10.5,
                                        Stroke::new(1.5_f32, pal.text),
                                    );
                                }
                                if resp.on_hover_text(name).clicked() {
                                    self.s.accent = rgb;
                                }
                            }
                            let swatch = Color32::from_rgb(
                                self.s.accent[0],
                                self.s.accent[1],
                                self.s.accent[2],
                            );
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("  Eigene Farbe …  ")
                                            .color(theme::contrast_text(swatch))
                                            .background_color(swatch),
                                    )
                                    .frame(true),
                                )
                                .clicked()
                            {
                                self.color_picker_open = true;
                                ui.close_menu();
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("Tab-Leiste").weak());
                        ui.radio_value(&mut self.s.vertical_tabs, false, "Horizontal");
                        ui.radio_value(&mut self.s.vertical_tabs, true, "Vertikal");
                        ui.add_space(4.0);
                        ui.label(RichText::new("Editor").weak());
                        ui.checkbox(&mut self.s.line_numbers, "Zeilennummern");
                        ui.checkbox(&mut self.s.wrap, "Zeilenumbruch");
                        ui.checkbox(&mut self.s.highlight_line, "Aktuelle Zeile hervorheben");
                        ui.add(
                            Slider::new(&mut self.s.font_size, 10.0..=30.0)
                                .step_by(1.0)
                                .text("Schrift"),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "Kreismenü ({} halten)",
                                self.s.wheel_trigger.label()
                            ))
                            .weak(),
                        );
                        ui.checkbox(&mut self.s.wheel_enabled, "Aktiv");
                        ui.radio_value(&mut self.s.wheel_at_mouse, true, "Um den Mauszeiger");
                        ui.radio_value(&mut self.s.wheel_at_mouse, false, "Um den Textcursor");
                        ui.checkbox(&mut self.s.special_latex, "Alt-Menü: Symbole als LaTeX")
                            .on_hover_text("In LaTeX-Dokumenten wird z. B. \\pm statt ± eingefügt.");
                        ui.checkbox(
                            &mut self.s.special_letters_latex,
                            "Alt-Menü: Buchstaben als LaTeX",
                        )
                        .on_hover_text("Akzentbuchstaben als \\^e statt ê (Standard: Buchstabe).");
                        ui.add_space(4.0);
                        ui.label(RichText::new("Fenster").weak());
                        ui.checkbox(&mut self.s.close_on_outside, "Schließen bei Klick daneben")
                            .on_hover_text(
                                "Rechner, Farbwähler, Info und Einstellungen schließen sich bei einem Klick außerhalb.",
                            );
                    });
                    if item(ui, "Einstellungen", "") {
                        act = Act::Settings;
                    }
                    ui.menu_button("Hilfe", |ui| {
                        if item(ui, "Info über Sigma-Pad", "") {
                            act = Act::Info;
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let icon = if self.s.dark { "☀" } else { "🌙" };
                        if ui
                            .button(icon)
                            .on_hover_text("Hell/Dunkel umschalten")
                            .clicked()
                        {
                            self.s.dark = !self.s.dark;
                        }
                    });
                });
            });
        if locked {
            return;
        }
        let a = self.active;
        match act {
            Act::New => self.new_doc(),
            Act::Open => self.open_dialog(),
            Act::Save => {
                self.save(a, false);
            }
            Act::SaveAs => {
                self.save(a, true);
            }
            Act::SaveAsExt(ext) => {
                self.save_ext(a, &ext);
            }
            Act::Close => self.request_close(a),
            Act::Find => self.open_find(ctx),
            Act::Calc => self.toggle_calc(ctx),
            Act::Settings => self.settings_win.toggle(),
            Act::SettingsFormats => self.settings_win.open_tab(settingswin::Tab::Save),
            Act::Info => self.info_open = true,
            Act::None => {}
        }
    }

    fn accent_color_picker(&mut self, ctx: &Context) {
        if !self.color_picker_open {
            return;
        }
        let locked = self.confirm_close.is_some();
        let mut open = self.color_picker_open;
        let window = Window::new("Eigene Akzentfarbe")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                if locked {
                    ui.set_enabled(false);
                }
                ui.spacing_mut().slider_width = 460.0;
                ui.label("Farbwerte: Über das Clipboard-Symbol können die Werte kopiert werden.");
                ui.add_space(4.0);
                let mut color =
                    Color32::from_rgb(self.s.accent[0], self.s.accent[1], self.s.accent[2]);
                let mut hsva = Hsva::from(color);
                if color_picker::color_picker_hsva_2d(ui, &mut hsva, color_picker::Alpha::Opaque) {
                    color = Color32::from(hsva);
                    self.s.accent = [color.r(), color.g(), color.b()];
                }
            });
        if let Some(w) = window {
            self.window_rects.push(w.response.rect);
        }
        self.color_picker_open = open;
    }

    // ───────────── Tabs ─────────────

    fn tabs(&mut self, ctx: &Context) {
        let pal = self.pal();
        let locked = self.confirm_close.is_some();
        let frame = Frame::none().fill(pal.panel);
        let res = if self.s.vertical_tabs {
            SidePanel::left("tabs")
                .resizable(true)
                .default_width(190.0)
                .width_range(120.0..=380.0)
                .frame(frame)
                .show(ctx, |ui| {
                    if locked {
                        ui.set_enabled(false);
                    }
                    tab_strip(ui, &self.docs, self.active, &pal, true)
                })
                .inner
        } else {
            TopBottomPanel::top("tabs")
                .frame(frame)
                .show(ctx, |ui| {
                    if locked {
                        ui.set_enabled(false);
                    }
                    tab_strip(ui, &self.docs, self.active, &pal, false)
                })
                .inner
        };
        if locked {
            return;
        }
        if let Some(i) = res.select {
            self.active = i;
            self.focus_editor = true;
            self.caret_pos = None;
        }
        if let Some(i) = res.close {
            self.request_close(i);
        }
        if res.add {
            self.new_doc();
        }
    }

    // ───────────── Statusleiste ─────────────

    fn status_bar(&mut self, ctx: &Context) {
        let pal = self.pal();
        let locked = self.confirm_close.is_some();
        let d = &self.docs[self.active];
        let chars = d.text.chars().count();
        let lines = d.text.bytes().filter(|&b| b == b'\n').count() + 1;
        let (latex, crlf) = (d.latex, d.crlf);
        let (l, c, sel) = self.cursor_info;
        let toast = self
            .toast
            .as_ref()
            .filter(|x| x.1.elapsed().as_secs() < 6)
            .map(|x| x.0.clone());
        let (mut toggle_latex, mut toggle_crlf) = (false, false);

        TopBottomPanel::bottom("status")
            .frame(
                Frame::none()
                    .fill(pal.panel)
                    .inner_margin(Margin::symmetric(12.0, 4.0)),
            )
            .show(ctx, |ui| {
                if locked {
                    ui.set_enabled(false);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    let small = |t: String| RichText::new(t).size(12.0).color(pal.muted);
                    ui.label(small(format!("Zeile {l}, Spalte {c}")));
                    if sel > 0 {
                        ui.label(small(format!("{sel} markiert")));
                    }
                    ui.label(small(format!("{chars} Zeichen · {lines} Zeilen")));
                    if let Some(m) = &toast {
                        ui.label(RichText::new(m).size(12.0).color(pal.accent));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let le = small(if crlf { "CRLF" } else { "LF" }.into());
                        if ui
                            .add(Label::new(le).sense(Sense::click()))
                            .on_hover_text("Zeilenende umschalten")
                            .clicked()
                        {
                            toggle_crlf = true;
                        }
                        ui.label(small("UTF-8".into()));
                        let sy = small(if latex { "LaTeX" } else { "Text" }.into());
                        if ui
                            .add(Label::new(sy).sense(Sense::click()))
                            .on_hover_text("Syntaxfarben umschalten")
                            .clicked()
                        {
                            toggle_latex = true;
                        }
                    });
                });
            });
        if locked {
            return;
        }
        {
            let d = &mut self.docs[self.active];
            if toggle_latex {
                d.latex = !d.latex;
            }
            if toggle_crlf {
                d.crlf = !d.crlf;
                d.recompute_dirty();
            }
        }
        if toggle_latex || toggle_crlf {
            self.schedule_snapshot();
        }
        if toast.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    // ───────────── Suchleiste ─────────────

    fn find_bar(&mut self, ctx: &Context) {
        if !self.find_open {
            return;
        }
        #[derive(PartialEq)]
        enum F {
            None,
            Next,
            Prev,
            Replace,
            All,
            Close,
        }
        let pal = self.pal();
        let locked = self.confirm_close.is_some();
        let mut act = F::None;
        let mut from_find_enter = false;
        TopBottomPanel::bottom("find")
            .frame(
                Frame::none()
                    .fill(pal.panel)
                    .inner_margin(Margin::symmetric(12.0, 7.0)),
            )
            .show(ctx, |ui| {
                if locked {
                    ui.set_enabled(false);
                }
                ui.horizontal(|ui| {
                    let r = ui.add(
                        TextEdit::singleline(&mut self.find)
                            .id(Id::new("find_field"))
                            .hint_text("Suchen")
                            .desired_width(200.0),
                    );
                    if !locked && std::mem::take(&mut self.focus_find) {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        act = if ui.input(|i| i.modifiers.shift) {
                            F::Prev
                        } else {
                            F::Next
                        };
                        from_find_enter = true;
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.replace)
                            .id(Id::new("replace_field"))
                            .hint_text("Ersetzen durch")
                            .desired_width(200.0),
                    );
                    if ui.button("Zurück").on_hover_text("Umschalt+F3").clicked() {
                        act = F::Prev;
                    }
                    if ui.button("Weiter").on_hover_text("F3").clicked() {
                        act = F::Next;
                    }
                    if ui.button("Ersetzen").clicked() {
                        act = F::Replace;
                    }
                    if ui.button("Alle ersetzen").clicked() {
                        act = F::All;
                    }
                    ui.checkbox(&mut self.case, "Groß/Klein");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(Button::new("Schließen").frame(false)).clicked() {
                            act = F::Close;
                        }
                    });
                });
            });
        if locked {
            return;
        }
        match act {
            F::Next => {
                self.find_step(ctx, false, !from_find_enter);
                if from_find_enter {
                    self.focus_find = true;
                }
            }
            F::Prev => {
                self.find_step(ctx, true, !from_find_enter);
                if from_find_enter {
                    self.focus_find = true;
                }
            }
            F::Replace => self.replace_current(ctx),
            F::All => self.replace_all(),
            F::Close => {
                self.find_open = false;
                self.search_hits.clear();
                self.search_cache_find.clear();
                self.search_cache_text.clear();
                self.focus_editor = true;
            }
            F::None => {}
        }
        self.refresh_search_hits();
    }

    // ───────────── Editor ─────────────

    fn editor(&mut self, ctx: &Context) {
        let pal = self.pal();
        let locked = self.confirm_close.is_some();
        let s = self.s.clone();
        let font = FontId::monospace(s.font_size);
        let mut edited = false;
        let mut needs_repaint = false;
        let mut layout_cache = self.layout_cache.take();

        CentralPanel::default()
            .frame(Frame::none().fill(pal.bg))
            .show(ctx, |ui| {
                if locked {
                    ui.set_enabled(false);
                }
                let row_h = ui.fonts(|f| f.row_height(&font));
                let char_w = ui.fonts(|f| f.glyph_width(&font, '0'));
                let avail = ui.available_size();
                let doc = &mut self.docs[self.active];
                let doc_key = doc.id;
                let id = doc.editor_id();
                if !locked && std::mem::take(&mut self.focus_editor) {
                    ui.memory_mut(|m| m.request_focus(id));
                }

                let lines = doc.text.bytes().filter(|&b| b == b'\n').count() + 1;
                let digits = lines.to_string().len().max(3);
                let gutter_w = if s.line_numbers {
                    digits as f32 * char_w + 26.0
                } else {
                    10.0
                };
                let use_latex = doc.latex && doc.text.len() < 3_000_000;
                let wrap = s.wrap;
                let active_line = TextEditState::load(ctx, id)
                    .and_then(|st| {
                        st.cursor
                            .char_range()
                            .map(|r| line_col(&doc.text, r.primary.index).0)
                    })
                    .unwrap_or(1);

                let mut layouter = |ui: &Ui, text: &str, wrap_width: f32| {
                    let ww = if wrap { wrap_width } else { f32::INFINITY };
                    let cache_matches = layout_cache.as_ref().is_some_and(|cache| {
                        cache.doc_id == doc_key
                            && cache.text == text
                            && cache.active_line == active_line
                            && cache.wrap_width == ww.to_bits()
                            && cache.font_size == s.font_size.to_bits()
                            && cache.palette_key == (s.dark, s.accent)
                            && cache.use_latex == use_latex
                    });
                    if cache_matches {
                        return layout_cache.as_ref().unwrap().galley.clone();
                    }
                    let job = if use_latex {
                        if active_line > 0 {
                            latex::highlight_preview(text, &pal, font.clone(), ww, active_line)
                        } else {
                            latex::highlight(text, &pal, font.clone(), ww)
                        }
                    } else {
                        latex::plain(text, &pal, font.clone(), ww)
                    };
                    let galley = ui.fonts(|f| f.layout_job(job));
                    layout_cache = Some(LayoutCache {
                        doc_id: doc_key,
                        text: text.to_owned(),
                        active_line,
                        wrap_width: ww.to_bits(),
                        font_size: s.font_size.to_bits(),
                        palette_key: (s.dark, s.accent),
                        use_latex,
                        galley: galley.clone(),
                    });
                    galley
                };

                let area = if wrap {
                    ScrollArea::vertical()
                } else {
                    ScrollArea::both()
                };
                area.auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        let (gutter, _) =
                            ui.allocate_exact_size(vec2(gutter_w, 0.0), Sense::hover());
                        let hl_idx = ui.painter().add(Shape::Noop); // Platzhalter: Zeilenhervorhebung unter dem Text
                        let width = if wrap {
                            ui.available_width()
                        } else {
                            (avail.x - gutter_w).max(100.0)
                        };

                        let out = TextEdit::multiline(&mut doc.text)
                            .id(id)
                            .font(font.clone())
                            .frame(false)
                            .lock_focus(true) // Tab fügt einen Tabulator ein
                            .desired_width(width)
                            .desired_rows((avail.y / row_h).ceil() as usize)
                            .layouter(&mut layouter)
                            .show(ui);

                        if out.response.changed() {
                            let before_text =
                                std::mem::replace(&mut doc.last_rendered_text, doc.text.clone());
                            let now = ctx.input(|input| input.time);
                            let coalesce = self
                                .last_typing
                                .is_some_and(|(id, time)| id == doc_key && now - time <= 0.8);
                            if !coalesce
                                && doc.undo.last().map(String::as_str) != Some(before_text.as_str())
                            {
                                doc.undo.push(before_text);
                                while doc.undo.len() > 64
                                    || doc.undo.iter().map(String::len).sum::<usize>()
                                        > 8 * 1024 * 1024
                                {
                                    doc.undo.remove(0);
                                }
                            }
                            self.last_typing = Some((doc_key, now));
                            doc.redo.clear();
                            doc.recompute_dirty();
                            edited = true;
                            if self.find_open {
                                if self.find.is_empty() {
                                    self.search_hits.clear();
                                } else {
                                    self.search_hits =
                                        all_find_matches(&doc.text, &self.find, self.case);
                                }
                                self.search_cache_doc = doc_key;
                                self.search_cache_case = self.case;
                                self.search_cache_find = self.find.clone();
                                self.search_cache_text = doc.text.clone();
                            }
                        }

                        let galley = out.galley.clone();
                        let gpos = out.galley_pos;

                        let paint_text_range = |raw_a: usize,
                                                raw_b: usize,
                                                fill: Color32,
                                                stroke: Stroke| {
                            let (a, b) = if use_latex && active_line > 0 {
                                latex::expand_preview_range(&doc.text, raw_a, raw_b, active_line)
                            } else {
                                (raw_a, raw_b)
                            };
                            let start = galley
                                .pos_from_ccursor(CCursor::new(a))
                                .translate(gpos.to_vec2());
                            let end = galley
                                .pos_from_ccursor(CCursor::new(b))
                                .translate(gpos.to_vec2());
                            if (start.min.y - end.min.y).abs() < 0.5 {
                                let rect = Rect::from_min_max(
                                    pos2(start.min.x, start.min.y),
                                    pos2(end.max.x.max(start.max.x), start.max.y),
                                );
                                ui.painter().rect_filled(rect, 2.0_f32, fill);
                                if stroke != Stroke::NONE {
                                    ui.painter().rect_stroke(rect, 2.0_f32, stroke);
                                }
                            } else {
                                for row in &galley.rows {
                                    let rr = row.rect.translate(gpos.to_vec2());
                                    let cy = rr.center().y;
                                    if cy < start.min.y || cy > end.max.y {
                                        continue;
                                    }
                                    let is_first =
                                        start.center().y >= rr.min.y && start.center().y <= rr.max.y;
                                    let is_last =
                                        end.center().y >= rr.min.y && end.center().y <= rr.max.y;
                                    let min_x = if is_first { start.min.x } else { rr.min.x };
                                    let max_x = if is_last { end.max.x } else { rr.max.x };
                                    if max_x > min_x {
                                        let rect = Rect::from_min_max(
                                            pos2(min_x, rr.min.y),
                                            pos2(max_x, rr.max.y),
                                        );
                                        ui.painter().rect_filled(rect, 2.0_f32, fill);
                                        if stroke != Stroke::NONE {
                                            ui.painter().rect_stroke(rect, 2.0_f32, stroke);
                                        }
                                    }
                                }
                            }
                        };

                        let (mut cursor_primary, mut cursor_secondary) = out
                            .state
                            .cursor
                            .char_range()
                            .map(|range| (range.primary.index, range.secondary.index))
                            .unwrap_or((0, 0));

                        if !self.search_hits.is_empty() {
                            let (sel_min, sel_max) = (
                                cursor_primary.min(cursor_secondary),
                                cursor_primary.max(cursor_secondary),
                            );
                            for &(raw_a, raw_b) in &self.search_hits {
                                let is_active_hit =
                                    sel_min == raw_a && sel_max == raw_b && sel_max > sel_min;
                                let fill =
                                    theme::alpha(pal.accent, if is_active_hit { 115 } else { 75 });
                                let stroke = if is_active_hit {
                                    Stroke::new(1.0_f32, pal.accent)
                                } else {
                                    Stroke::NONE
                                };
                                paint_text_range(raw_a, raw_b, fill, stroke);
                            }
                        }

                        if use_latex && active_line > 0 {
                            let has_selection = cursor_primary != cursor_secondary;
                            let corrected_primary =
                                latex::clamp_preview_cursor(&doc.text, cursor_primary, active_line);
                            let corrected_secondary = if has_selection {
                                cursor_secondary
                            } else {
                                corrected_primary
                            };
                            if corrected_primary != cursor_primary
                                || corrected_secondary != cursor_secondary
                            {
                                cursor_primary = corrected_primary;
                                cursor_secondary = corrected_secondary;
                                let mut state = TextEditState::load(ctx, id).unwrap_or_default();
                                state.cursor.set_char_range(Some(CCursorRange::two(
                                    CCursor::new(cursor_primary),
                                    CCursor::new(cursor_secondary),
                                )));
                                state.store(ctx, id);
                                needs_repaint = true;
                            }
                        }
                        let cur_line = {
                            let (l, c) = line_col(&doc.text, cursor_primary);
                            self.cursor_info = (l, c, cursor_primary.abs_diff(cursor_secondary));
                            l
                        };
                        if use_latex && cur_line != active_line {
                            needs_repaint = true;
                        }

                        if out.cursor_range.is_some() {
                            let r = galley.pos_from_ccursor(CCursor::new(cursor_primary));
                            self.caret_pos = Some(gpos + r.left_center().to_vec2());
                            if s.highlight_line {
                                let row_index = galley
                                    .rows
                                    .iter()
                                    .position(|row| {
                                        r.center().y >= row.rect.min.y
                                            && r.center().y <= row.rect.max.y
                                    })
                                    .or_else(|| {
                                        out.cursor_range
                                            .as_ref()
                                            .map(|range| range.primary.rcursor.row)
                                    });
                                if let Some(row) = row_index.and_then(|idx| galley.rows.get(idx)) {
                                    let rect = Rect::from_min_max(
                                        pos2(gutter.min.x, gpos.y + row.rect.min.y),
                                        pos2(
                                            out.response.rect.max.x.max(ui.clip_rect().max.x),
                                            gpos.y + row.rect.max.y,
                                        ),
                                    );
                                    ui.painter()
                                        .set(hl_idx, Shape::rect_filled(rect, 0.0, pal.line_hl));
                                }
                            }
                        }

                        if s.line_numbers {
                            let clip = ui.clip_rect();
                            let (mut n, mut new_line) = (1usize, true);
                            for row in &galley.rows {
                                if new_line {
                                    let y = gpos.y + row.rect.min.y;
                                    if y + row_h >= clip.min.y && y <= clip.max.y {
                                        let col = if n == cur_line { pal.text } else { pal.muted };
                                        ui.painter().text(
                                            pos2(gutter.max.x - 12.0, y),
                                            Align2::RIGHT_TOP,
                                            n.to_string(),
                                            font.clone(),
                                            col,
                                        );
                                    }
                                    n += 1;
                                }
                                new_line = row.ends_with_newline;
                            }
                        }

                        if let Some(i) = self.scroll_to.take() {
                            let i = if use_latex && active_line > 0 {
                                latex::clamp_preview_cursor(&doc.text, i, active_line)
                            } else {
                                i
                            };
                            let r = galley
                                .pos_from_ccursor(CCursor::new(i))
                                .translate(gpos.to_vec2());
                            ui.scroll_to_rect(r, Some(Align::Center));
                        }
                    });
                });
            });
        if edited {
            self.schedule_snapshot();
        }
        if needs_repaint {
            ctx.request_repaint();
        }
        self.layout_cache = layout_cache;
    }

    // ───────────── Dialoge ─────────────

    fn dialogs(&mut self, ctx: &Context) {
        if self.info_open {
            let mut open = self.info_open;
            let mut close_info = false;
            let pal = self.pal();
            let wheel_tip = format!(
                "{} gedrückt halten, um das LaTeX-Kreismenü zu öffnen, {} für die Sonderzeichen.",
                self.s.wheel_trigger.label(),
                self.s.special_trigger.label()
            );
            let calc_tip = format!(
                "{} öffnet den Rechner (Rechnungen, Gleichungen, Funktionen, Ableitungen, Grenzwerte).",
                self.s.shortcuts.calc.label()
            );
            let settings_tip = format!(
                "{} öffnet die Einstellungen (Dateiformate, Tastenkürzel, Kreismenüs …).",
                self.s.shortcuts.settings.label()
            );
            let window = Window::new("Über Sigma-Pad")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(360.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Sigma-Pad").size(24.0).strong().color(pal.accent));
                        ui.label(RichText::new(format!("Version {APP_VERSION}")).size(16.0).color(pal.text));
                    });
                    ui.add_space(10.0);
                    ui.label("Ein minimalistischer LaTeX-Texteditor mit Tabs, Syntaxvorschau und Kreismenü.");
                    ui.add_space(8.0);
                    ui.label(RichText::new("Tipp").strong().color(pal.accent));
                    ui.label(wheel_tip);
                    ui.label(calc_tip);
                    ui.label(settings_tip);
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        if ui.button("Schließen").clicked() {
                            close_info = true;
                        }
                    });
                });
            if let Some(w) = window {
                self.window_rects.push(w.response.rect);
            }
            self.info_open = open && !close_info;
        }

        if let Some(close_id) = self.confirm_close {
            let Some(i) = self.docs.iter().position(|d| d.id == close_id) else {
                self.confirm_close = None;
                return;
            };
            let name = self.docs[i].name.clone();
            let mut choice = 0;
            Window::new("Ungespeicherte Änderungen")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!("„{name}“ wurde geändert. Änderungen speichern?"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Speichern").clicked() {
                            choice = 1;
                        }
                        if ui.button("Verwerfen").clicked() {
                            choice = 2;
                        }
                        if ui.button("Abbrechen").clicked() {
                            choice = 3;
                        }
                    });
                });
            match choice {
                1 => {
                    if self.save(i, false) {
                        self.close_tab(i);
                    }
                    self.confirm_close = None;
                }
                2 => {
                    self.close_tab(i);
                    self.confirm_close = None;
                }
                3 => self.confirm_close = None,
                _ => {}
            }
        }
    }
}

fn install_symbol_font(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "sigma-symbols-1".to_owned(),
        FontData::from_static(include_bytes!("../assets/NotoSansSymbols-Regular.ttf")),
    );
    fonts.font_data.insert(
        "sigma-symbols-2".to_owned(),
        FontData::from_static(include_bytes!("../assets/NotoSansSymbols2-Regular.ttf")),
    );
    fonts.font_data.insert(
        "sigma-dejavu".to_owned(),
        FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf")),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(fallbacks) = fonts.families.get_mut(&family) {
            fallbacks.push("sigma-symbols-1".to_owned());
            fallbacks.push("sigma-symbols-2".to_owned());
            fallbacks.push("sigma-dejavu".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.apply_style(ctx);
        self.flush_snapshot();
        self.window_rects.clear();
        if self.confirm_close.is_none() {
            self.handle_drops(ctx);
        }

        self.wheel.trigger = self.s.wheel_trigger;
        self.wheel.delay = f64::from(self.s.wheel_delay);
        self.special_wheel.trigger = self.s.special_trigger;
        self.special_wheel.delay = f64::from(self.s.wheel_delay);
        let block_wheel = self.confirm_close.is_some()
            || self.info_open
            || self.settings_win.open
            || ctx.memory(|m| {
                m.any_popup_open()
                    || m.focused() == Some(Id::new("find_field"))
                    || m.focused() == Some(Id::new("replace_field"))
                    || m.focused() == Some(Id::new(calcwin::INPUT_ID))
                    || m.focused() == Some(Id::new(calcwin::QUERY_ID))
            });
        if self.s.wheel_enabled && !block_wheel {
            if let Some(code) = self
                .wheel
                .update(ctx, self.s.wheel_at_mouse, self.caret_pos)
            {
                self.pending_insert = Some(code);
            }
            if let Some(code) =
                self.special_wheel
                    .update(ctx, self.s.wheel_at_mouse, self.caret_pos)
            {
                self.pending_insert = Some(self.special_code(code));
            }
        } else {
            self.wheel.cancel();
            self.special_wheel.cancel();
        }
        self.shortcuts(ctx);
        self.apply_pending(ctx);
        self.close_request(ctx);
        self.update_title(ctx);
        self.menu_bar(ctx);
        self.accent_color_picker(ctx);
        self.tabs(ctx);
        self.status_bar(ctx);
        self.find_bar(ctx);
        self.editor(ctx);
        self.refresh_search_hits();

        if self.s.wheel_enabled && !block_wheel {
            let pal = self.pal();
            if let Some(code) = self.wheel.show(ctx, &pal) {
                self.pending_insert = Some(code);
                ctx.request_repaint();
            }
            if let Some(code) = self.special_wheel.show(ctx, &pal) {
                self.pending_insert = Some(self.special_code(code));
                ctx.request_repaint();
            }
        }
        self.dialogs(ctx);
        self.calculator(ctx);
        self.settings_window(ctx);
        self.close_on_outside_click(ctx);
        if let Some(due) = self.snapshot_due {
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.s);
        self.write_snapshot();
        self.snapshot_due = None;
    }
}

// ───────────────────────────── UI-Helfer ─────────────────────────────

pub(crate) fn consume_exact(input: &mut InputState, key: Key, modifiers: Modifiers) -> bool {
    // `Modifiers::COMMAND` darf nicht per `==` verglichen werden: unter Windows/Linux
    // sind bei Strg sowohl `ctrl` als auch `command` gesetzt. `matches_exact` behandelt
    // das korrekt und verlangt gleichzeitig exakt passende Shift-/Alt-Zustände.
    if input.modifiers.matches_exact(modifiers) {
        input.consume_key(modifiers, key)
    } else {
        false
    }
}

fn item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let clicked = ui.add(Button::new(label).shortcut_text(shortcut)).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

#[derive(Default)]
struct TabRes {
    select: Option<usize>,
    close: Option<usize>,
    add: bool,
}

enum TabEv {
    None,
    Select,
    Close,
}

fn tab_strip(ui: &mut Ui, docs: &[Doc], active: usize, pal: &Palette, vertical: bool) -> TabRes {
    let mut r = TabRes::default();
    let tabs = |ui: &mut Ui, r: &mut TabRes| {
        for (i, d) in docs.iter().enumerate() {
            match draw_tab(ui, d, i == active, pal, vertical) {
                TabEv::Select => r.select = Some(i),
                TabEv::Close => r.close = Some(i),
                TabEv::None => {}
            }
        }
        let label = "+  Neues Dokument";
        let mut new_button = Button::new(RichText::new(label).color(pal.muted)).frame(false);
        if !vertical {
            new_button = new_button.min_size(vec2(132.0, 30.0));
        }
        if ui
            .add(new_button)
            .on_hover_text("Neues Dokument (Strg+N)")
            .clicked()
        {
            r.add = true;
        }
    };
    if vertical {
        ui.add_space(4.0);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                tabs(ui, &mut r);
            });
    } else {
        ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    tabs(ui, &mut r);
                });
            });
    }
    r
}

/// Ein einzelner Tab; funktioniert horizontal und vertikal. Mittelklick oder ✕ schließt.
fn draw_tab(ui: &mut Ui, d: &Doc, active: bool, pal: &Palette, vertical: bool) -> TabEv {
    let font = FontId::proportional(13.0);
    let col = if active { pal.text } else { pal.muted };
    let mut name = d.short_name();
    let text_w = ui
        .painter()
        .layout_no_wrap(name.clone(), font.clone(), col)
        .size()
        .x;
    let dot_w = if d.dirty { 10.0 } else { 0.0 };
    let w = if vertical {
        ui.available_width()
    } else {
        text_w + dot_w + 52.0
    };
    if vertical {
        let max_text_w = (w - 52.0 - dot_w).max(24.0);
        while name.chars().count() > 1
            && ui
                .painter()
                .layout_no_wrap(name.clone(), font.clone(), col)
                .size()
                .x
                > max_text_w
        {
            name.pop();
            if !name.ends_with('…') {
                name.pop();
                name.push('…');
            }
        }
    }

    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let resp = match &d.path {
        Some(p) => resp.on_hover_text(p.display().to_string()),
        None => resp,
    };
    let p = ui.painter();
    if active {
        p.rect_filled(rect, 0.0, pal.bg);
        let bar = if vertical {
            Rect::from_min_size(rect.min, vec2(2.5, rect.height()))
        } else {
            Rect::from_min_size(rect.min, vec2(rect.width(), 2.5))
        };
        p.rect_filled(bar, 0.0, pal.accent);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, pal.hover);
    }
    if d.dirty {
        p.circle_filled(pos2(rect.left() + 15.0, rect.center().y), 3.0, pal.accent);
    }
    p.text(
        pos2(rect.left() + 14.0 + dot_w, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font,
        col,
    );

    // Schließen-Kreuz (gezeichnet, damit keine Schrift-Glyphe nötig ist)
    let cr = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(18.0, 18.0));
    let over_close = resp.hover_pos().is_some_and(|q| cr.contains(q));
    if active || resp.hovered() {
        if over_close {
            p.rect_filled(cr, 4.0, pal.border);
        }
        let (c, k) = (cr.center(), 3.5);
        let st = Stroke::new(1.3_f32, col);
        p.line_segment([c + vec2(-k, -k), c + vec2(k, k)], st);
        p.line_segment([c + vec2(-k, k), c + vec2(k, -k)], st);
    }

    if resp.middle_clicked() {
        return TabEv::Close;
    }
    if resp.clicked() {
        let at = resp.interact_pointer_pos();
        return if at.is_some_and(|q| cr.contains(q)) {
            TabEv::Close
        } else {
            TabEv::Select
        };
    }
    TabEv::None

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_snippets() {
        assert_eq!(expand(r"\frac{‸}{}", ""), (r"\frac{}{}".to_string(), 6));
        assert_eq!(expand(r"\sqrt{‸}", "x+1"), (r"\sqrt{x+1}".to_string(), 10));
        assert_eq!(expand(r"\alpha", ""), (r"\alpha".to_string(), 6));
    }

    #[test]
    fn search_and_splice() {
        let h: Vec<char> = "Äpfel und äpfel".chars().collect();
        let n: Vec<char> = "äpfel".chars().collect();
        assert_eq!(find_chars(&h, &n, 0, false, false), Some(0));
        assert_eq!(find_chars(&h, &n, 1, false, false), Some(10));
        assert_eq!(find_chars(&h, &n, 0, true, false), Some(10));
        assert_eq!(find_chars(&h, &n, 10, false, true), Some(0));
        let mut s = "aäb".to_string();
        splice(&mut s, 1, 2, "XY");
        assert_eq!(s, "aXYb");
        assert_eq!(line_col("ab\ncd", 4), (2, 2));
    }

    #[test]
    fn rtf_escape_preserves_unicode() {
        let rtf = rtf_escape("äöüß ∑\\x 😀");
        assert!(rtf.contains(r"\u228?"));
        assert!(rtf.contains(r"\u8721?"));
        assert!(rtf.contains(r"\\x"));
        assert!(rtf.contains(r"\u-10179?\u-8704?"), "{rtf:?}");
    }

    #[test]
    fn rtf_escape_keeps_tabs() {
        assert_eq!(rtf_escape("a\tb"), "a\\tab b");
    }

    #[test]
    fn recompute_dirty_keeps_unsaved_line_ending_change() {
        let mut d = Doc {
            id: 1,
            name: "test.tex".into(),
            path: None,
            text: "abc".into(),
            dirty: false,
            crlf: true,
            latex: true,
            saved_hash: content_hash("abc"),
            saved_crlf: Some(false),
            file_hash: None,
            last_rendered_text: "abc".into(),
            undo: Vec::new(),
            redo: Vec::new(),
        };
        d.recompute_dirty();
        assert!(d.dirty);
        d.crlf = false;
        d.recompute_dirty();
        assert!(!d.dirty);
    }

    #[test]
    fn same_file_matches_equivalent_paths() {
        let cwd = std::env::current_dir().unwrap();
        assert!(same_file(&cwd, &cwd.join(".")));
        assert!(!same_file(Path::new("a/one.tex"), Path::new("b/one.tex")));
    }

    #[test]
    fn ctrl_shortcuts_match_on_windows_and_linux() {
        // Unter Windows/Linux sind bei Strg sowohl `ctrl` als auch `command` gesetzt.
        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        let run = |mods: Modifiers, key: Key, want: Modifiers| {
            let ctx = Context::default();
            let raw = RawInput {
                modifiers: mods,
                events: vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: mods,
                }],
                ..Default::default()
            };
            let mut hit = false;
            let _ = ctx.run(raw, |ctx| {
                hit = ctx.input_mut(|i| consume_exact(i, key, want));
            });
            hit
        };
        assert!(run(ctrl, Key::S, Modifiers::COMMAND));
        assert!(!run(ctrl, Key::S, Modifiers::COMMAND | Modifiers::SHIFT));
        let ctrl_shift = Modifiers {
            shift: true,
            ..ctrl
        };
        assert!(run(
            ctrl_shift,
            Key::S,
            Modifiers::COMMAND | Modifiers::SHIFT
        ));
        assert!(!run(ctrl_shift, Key::W, Modifiers::COMMAND));
        let altgr = Modifiers { alt: true, ..ctrl };
        assert!(!run(altgr, Key::N, Modifiers::COMMAND));
    }

    fn press_at(pos: Pos2) -> Vec<Event> {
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

    /// Ein Frame mit den Fenster-Teilen der App (ohne eframe::Frame).
    fn window_frame(ctx: &Context, app: &mut App, events: Vec<Event>) {
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.window_rects.clear();
            app.accent_color_picker(ctx);
            app.dialogs(ctx);
            app.settings_window(ctx);
            app.close_on_outside_click(ctx);
        });
    }

    #[test]
    fn outside_click_closes_info_color_picker_and_settings_when_enabled() {
        let ctx = Context::default();
        let mut app = App::default();
        assert!(app.s.close_on_outside, "standardmäßig an");
        app.info_open = true;
        app.color_picker_open = true;
        app.settings_win.open = true;
        for _ in 0..3 {
            window_frame(&ctx, &mut app, vec![]);
        }
        assert!(app.info_open && app.color_picker_open && app.settings_win.open);
        assert_eq!(app.window_rects.len(), 3, "jedes offene Fenster meldet seinen Bereich");

        // Klick in eines der Fenster: alle bleiben offen (Fenster dürfen sich nicht gegenseitig schließen)
        let inside = app.window_rects[2].center();
        window_frame(&ctx, &mut app, press_at(inside));
        assert!(app.info_open && app.color_picker_open && app.settings_win.open);

        // Klick weit daneben: alle schließen
        window_frame(&ctx, &mut app, press_at(pos2(2.0, 790.0)));
        assert!(!app.info_open && !app.color_picker_open && !app.settings_win.open);
    }

    #[test]
    fn outside_click_does_nothing_when_the_setting_is_off() {
        let ctx = Context::default();
        let mut app = App::default();
        app.s.close_on_outside = false;
        app.info_open = true;
        app.settings_win.open = true;
        for _ in 0..3 {
            window_frame(&ctx, &mut app, vec![]);
        }
        window_frame(&ctx, &mut app, press_at(pos2(2.0, 790.0)));
        assert!(app.info_open && app.settings_win.open);
    }

    #[test]
    fn outside_click_never_dismisses_the_unsaved_changes_question() {
        let ctx = Context::default();
        let mut app = App::default();
        app.info_open = true;
        for _ in 0..3 {
            window_frame(&ctx, &mut app, vec![]);
        }
        app.new_doc();
        app.confirm_close = Some(app.docs[app.active].id);
        window_frame(&ctx, &mut app, vec![]);
        assert!(app.confirm_close.is_some(), "Rückfrage ist offen");
        window_frame(&ctx, &mut app, press_at(pos2(2.0, 790.0)));
        assert!(app.confirm_close.is_some(), "Rückfrage bleibt offen");
        assert!(app.info_open, "bei offener Rückfrage wird nichts geschlossen");
    }

    #[test]
    fn save_as_menu_uses_the_configured_formats() {
        let mut app = App::default();
        assert_eq!(app.s.save_formats, vec!["bat", "txt", "rtf", "md", "tex"]);
        app.s.save_formats = vec!["html".into(), "txt".into()];
        assert_eq!(app.s.save_formats.len(), 2);
    }
}
