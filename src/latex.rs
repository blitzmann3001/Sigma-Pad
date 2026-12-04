//! Einfache LaTeX-Syntaxhervorhebung (Befehle, Mathe-Modus, Kommentare, Klammern).

use crate::theme::Palette;
use eframe::egui::{
    text::{LayoutJob, LayoutSection},
    Align, FontId, TextFormat,
};

#[derive(Clone, Copy)]
enum Tok {
    Text,
    Cmd,
    Math,
    Comment,
    Brace,
}

/// Die Vorschau muss dieselbe Zeichenanzahl wie der Quelltext behalten, damit
/// der Editor Cursor, Auswahl und Treffer weiterhin richtig zuordnen kann.
/// Unsichtbare Auffüllzeichen werden deshalb wie normale Zeichen gespeichert.
/// Für Hoch- und Tiefstellungen merken wir zusätzlich den sichtbaren Bereich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScriptPosition {
    Superscript,
    Subscript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScriptSpan {
    start: usize,
    end: usize,
    position: ScriptPosition,
}

#[derive(Debug, Default)]
struct PreviewLine {
    text: String,
    scripts: Vec<ScriptSpan>,
}

impl PreviewLine {
    fn literal(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            scripts: Vec::new(),
        }
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    fn visible(&self) -> String {
        self.text.replace('\u{200b}', "")
    }

    fn append(&mut self, mut other: Self) {
        let offset = self.len();
        self.text.push_str(&other.text);
        for span in &mut other.scripts {
            span.start += offset;
            span.end += offset;
        }
        self.scripts.extend(other.scripts);
    }

    fn append_text(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn append_padded(&mut self, shown: Self, source_len: usize) {
        let start = self.len();
        let shown_len = shown.len();
        self.append(shown);
        for _ in shown_len..source_len {
            self.text.push('\u{200b}');
        }
        debug_assert_eq!(self.len() - start, source_len);
    }

    fn as_script(mut self, position: ScriptPosition) -> Self {
        let end = self.len();
        if end > 0 {
            self.scripts.push(ScriptSpan {
                start: 0,
                end,
                position,
            });
        }
        self
    }
}

pub fn plain(text: &str, pal: &Palette, font: FontId, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, pal.text));
    job.wrap.max_width = wrap;
    job
}

pub fn highlight(text: &str, pal: &Palette, font: FontId, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let b = text.as_bytes();
    let n = b.len();
    let (mut i, mut math) = (0, false);

    while i < n {
        let (end, tok) = match b[i] {
            b'%' => (text[i..].find('\n').map_or(n, |p| i + p), Tok::Comment),
            b'\\' => {
                let mut j = i + 1;
                if j < n && b[j].is_ascii_alphabetic() {
                    while j < n && b[j].is_ascii_alphabetic() {
                        j += 1;
                    }
                    if j < n && b[j] == b'*' {
                        j += 1;
                    }
                } else if j < n {
                    j += text[j..].chars().next().map_or(1, |c| c.len_utf8());
                }
                (j, Tok::Cmd)
            }
            b'$' => {
                math = !math;
                (
                    if i + 1 < n && b[i + 1] == b'$' {
                        i + 2
                    } else {
                        i + 1
                    },
                    Tok::Math,
                )
            }
            b'{' | b'}' => (i + 1, Tok::Brace),
            _ => {
                let mut j = i + 1;
                while j < n && !matches!(b[j], b'%' | b'\\' | b'$' | b'{' | b'}') {
                    j += 1;
                }
                (j, if math { Tok::Math } else { Tok::Text })
            }
        };
        let color = match tok {
            Tok::Text => pal.text,
            Tok::Cmd => pal.accent,
            Tok::Math => pal.math,
            Tok::Comment => pal.comment,
            Tok::Brace => pal.muted,
        };
        job.append(&text[i..end], 0.0, TextFormat::simple(font.clone(), color));
        i = end;
    }
    if job.sections.is_empty() {
        job.append("", 0.0, TextFormat::simple(font, pal.text));
    }
    job
}

/// Erstellt für inaktive Zeilen eine lesbarere mathematische Ansicht. Die
/// Zeichenanzahl bleibt gleich, damit Cursor- und Auswahlpositionen stimmen.
pub fn highlight_preview(
    text: &str,
    pal: &Palette,
    font: FontId,
    wrap: f32,
    active_line: usize,
) -> LayoutJob {
    let mut shown = PreviewLine::default();
    for (line_no, line) in text.split_inclusive('\n').enumerate() {
        if line_no + 1 == active_line {
            shown.append(PreviewLine::literal(line));
        } else {
            shown.append(preview_line(line));
        }
    }
    let mut job = highlight(&shown.text, pal, font.clone(), wrap);
    apply_script_format(&mut job, &shown.scripts, &font);
    job
}

/// Wendet nach der normalen Syntaxfärbung die mathematische Schriftgröße und
/// Ausrichtung auf Hoch- bzw. Tiefstellungen an. Die zugrunde liegenden
/// Zeichen bleiben normaler Text; damit funktionieren auch Ausdrücke wie
/// `x^{n+1}` oder `x^\\alpha`, für die Unicode keine brauchbaren Hochzeichen
/// anbietet.
fn apply_script_format(job: &mut LayoutJob, scripts: &[ScriptSpan], font: &FontId) {
    if scripts.is_empty() {
        return;
    }

    let scripts: Vec<_> = scripts
        .iter()
        .filter_map(|span| {
            let start = char_to_byte(&job.text, span.start);
            let end = char_to_byte(&job.text, span.end);
            (start < end).then_some((start, end, span.position))
        })
        .collect();
    if scripts.is_empty() {
        return;
    }

    let mut sections = Vec::with_capacity(job.sections.len() + scripts.len() * 2);
    for section in std::mem::take(&mut job.sections) {
        let mut boundaries = vec![section.byte_range.start, section.byte_range.end];
        for &(start, end, _) in &scripts {
            if start < section.byte_range.end && end > section.byte_range.start {
                boundaries.push(start.max(section.byte_range.start));
                boundaries.push(end.min(section.byte_range.end));
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();

        for pair in boundaries.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            if start == end {
                continue;
            }
            let mut format = section.format.clone();
            if let Some((_, _, position)) = scripts
                .iter()
                .rev()
                .find(|&&(script_start, script_end, _)| script_start <= start && end <= script_end)
            {
                format.font_id.size = font.size * 0.72;
                format.valign = match position {
                    ScriptPosition::Superscript => Align::Min,
                    // Egui bietet kein separates "lowered"-Alignment. Ein
                    // kleiner Text am unteren Zeilenrand ist die lesbarste
                    // verfügbare Darstellung für Tiefstellungen.
                    ScriptPosition::Subscript => Align::Max,
                };
            }
            sections.push(LayoutSection {
                leading_space: if start == section.byte_range.start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: start..end,
                format,
            });
        }
    }
    job.sections = sections;
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte_index, _)| byte_index)
}

/// Erweitert einen Treffer, der innerhalb eines kompaktierten Preview-Konstrukts
/// liegt, auf dessen sichtbare Quellspanne. Dadurch kollabiert ein Treffer in
/// `\sqrt{100}` nicht auf die Zero-Width-Auffüllung hinter dem sichtbaren Radikanden.
///
/// Die aktive Zeile (1-basiert) wird roh angezeigt und daher nie verändert.
pub fn expand_preview_range(
    text: &str,
    mut start: usize,
    mut end: usize,
    active_line: usize,
) -> (usize, usize) {
    let mut offset = 0;
    for (line_no, line) in text.split_inclusive('\n').enumerate() {
        let chars: Vec<char> = line.chars().collect();
        if line_no + 1 == active_line {
            offset += chars.len();
            continue;
        }
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' {
                break;
            }
            if let Some((after, _)) = parse_construct(&chars, i, false) {
                let span_start = offset + i;
                let span_end = offset + after;
                if after > i && start < span_end && end > span_start {
                    start = start.min(span_start);
                    end = end.max(span_end);
                }
                i = after;
                continue;
            }
            if chars[i] == '\\' && i + 1 < chars.len() && !chars[i + 1].is_ascii_alphabetic() {
                i += 2;
                continue;
            }
            i += 1;
        }
        offset += chars.len();
    }
    (start, end)
}

/// Setzt einen Cursor, der in einer *inaktiven* (verkürzt dargestellten) Zeile mitten in
/// einem Konstrukt landet, an dessen Anfang. In der aktiven Zeile (roh angezeigt) bleibt
/// der Cursor unverändert, sonst ließe sich z. B. in `\frac{|}{}` nichts mehr eingeben.
pub fn clamp_preview_cursor(text: &str, position: usize, active_line: usize) -> usize {
    let (start, end) =
        expand_preview_range(text, position, position.saturating_add(1), active_line);
    if start < position && position < end {
        start
    } else {
        position
    }
}

/// Gemeinsamer Konstrukt-Parser für `preview_line` (`render = true`) und
/// `expand_preview_range` (`render = false`), damit kompakte Darstellung und
/// Quellspannen-Berechnung exakt übereinstimmen.
fn parse_construct(chars: &[char], i: usize, render: bool) -> Option<(usize, PreviewLine)> {
    if (chars[i] == '^' || chars[i] == '_') && i + 1 < chars.len() {
        if let Some((body, after)) = script_atom(chars, i + 1) {
            let shown = if render {
                preview_line(&body).as_script(if chars[i] == '^' {
                    ScriptPosition::Superscript
                } else {
                    ScriptPosition::Subscript
                })
            } else {
                PreviewLine::default()
            };
            return Some((after, shown));
        }
    }
    if chars[i] == '-' && (i == 0 || chars[i - 1] != '-') {
        // `---` = Gedankenstrich, `1--5` = Bis-Strich (TikZ-Pfade `(a)--(b)` bleiben unberührt)
        let run = chars[i..].iter().take_while(|&&c| c == '-').count();
        let next = chars.get(i + run).copied();
        let prev_alnum = i > 0 && chars[i - 1].is_alphanumeric();
        let dash = match run {
            3 => Some("—"),
            2 if prev_alnum && next.is_some_and(char::is_alphanumeric) => Some("–"),
            _ => None,
        };
        if let Some(d) = dash {
            return Some((
                i + run,
                if render {
                    PreviewLine::literal(d)
                } else {
                    PreviewLine::default()
                },
            ));
        }
        return None;
    }
    if chars[i] != '\\' {
        return None;
    }
    let mut j = i + 1;
    while j < chars.len() && chars[j].is_ascii_alphabetic() {
        j += 1;
    }
    if j == i + 1 {
        return parse_escape(chars, i, render);
    }
    let command: String = chars[i + 1..j].iter().collect();

    if matches!(command.as_str(), "left" | "right") && j < chars.len() && "|()[]".contains(chars[j])
    {
        let shown = if render {
            PreviewLine::literal(chars[j].to_string())
        } else {
            PreviewLine::default()
        };
        return Some((j + 1, shown));
    }
    if matches!(command.as_str(), "frac" | "dfrac" | "tfrac") {
        if let Some((num, after_num)) = group(chars, j) {
            if let Some((den, after_den)) = group(chars, after_num) {
                let shown = if render {
                    let mut fraction = PreviewLine::literal("(");
                    fraction.append(preview_line(&num));
                    fraction.append_text(")/(");
                    fraction.append(preview_line(&den));
                    fraction.append_text(")");
                    fraction
                } else {
                    PreviewLine::default()
                };
                return Some((after_den, shown));
            }
        }
    }
    if matches!(
        command.as_str(),
        "sqrt"
            | "vec"
            | "overline"
            | "textbf"
            | "textit"
            | "hat"
            | "bar"
            | "tilde"
            | "dot"
            | "ddot"
            | "overrightarrow"
            | "mathbf"
            | "mathrm"
            | "mathcal"
            | "mathsf"
            | "mathit"
            | "boldsymbol"
            | "text"
            | "operatorname"
            | "underline"
            | "emph"
            | "textrm"
            | "textsf"
            | "texttt"
            | "textsc"
            | "textup"
            | "textnormal"
            | "mathtt"
            | "mathfrak"
            | "mathscr"
            | "bm"
            | "mbox"
            | "hbox"
            | "ensuremath"
    ) {
        if let Some((body, after)) = group(chars, j) {
            let shown = if render {
                let body = preview_line(&body);
                match command.as_str() {
                    // Der Radikand wird immer geklammert. Ohne Klammern wären
                    // `\sqrt{14}+12` und `\sqrt{14+12}` in der Vorschau beide
                    // nur als `√14+12` lesbar.
                    "sqrt" => {
                        let mut root = PreviewLine::literal("√(");
                        root.append(body);
                        root.append_text(")");
                        root
                    }
                    "vec" | "overrightarrow" => grouped_decoration(body, '⃗'),
                    "overline" | "bar" => grouped_decoration(body, '̅'),
                    "hat" => grouped_decoration(body, '\u{302}'),
                    "tilde" => grouped_decoration(body, '\u{303}'),
                    "dot" => grouped_decoration(body, '\u{307}'),
                    "ddot" => grouped_decoration(body, '\u{308}'),
                    _ => body,
                }
            } else {
                PreviewLine::default()
            };
            return Some((after, shown));
        }
    }
    if command == "mathbb" {
        if let Some((body, after)) = group(chars, j) {
            let shown = if render {
                match body.trim() {
                    "R" => PreviewLine::literal("ℝ"),
                    "N" => PreviewLine::literal("ℕ"),
                    "Z" => PreviewLine::literal("ℤ"),
                    "Q" => PreviewLine::literal("ℚ"),
                    "C" => PreviewLine::literal("ℂ"),
                    _ => preview_line(&body),
                }
            } else {
                PreviewLine::default()
            };
            return Some((after, shown));
        }
    }
    if command == "begin" {
        if let Some((after, shown)) = parse_environment(chars, i, j) {
            return Some((after, if render { shown } else { PreviewLine::default() }));
        }
    }
    if command == "binom" {
        if let Some((top, after_top)) = group(chars, j) {
            if let Some((bottom, after_bottom)) = group(chars, after_top) {
                let shown = if render {
                    let mut binom = PreviewLine::literal("(");
                    binom.append(preview_line(&top));
                    binom.append_text(" über ");
                    binom.append(preview_line(&bottom));
                    binom.append_text(")");
                    binom
                } else {
                    PreviewLine::default()
                };
                return Some((after_bottom, shown));
            }
        }
    }
    if matches!(command.as_str(), "int" | "iint" | "oint" | "sum" | "prod" | "lim") {
        let base = match command.as_str() {
            "int" => "∫",
            "iint" => "∬",
            "oint" => "∮",
            "sum" => "Σ",
            "prod" => "Π",
            _ => "lim",
        };
        let mut after = j;
        let mut lower = None;
        let mut upper = None;
        while after < chars.len() && matches!(chars[after], '_' | '^') {
            let marker = chars[after];
            let Some((body, next)) = script_atom(chars, after + 1) else {
                break;
            };
            if marker == '_' {
                lower = Some(body);
            } else {
                upper = Some(body);
            }
            after = next;
        }
        if after != j {
            let shown = if render {
                let mut shown = PreviewLine::literal(base);
                if command == "lim" {
                    if let Some(body) = lower {
                        shown.append(preview_line(&body).as_script(ScriptPosition::Subscript));
                    }
                } else if let Some(body) = lower {
                    shown.append(preview_line(&body).as_script(ScriptPosition::Subscript));
                }
                if let Some(body) = upper {
                    shown.append(preview_line(&body).as_script(ScriptPosition::Superscript));
                }
                shown
            } else {
                PreviewLine::default()
            };
            return Some((after, shown));
        }
    }
    if matches!(command.as_str(), "c" | "v" | "u" | "H" | "k" | "r") {
        let mark = command.chars().next().unwrap_or('c');
        if let Some((base, after)) = accent_base(chars, j, true) {
            if let Some(composed) = compose_accent(mark, base) {
                return Some((after, accent_preview(composed, render)));
            }
        }
        return None;
    }
    if command == "pmod" {
        if let Some((body, after)) = group(chars, j) {
            let shown = if render {
                let mut line = PreviewLine::literal("(mod ");
                line.append(preview_line(&body));
                line.append_text(")");
                line
            } else {
                PreviewLine::default()
            };
            return Some((after, shown));
        }
    }
    if let Some(text) = text_symbol(&command) {
        // `\ss{}` / `\ldots{}`: das leere Klammerpaar beendet nur den Befehl
        // Ohne `{}` ignoriert TeX die Leerzeichen hinter einem Befehlswort.
        let mut after = j;
        if chars.get(j) == Some(&'{') && chars.get(j + 1) == Some(&'}') {
            after = j + 2;
        } else {
            while chars.get(after) == Some(&' ') {
                after += 1;
            }
        }
        return Some((after, accent_preview(text, render)));
    }
    let symbol = match command.as_str() {
        "infty" => "∞",
        "to" => "→",
        "Rightarrow" => "⇒",
        "Leftrightarrow" => "⇔",
        "leq" => "≤",
        "geq" => "≥",
        "neq" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "in" => "∈",
        "notin" => "∉",
        "subseteq" => "⊆",
        "forall" => "∀",
        "exists" => "∃",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" => "∅",
        "neg" => "¬",
        "partial" => "∂",
        "times" => "×",
        "cdot" => "·",
        "pm" => "±",
        "div" => "÷",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "varepsilon" => "ε",
        "theta" => "θ",
        "lambda" => "λ",
        "mu" => "μ",
        "pi" => "π",
        "sigma" => "σ",
        "varphi" => "φ",
        "omega" => "ω",
        "Delta" => "Δ",
        "Gamma" => "Γ",
        "Lambda" => "Λ",
        "Omega" => "Ω",
        "log" => "log",
        "ln" => "ln",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "cot" => "cot",
        "sec" => "sec",
        "csc" => "csc",
        "arcsin" => "arcsin",
        "arccos" => "arccos",
        "arctan" => "arctan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "exp" => "exp",
        "det" => "det",
        "dim" => "dim",
        "ker" => "ker",
        "max" => "max",
        "min" => "min",
        "sup" => "sup",
        "inf" => "inf",
        "gcd" => "ggT",
        "arg" => "arg",
        "epsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "iota" => "ι",
        "kappa" => "κ",
        "nu" => "ν",
        "xi" => "ξ",
        "rho" => "ρ",
        "tau" => "τ",
        "upsilon" => "υ",
        "chi" => "χ",
        "psi" => "ψ",
        "phi" => "φ",
        "vartheta" => "ϑ",
        "Theta" => "Θ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Upsilon" => "Υ",
        "leftarrow" | "gets" => "←",
        "rightarrow" => "→",
        "leftrightarrow" => "↔",
        "Leftarrow" => "⇐",
        "Longrightarrow" | "implies" => "⟹",
        "iff" => "⟺",
        "mapsto" => "↦",
        "subset" => "⊂",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "setminus" => "∖",
        "ll" => "≪",
        "gg" => "≫",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "perp" => "⊥",
        "parallel" => "∥",
        "angle" => "∠",
        "nabla" => "∇",
        "circ" => "∘",
        "ldots" | "dots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "oplus" => "⊕",
        "otimes" => "⊗",
        "wedge" | "land" => "∧",
        "vee" | "lor" => "∨",
        "ast" => "∗",
        "bullet" => "•",
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "aleph" => "ℵ",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "quad" | "enspace" => " ",
        "qquad" => "  ",
        "top" => "⊤",
        "ne" => "≠",
        "le" | "leqslant" => "≤",
        "ge" | "geqslant" => "≥",
        "mp" => "∓",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "updownarrow" => "↕",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "nearrow" => "↗",
        "searrow" => "↘",
        "nwarrow" => "↖",
        "swarrow" => "↙",
        "longrightarrow" => "⟶",
        "longleftarrow" => "⟵",
        "longleftrightarrow" => "⟷",
        "hookrightarrow" => "↪",
        "rightleftharpoons" => "⇌",
        "ni" => "∋",
        "subsetneq" => "⊊",
        "nsubseteq" => "⊈",
        "nleq" => "≰",
        "ngeq" => "≱",
        "nless" => "≮",
        "ngtr" => "≯",
        "prec" => "≺",
        "succ" => "≻",
        "preceq" => "⪯",
        "succeq" => "⪰",
        "lnot" => "¬",
        "varnothing" => "∅",
        "nexists" => "∄",
        "bot" => "⊥",
        "mid" | "vert" | "lvert" | "rvert" => "|",
        "nmid" => "∤",
        "Vert" | "lVert" | "rVert" => "‖",
        "lbrace" => "{",
        "rbrace" => "}",
        "lbrack" => "[",
        "rbrack" => "]",
        "odot" => "⊙",
        "ominus" => "⊖",
        "oslash" => "⊘",
        "bigcup" => "⋃",
        "bigcap" => "⋂",
        "wp" => "℘",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "imath" => "ı",
        "degree" => "°",
        "therefore" => "∴",
        "because" => "∵",
        "prime" => "′",
        "dagger" => "†",
        "ddagger" => "‡",
        "star" => "⋆",
        "diamond" => "⋄",
        "triangle" => "△",
        "square" | "Box" => "□",
        "blacksquare" => "■",
        "checkmark" => "✓",
        "bigstar" => "★",
        "heartsuit" => "♡",
        "varheartsuit" => "♥",
        "spadesuit" => "♠",
        "clubsuit" => "♣",
        "diamondsuit" => "♢",
        "varrho" => "ϱ",
        "varsigma" => "ς",
        "varpi" => "ϖ",
        "omicron" => "ο",
        "dotsc" | "dotsb" | "dotsm" | "dotsi" => "…",
        "bmod" | "mod" => "mod",
        _ => "",
    };
    if !symbol.is_empty() {
        return Some((
            j,
            if render {
                PreviewLine::literal(symbol)
            } else {
                PreviewLine::default()
            },
        ));
    }
    None
}

fn starts_with_at(chars: &[char], at: usize, pat: &str) -> bool {
    let mut k = at;
    for p in pat.chars() {
        if chars.get(k) != Some(&p) {
            return false;
        }
        k += 1;
    }
    true
}

/// Sucht das passende `\end{name}` (gleichnamige Umgebungen werden mitgezählt).
fn find_environment_end(chars: &[char], from: usize, name: &str) -> Option<(usize, usize)> {
    let begin = format!("\\begin{{{name}}}");
    let end = format!("\\end{{{name}}}");
    let mut depth = 1;
    let mut k = from;
    while k < chars.len() {
        if chars[k] == '\\' {
            if chars.get(k + 1) == Some(&'\\') {
                k += 2;
                continue;
            }
            if starts_with_at(chars, k, &begin) {
                depth += 1;
                k += begin.chars().count();
                continue;
            }
            if starts_with_at(chars, k, &end) {
                depth -= 1;
                if depth == 0 {
                    return Some((k, k + end.chars().count()));
                }
                k += end.chars().count();
                continue;
            }
            k += 2;
            continue;
        }
        k += 1;
    }
    None
}

/// Zerlegt den Inhalt einer Matrix-Umgebung in Zeilen (`\\`) und Zellen (`&`).
fn split_environment_rows(body: &[char]) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let (mut braces, mut envs) = (0i32, 0i32);
    let mut k = 0;
    while k < body.len() {
        let c = body[k];
        if c == '\\' {
            if body.get(k + 1) == Some(&'\\') {
                if braces == 0 && envs == 0 {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                    k += 2;
                    // optionaler Zeilenabstand `\\[2pt]`
                    if body.get(k) == Some(&'[') {
                        if let Some(close) = body[k..].iter().position(|&ch| ch == ']') {
                            k += close + 1;
                        }
                    }
                } else {
                    cell.push_str("\\\\");
                    k += 2;
                }
                continue;
            }
            if starts_with_at(body, k, "\\begin{") {
                envs += 1;
            } else if starts_with_at(body, k, "\\end{") {
                envs -= 1;
            }
            cell.push('\\');
            if let Some(&next) = body.get(k + 1) {
                cell.push(next);
                k += 2;
            } else {
                k += 1;
            }
            continue;
        }
        match c {
            '{' => braces += 1,
            '}' => braces = (braces - 1).max(0),
            '&' if braces == 0 && envs == 0 => {
                row.push(std::mem::take(&mut cell));
                k += 1;
                continue;
            }
            _ => {}
        }
        cell.push(c);
        k += 1;
    }
    row.push(cell);
    if row.iter().any(|c| !c.trim().is_empty()) || rows.is_empty() {
        rows.push(row);
    }
    rows
}

/// `\begin{pmatrix} a & b \\ c & d \end{pmatrix}` (eine Zeile) → `(a  b; c  d)`.
/// Liefert `None`, wenn das Ende nicht auf derselben Zeile steht oder die
/// Darstellung nicht kürzer als der Quelltext wäre (die Auffüllung braucht das).
fn parse_environment(chars: &[char], start: usize, after_begin: usize) -> Option<(usize, PreviewLine)> {
    let (name, after_name) = group(chars, after_begin)?;
    let name = name.trim().to_string();
    let (open, close, cases) = match name.as_str() {
        "matrix" => ("", "", false),
        "pmatrix" => ("(", ")", false),
        "bmatrix" => ("[", "]", false),
        "Bmatrix" => ("{", "}", false),
        "vmatrix" => ("|", "|", false),
        "Vmatrix" => ("‖", "‖", false),
        "cases" => ("{ ", "", true),
        _ => return None,
    };
    let (body_end, after) = find_environment_end(chars, after_name, &name)?;
    let rows = split_environment_rows(&chars[after_name..body_end]);
    let mut shown = PreviewLine::literal(open);
    for (ri, row) in rows.iter().enumerate() {
        if ri > 0 {
            shown.append_text("; ");
        }
        for (ci, cell) in row.iter().enumerate() {
            if ci > 0 {
                shown.append_text(if cases { ", " } else { "  " });
            }
            shown.append(preview_line(cell.trim()));
        }
    }
    shown.append_text(close);
    (shown.len() <= after - start).then_some((after, shown))
}

fn accent_preview(text: impl Into<String>, render: bool) -> PreviewLine {
    if render {
        PreviewLine::literal(text.into())
    } else {
        PreviewLine::default()
    }
}

/// Textbefehle, die ein einzelnes Zeichen ergeben (`\ss`, `\copyright`, `\glqq` …).
fn text_symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "ss" => "ß",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "o" => "ø",
        "O" => "Ø",
        "aa" => "å",
        "AA" => "Å",
        "l" => "ł",
        "L" => "Ł",
        "i" => "ı",
        "copyright" | "textcopyright" => "©",
        "pounds" | "textsterling" => "£",
        "texteuro" | "euro" => "€",
        "textyen" => "¥",
        "S" => "§",
        "P" => "¶",
        "dag" | "textdagger" => "†",
        "ddag" | "textdaggerdbl" => "‡",
        "textbullet" => "•",
        "textregistered" => "®",
        "texttrademark" => "™",
        "textdegree" => "°",
        "textperthousand" => "‰",
        "textellipsis" => "…",
        "textendash" => "–",
        "textemdash" => "—",
        "glqq" | "quotedblbase" => "„",
        "grqq" | "textquotedblleft" => "“",
        "textquotedblright" => "”",
        "glq" | "quotesinglbase" => "‚",
        "grq" | "textquoteleft" => "‘",
        "textquoteright" => "’",
        "flqq" | "guillemotleft" => "«",
        "frqq" | "guillemotright" => "»",
        "flq" | "guilsinglleft" => "‹",
        "frq" | "guilsinglright" => "›",
        "textasciitilde" => "~",
        "textbackslash" => "\\",
        "textunderscore" => "_",
        "textbar" => "|",
        "textless" => "<",
        "textgreater" => ">",
        _ => return None,
    })
}

/// Buchstabe, auf den sich ein Akzentbefehl bezieht: `e`, `{e}`, `\i`, `{\i}`.
fn accent_base(chars: &[char], mut k: usize, skip_space: bool) -> Option<(char, usize)> {
    if skip_space {
        while chars.get(k) == Some(&' ') {
            k += 1;
        }
    }
    match chars.get(k).copied()? {
        '{' => {
            let (inner, after) = group(chars, k)?;
            let t = inner.trim();
            let base = match t {
                "\\i" => 'i',
                "\\j" => 'j',
                _ => {
                    let mut it = t.chars();
                    let c = it.next()?;
                    if it.next().is_some() || !c.is_ascii_alphabetic() {
                        return None;
                    }
                    c
                }
            };
            Some((base, after))
        }
        '\\' => {
            let (a, b) = (chars.get(k + 1).copied(), chars.get(k + 2).copied());
            match a {
                Some(c @ ('i' | 'j')) if !b.is_some_and(|n| n.is_ascii_alphabetic()) => {
                    Some((c, k + 2))
                }
                _ => None,
            }
        }
        c if c.is_ascii_alphabetic() => Some((c, k + 1)),
        _ => None,
    }
}

/// Akzent + Buchstabe → fertiges Zeichen (`'` + `e` → `é`).
fn compose_accent(mark: char, base: char) -> Option<char> {
    const TABLE: &[(char, &str, &str)] = &[
        ('\'', "aeiouyAEIOUYcnszCNSZlLrR", "áéíóúýÁÉÍÓÚÝćńśźĆŃŚŹĺĹŕŔ"),
        ('`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ('^', "aeiouAEIOUcCgGhHjJsSwWyY", "âêîôûÂÊÎÔÛĉĈĝĜĥĤĵĴŝŜŵŴŷŶ"),
        ('"', "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        ('~', "anoANOiIuU", "ãñõÃÑÕĩĨũŨ"),
        ('=', "aeiouAEIOU", "āēīōūĀĒĪŌŪ"),
        ('.', "zZecCgGI", "żŻėċĊġĠİ"),
        ('c', "cCsStTgGkKlLnNrR", "çÇşŞţŢģĢķĶļĻņŅŗŖ"),
        ('v', "cCsSzZrReEnNdDtT", "čČšŠžŽřŘěĚňŇďĎťŤ"),
        ('u', "aAgGeEiIoOuU", "ăĂğĞĕĔĭĬŏŎŭŬ"),
        ('H', "oOuU", "őŐűŰ"),
        ('k', "aAeEiIuU", "ąĄęĘįĮųŲ"),
        ('r', "aAuU", "åÅůŮ"),
    ];
    let (_, bases, outs) = TABLE.iter().find(|(m, _, _)| *m == mark)?;
    let idx = bases.chars().position(|c| c == base)?;
    outs.chars().nth(idx)
}

/// `\,` `\;` `\ ` `\%` `\{` `\'e` … (Backslash + Nicht-Buchstabe).
fn parse_escape(chars: &[char], i: usize, render: bool) -> Option<(usize, PreviewLine)> {
    let mark = *chars.get(i + 1)?;
    match mark {
        ',' | ';' | ':' | ' ' => Some((i + 2, accent_preview(" ", render))),
        '!' => Some((i + 2, accent_preview("", render))),
        '{' | '}' | '%' | '&' | '$' | '#' | '_' => {
            Some((i + 2, accent_preview(mark.to_string(), render)))
        }
        '|' => Some((i + 2, accent_preview("‖", render))),
        '\'' | '`' | '^' | '"' | '~' | '=' | '.' => {
            let (base, after) = accent_base(chars, i + 2, false)?;
            let composed = compose_accent(mark, base)?;
            Some((after, accent_preview(composed.to_string(), render)))
        }
        _ => None,
    }
}

fn preview_line(line: &str) -> PreviewLine {
    let chars: Vec<char> = line.chars().collect();
    let mut out = PreviewLine::default();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            out.append_text(&chars[i..].iter().collect::<String>());
            break;
        }
        if let Some((after, shown)) = parse_construct(&chars, i, true) {
            out.append_padded(shown, after - i);
            i = after;
            continue;
        }
        if chars[i] == '\\' && i + 1 < chars.len() && !chars[i + 1].is_ascii_alphabetic() {
            out.append_text("\\");
            out.append_text(&chars[i + 1].to_string());
            i += 2;
            continue;
        }
        out.append_text(&chars[i].to_string());
        i += 1;
    }
    out
}

fn grouped_decoration(body: PreviewLine, mark: char) -> PreviewLine {
    if needs_grouping(&body.visible()) {
        let mut decorated = PreviewLine::literal("(");
        decorated.append(body);
        decorated.append_text(")");
        decorated.append_text(&mark.to_string());
        decorated
    } else {
        let mut decorated = body;
        decorated.append_text(&mark.to_string());
        decorated
    }
}

fn needs_grouping(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '+' | '-' | '=' | '/' | ' '))
}

fn group(chars: &[char], start: usize) -> Option<(String, usize)> {
    if chars.get(start) != Some(&'{') {
        return None;
    }
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            // Maskierte Zeichen (`\{`, `\}`, `\\` …) zählen nicht als Klammern.
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((chars[start + 1..i].iter().collect(), i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn script_atom(chars: &[char], start: usize) -> Option<(String, usize)> {
    if let Some(grouped) = group(chars, start) {
        return Some(grouped);
    }
    if chars.get(start) == Some(&'\\') {
        let mut end = start + 1;
        while end < chars.len() && chars[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end > start + 1 {
            return Some((chars[start..end].iter().collect(), end));
        }
    }
    chars.get(start).map(|&c| (c.to_string(), start + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Settings;

    #[test]
    fn sections_cover_text_exactly() {
        let pal = Palette::new(&Settings::default());
        for s in [
            "",
            "\\frac{a}{b} % Kommentar äöü\n$x^2$ und $$y$$ \\% \\é €",
            "\\",
            "$",
            "äöü{}",
            "%",
        ] {
            let job = highlight(s, &pal, FontId::monospace(14.0), 100.0);
            let joined: String = job
                .sections
                .iter()
                .map(|sec| &job.text[sec.byte_range.clone()])
                .collect();
            assert_eq!(job.text, s);
            assert_eq!(joined, s);
        }
    }

    #[test]
    fn square_roots_keep_their_radical_boundaries_visible() {
        let preview = preview_line(r"\sqrt{14}+12").visible();
        let grouped = preview_line(r"\sqrt{14+12}").visible();
        assert!(preview.contains("√(14)+12"), "{preview:?}");
        assert!(grouped.contains("√(14+12)"), "{grouped:?}");
        assert_ne!(preview, grouped);
    }

    #[test]
    fn ambiguous_compositions_keep_their_boundaries_visible() {
        let fraction = preview_line(r"\frac{14}{2}+12").visible();
        let vector = preview_line(r"\vec{a+b}+c").visible();
        assert!(fraction.contains("(14)/(2)+12"), "{fraction:?}");
        assert!(vector.contains("(a+b)⃗+c"), "{vector:?}");
    }

    #[test]
    fn escaped_special_characters_stay_literal() {
        // `\%` startet keinen Kommentar, `\_` keinen Index, `\^{2}` keine Hochzahl.
        let preview = preview_line(r"100\% fertig \_{a} \^{2}");
        let visible = preview.visible();
        assert!(visible.contains("100% fertig"), "{preview:?}");
        assert!(visible.contains("_{a}"), "{preview:?}");
        assert!(visible.contains(r"\^{2}"), "{preview:?}");
        assert!(preview.scripts.is_empty(), "{preview:?}");
    }

    #[test]
    fn nested_preview_constructs_are_reduced_recursively() {
        let fraction = preview_line(r"\frac{\sqrt{x}}{\frac{a}{b}}").visible();
        assert!(fraction.contains("(√(x))/((a)/(b))"), "{fraction:?}");
    }

    #[test]
    fn limit_and_operator_scripts_accept_both_orders() {
        let lim = preview_line(r"\lim_{n \to 0}");
        let sum = preview_line(r"\sum^n_i");
        assert!(lim.visible().contains("limn → 0"), "{lim:?}");
        assert!(sum.visible().contains("Σin"), "{sum:?}");
        assert!(lim
            .scripts
            .iter()
            .any(|span| span.position == ScriptPosition::Subscript));
        assert!(sum
            .scripts
            .iter()
            .any(|span| span.position == ScriptPosition::Superscript));
    }

    #[test]
    fn superscripts_use_normal_characters_and_record_their_visual_style() {
        let preview = preview_line(r"x^{n+1} + y^2");
        assert_eq!(preview.visible(), "xn+1 + y2");
        assert_eq!(
            preview
                .scripts
                .iter()
                .filter(|span| span.position == ScriptPosition::Superscript)
                .count(),
            2
        );

        let pal = Palette::new(&Settings::default());
        let font = FontId::monospace(20.0);
        let job = highlight_preview(r"x^{n+1}", &pal, font.clone(), 300.0, 99);
        let exponent_start = job.text.find('n').unwrap();
        let exponent_section = job
            .sections
            .iter()
            .find(|section| {
                section.byte_range.start <= exponent_start
                    && exponent_start < section.byte_range.end
            })
            .unwrap();
        assert!(exponent_section.format.font_id.size < font.size);
        assert_eq!(exponent_section.format.valign, Align::Min);
    }

    #[test]
    fn preview_search_ranges_cover_compacted_constructs() {
        let text = r"x \sqrt{100} y";
        let start = text.chars().position(|c| c == '1').unwrap();
        let (a, b) = expand_preview_range(text, start, start + 3, 99);
        assert_eq!(
            &text.chars().collect::<Vec<_>>()[a..b],
            &['\\', 's', 'q', 'r', 't', '{', '1', '0', '0', '}']
        );
    }

    #[test]
    fn cursor_inside_active_line_is_never_moved() {
        // Zeile 1 ist aktiv (roh angezeigt): Cursor zwischen den Klammern von \frac{}{}.
        let text = "\\frac{}{}\nx";
        for pos in 0..=text.chars().count() {
            assert_eq!(clamp_preview_cursor(text, pos, 1), pos, "pos {pos}");
        }
    }

    #[test]
    fn cursor_inside_inactive_line_snaps_to_construct_start() {
        // Zeile 2 ist verkürzt dargestellt, Zeile 1 aktiv.
        let text = "a\n\\frac{1}{2}";
        let start = 2; // Beginn von \frac in Zeile 2
        assert_eq!(clamp_preview_cursor(text, start + 4, 1), start);
        assert_eq!(clamp_preview_cursor(text, start, 1), start);
        let end = text.chars().count();
        assert_eq!(clamp_preview_cursor(text, end, 1), end);
    }

    #[test]
    fn uncompacted_commands_and_comments_are_not_clamped() {
        let text = "a\n\\section{Test} % \\frac{1}{2}\n\\sum";
        for pos in 2..text.chars().count() {
            assert_eq!(clamp_preview_cursor(text, pos, 1), pos, "pos {pos}");
        }
    }

    #[test]
    fn superscripts_subscripts_and_delimiters_expand_and_clamp() {
        let text = "a\nx^{200} \\left( y \\right)";
        let sup_start = text.find("^{200}").unwrap();
        let num_start = text.find("200").unwrap();
        assert_eq!(
            expand_preview_range(text, num_start, num_start + 3, 1),
            (sup_start, sup_start + 6)
        );
        assert_eq!(clamp_preview_cursor(text, num_start + 1, 1), sup_start);

        let left_start = text.find(r"\left(").unwrap();
        let paren_pos = left_start + 5;
        assert_eq!(
            expand_preview_range(text, paren_pos, paren_pos + 1, 1),
            (left_start, left_start + 6)
        );
        assert_eq!(clamp_preview_cursor(text, paren_pos, 1), left_start);
    }

    #[test]
    fn escaped_braces_do_not_count_as_group_delimiters() {
        let fraction = preview_line(r"\frac{\{}{x}").visible();
        let root = preview_line(r"\sqrt{\}} y").visible();
        assert!(fraction.contains("({)/(x)"), "{fraction:?}");
        assert!(root.contains("√(}) y"), "{root:?}");
    }

    #[test]
    fn escaped_double_backslash_does_not_affect_following_text() {
        let text = "a\n\\\\frac{1}{2}";
        for pos in 2..text.chars().count() {
            assert_eq!(clamp_preview_cursor(text, pos, 1), pos, "pos {pos}");
        }
    }

    #[test]
    fn single_line_matrices_are_compacted() {
        assert_eq!(
            preview_line(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}").visible(),
            "(1  2; 3  4)"
        );
        assert_eq!(
            preview_line(r"A=\begin{bmatrix}a&b\\c&d\end{bmatrix}").visible(),
            "A=[a  b; c  d]"
        );
        assert_eq!(
            preview_line(r"\begin{vmatrix} a & b \\ c & d \end{vmatrix}").visible(),
            "|a  b; c  d|"
        );
        assert_eq!(
            preview_line(r"\begin{cases} x & x>0 \\ -x & x\leq 0 \end{cases}").visible(),
            "{ x, x>0; -x, x≤ 0"
        );
        // Trailing-Zeilenumbruch erzeugt keine leere Zeile; Brüche und Hochzahlen werden verkürzt
        assert_eq!(
            preview_line(r"\begin{pmatrix} \frac{1}{2} & x^2 \\ 0 & 1 \\ \end{pmatrix}").visible(),
            "((1)/(2)  x2; 0  1)"
        );
    }

    #[test]
    fn nested_and_unfinished_environments() {
        let nested = preview_line(
            r"\begin{pmatrix} \begin{pmatrix}1&2\end{pmatrix} & 3 \\ 4 & 5 \end{pmatrix}",
        )
        .visible();
        assert_eq!(nested, "((1  2)  3; 4  5)");
        // Ende fehlt auf dieser Zeile → unverändert anzeigen
        let open = r"\begin{pmatrix} 1 & 2 \\";
        assert_eq!(preview_line(open).visible(), open);
        // unbekannte Umgebungen bleiben unberührt
        let eq = r"\begin{equation} x \end{equation}";
        assert_eq!(preview_line(eq).visible(), eq);
    }

    #[test]
    fn environment_previews_keep_the_source_length() {
        for src in [
            r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}",
            r"\begin{matrix}a&b&c&d&e&f&g&h&i&j&k&l&m&n&o&p&q&r&s&t&u&v&w&x&y&z&1&2&3&4\end{matrix}",
            r"x \begin{bmatrix} \alpha & \hat{y} \end{bmatrix} + \sqrt{2}",
        ] {
            let line = preview_line(src);
            assert_eq!(line.len(), src.chars().count(), "{src}");
        }
    }

    #[test]
    fn environment_ranges_expand_to_the_whole_construct() {
        let text = "a\n\\begin{pmatrix} 1 & 2 \\end{pmatrix}";
        let start = 2;
        let end = text.chars().count();
        assert_eq!(expand_preview_range(text, start + 20, start + 21, 1), (start, end));
        assert_eq!(clamp_preview_cursor(text, start + 20, 1), start);
    }

    #[test]
    fn accents_and_new_symbols_are_previewed() {
        assert_eq!(preview_line(r"\hat{x}").visible(), "x\u{302}");
        assert_eq!(preview_line(r"\dot{x}+\ddot{y}").visible(), "x\u{307}+y\u{308}");
        assert_eq!(preview_line(r"\mathbf{v}").visible(), "v");
        assert_eq!(preview_line(r"\dfrac{a}{b}").visible(), "(a)/(b)");
        assert_eq!(preview_line(r"a \cdots b \ldots c").visible(), "a ⋯ b … c");
        assert_eq!(preview_line(r"\nabla \psi \rightarrow \Sigma").visible(), "∇ ψ → Σ");
        assert_eq!(preview_line(r"\oint_{C} f").visible(), "∮C f");
        assert_eq!(preview_line(r"\arcsin x").visible(), "arcsin x");
    }

    #[test]
    fn ne_qquad_and_more_symbols_are_previewed() {
        assert_eq!(preview_line(r"a \ne b").visible(), "a ≠ b");
        assert_eq!(preview_line(r"a \le b \ge c").visible(), "a ≤ b ≥ c");
        assert_eq!(preview_line(r"x\qquad y").visible(), "x   y");
        assert_eq!(preview_line(r"x\quad y").visible(), "x  y");
        assert_eq!(preview_line(r"A \mid B \nmid C").visible(), "A | B ∤ C");
        assert_eq!(preview_line(r"\uparrow\downarrow\nearrow").visible(), "↑↓↗");
        assert_eq!(preview_line(r"\therefore \because \checkmark").visible(), "∴ ∵ ✓");
        assert_eq!(preview_line(r"n \pmod{5}").visible(), "n (mod 5)");
        assert_eq!(preview_line(r"a \bmod b").visible(), "a mod b");
        assert_eq!(preview_line(r"\emph{wichtig} \texttt{code}").visible(), "wichtig code");
    }

    #[test]
    fn spacing_and_escaped_characters_are_previewed() {
        assert_eq!(preview_line(r"a\,b\;c\:d\ e").visible(), "a b c d e");
        assert_eq!(preview_line(r"a\!b").visible(), "ab");
        assert_eq!(preview_line(r"50\% \& \$5 \# a\_b").visible(), "50% & $5 # a_b");
        assert_eq!(preview_line(r"\{x \mid x>0\}").visible(), "{x | x>0}");
        // Zeilenumbruch bleibt sichtbar, Kommentar läuft weiter
        assert_eq!(preview_line(r"a \\ b").visible(), r"a \\ b");
        assert_eq!(preview_line(r"x % \ne").visible(), r"x % \ne");
    }

    #[test]
    fn accents_special_letters_and_text_symbols_are_previewed() {
        assert_eq!(preview_line(r"Stra\ss{}e").visible(), "Straße");
        assert_eq!(preview_line(r#"\'e \`e \^o \"a \~n"#).visible(), "é è ô ä ñ");
        assert_eq!(preview_line(r#"\'{e}\"{o}\^{\i}"#).visible(), "éöî");
        assert_eq!(preview_line(r"\'\i").visible(), "í");
        assert_eq!(preview_line(r"Fran\c{c}ois Fran\c cois").visible(), "François François");
        assert_eq!(preview_line(r"\v{s}\v{C}\u{g}\H{o}\k{a}\r{a}").visible(), "šČğőąå");
        assert_eq!(preview_line(r"\O{} \AE{} \o{} \ae{} \oe").visible(), "Ø Æ ø æ œ");
        assert_eq!(preview_line(r"\copyright{} 2024").visible(), "© 2024");
        assert_eq!(preview_line(r"\S 3 \P 4 \dag").visible(), "§3 ¶4 †");
        assert_eq!(preview_line(r"\glqq Hallo\grqq{} \guillemotleft x\guillemotright").visible(), "„Hallo“ «x»");
        assert_eq!(preview_line(r"\texteuro 5, \pounds 3, \textyen 2").visible(), "€5, £3, ¥2");
        // TeX ignoriert Leerzeichen hinter Befehlswörtern, `{}` behält sie
        assert_eq!(preview_line(r"\copyright 2024").visible(), "©2024");
        // unbekannte Kombinationen bleiben unverändert
        assert_eq!(preview_line(r"\'x").visible(), r"\'x");
        assert_eq!(preview_line(r"\'").visible(), r"\'");
    }

    #[test]
    fn dashes_are_previewed_without_touching_tikz_paths() {
        assert_eq!(preview_line(r"a---b").visible(), "a—b");
        assert_eq!(preview_line(r"S. 1--5").visible(), "S. 1–5");
        assert_eq!(preview_line(r"\draw (0,0) -- (1,1);").visible(), r"\draw (0,0) -- (1,1);");
        assert_eq!(preview_line(r"\draw (a)--(b);").visible(), r"\draw (a)--(b);");
        assert_eq!(preview_line(r"x----y").visible(), "x----y");
    }

    #[test]
    fn accent_table_rows_are_consistent() {
        // Jede Zeile der Akzenttabelle muss gleich viele Basen wie Ergebnisse haben.
        for mark in ['\'', '`', '^', '"', '~', '=', '.', 'c', 'v', 'u', 'H', 'k', 'r'] {
            for base in ('a'..='z').chain('A'..='Z') {
                if let Some(c) = compose_accent(mark, base) {
                    assert!(c != base, "{mark}{base}");
                }
            }
        }
        assert_eq!(compose_accent('\'', 'e'), Some('é'));
        assert_eq!(compose_accent('"', 'U'), Some('Ü'));
        assert_eq!(compose_accent('c', 'C'), Some('Ç'));
        assert_eq!(compose_accent('v', 'z'), Some('ž'));
        assert_eq!(compose_accent('\'', 'q'), None);
    }

    #[test]
    fn new_escape_previews_are_cursor_aware() {
        let text = r"a\'eb";
        // der ganze Akzentbefehl `\'e` (Spalten 1..4) ist eine Einheit
        assert_eq!(expand_preview_range(text, 2, 3, 99), (1, 4));
        assert_eq!(clamp_preview_cursor(text, 2, 99), 1);
        // in der aktiven Zeile (roh angezeigt) bleibt der Cursor unangetastet
        assert_eq!(clamp_preview_cursor(text, 2, 1), 2);
        let q = r"x\qquad y";
        assert_eq!(expand_preview_range(q, 3, 4, 99), (1, 7));
        // Länge bleibt erhalten
        for src in [r"\'e", r"\qquad", r"\!", r"\ss{}", r"1--5", r"\c c", r"\pmod{12}"] {
            assert_eq!(preview_line(src).len(), src.chars().count(), "{src}");
        }
    }

    #[test]
    fn alt_wheel_latex_commands_look_like_the_original_characters() {
        // Alles, was das Alt-Kreismenü in LaTeX schreibt, wird in der Vorschau wieder als
        // das ursprüngliche Zeichen gezeigt.
        for page in crate::wheel::SPECIAL_PAGES.iter() {
            for item in &page.items {
                let Some(latex) = crate::wheel::special_latex(item.code) else {
                    continue;
                };
                // `--` wird nur zwischen Buchstaben/Ziffern zum Bis-Strich (TikZ-sicher)
                let source = if latex == "--" {
                    "1--5".to_string()
                } else {
                    format!("({latex})")
                };
                let expected = if latex == "--" {
                    "1–5".to_string()
                } else {
                    format!("({})", item.code)
                };
                assert_eq!(preview_line(&source).visible(), expected, "{} → {latex}", item.code);
            }
        }
    }

}
