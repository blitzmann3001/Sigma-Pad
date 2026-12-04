//! Kreismenüs für LaTeX-Schnipsel und Sonderzeichen.
//! Das erste Wheel erscheint bei Strg, das zweite bei Alt.

use crate::keys::Trigger;
use crate::theme::{alpha, contrast_text, Palette};
use eframe::egui::{
    pos2, vec2, Align2, Area, Color32, Context, Event, FontId, Id, Mesh, Order, Pos2, Rect, Sense,
    Shape, Stroke, Vec2,
};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

/// Platzhalter in Schnipseln: hier landet der Cursor (oder die markierte Auswahl wird eingesetzt).
pub const MARK: char = '‸';

const R0: f32 = 46.0; // Radius der Mitte
const R1: f32 = 128.0; // Außenradius
const N: usize = 8;
const OPEN_DELAY: f64 = 0.28;

pub struct Item {
    pub label: &'static str,
    pub code: &'static str,
}
pub struct Page {
    pub name: &'static str,
    pub items: [Item; N],
}
const fn it(label: &'static str, code: &'static str) -> Item {
    Item { label, code }
}

// Segment 0 liegt oben, danach im Uhrzeigersinn. Hier einfach eigene Schnipsel ergänzen.
pub static PAGES: [Page; 13] = [
    Page {
        name: "Analysis",
        items: [
            it("a/b", r"\frac{‸}{}"),
            it("lim", r"\lim_{‸ \to \infty}"),
            it("Σ", r"\sum_{i=1}^{‸}"),
            it("∫", r"\int_{‸}^{}"),
            it("Π", r"\prod_{i=1}^{‸}"),
            it("√", r"\sqrt{‸}"),
            it("∂", r"\frac{\partial ‸}{\partial x}"),
            it("∞", r"\infty"),
        ],
    },
    Page {
        name: "Algebra",
        items: [
            it("x^n", "^{‸}"),
            it("x_i", "_{‸}"),
            it("( )", r"\left( ‸ \right)"),
            it("|x|", r"\left| ‸ \right|"),
            it("Matrix", r"\begin{pmatrix} ‸ & \\ & \end{pmatrix}"),
            it("(n k)", r"\binom{‸}{}"),
            it("Vektor", r"\vec{‸}"),
            it("Strich", r"\overline{‸}"),
        ],
    },
    Page {
        name: "Matrizen",
        items: [
            it("2×2", r"\begin{pmatrix} ‸ & \\ & \end{pmatrix}"),
            it("3×3", r"\begin{pmatrix} ‸ & & \\ & & \\ & & \end{pmatrix}"),
            it("[ ]", r"\begin{bmatrix} ‸ & \\ & \end{bmatrix}"),
            it("det", r"\begin{vmatrix} ‸ & \\ & \end{vmatrix}"),
            it("Spalte", r"\begin{pmatrix} ‸ \\ \\ \end{pmatrix}"),
            it("cases", r"\begin{cases} ‸ & \text{falls } \\ & \text{sonst} \end{cases}"),
            it("Einheit", r"\begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}"),
            it("A^T", r"^{\top}"),
        ],
    },
    Page {
        name: "Funktionen",
        items: [
            it("sin", r"\sin(‸)"),
            it("cos", r"\cos(‸)"),
            it("tan", r"\tan(‸)"),
            it("ln", r"\ln(‸)"),
            it("log", r"\log_{‸}"),
            it("e^x", r"e^{‸}"),
            it("arctan", r"\arctan(‸)"),
            it("sinh", r"\sinh(‸)"),
        ],
    },
    Page {
        name: "Analysis 2",
        items: [
            it("∫dx", r"\int ‸ \, dx"),
            it("∫a,b", r"\int_{a}^{b} ‸ \, dx"),
            it("∬", r"\iint_{‸} \, dA"),
            it("∮", r"\oint_{‸} \, ds"),
            it("d/dx", r"\frac{d}{dx} ‸"),
            it("∂²", r"\frac{\partial^2 ‸}{\partial x^2}"),
            it("∇", r"\nabla ‸"),
            it("|a,b", r"\left. ‸ \right|_{a}^{b}"),
        ],
    },
    Page {
        name: "Griechisch",
        items: [
            it("α", r"\alpha"),
            it("β", r"\beta"),
            it("γ", r"\gamma"),
            it("δ", r"\delta"),
            it("ε", r"\varepsilon"),
            it("θ", r"\theta"),
            it("λ", r"\lambda"),
            it("μ", r"\mu"),
        ],
    },
    Page {
        name: "Griech. groß",
        items: [
            it("π", r"\pi"),
            it("σ", r"\sigma"),
            it("φ", r"\varphi"),
            it("ω", r"\omega"),
            it("Δ", r"\Delta"),
            it("Γ", r"\Gamma"),
            it("Λ", r"\Lambda"),
            it("Ω", r"\Omega"),
        ],
    },
    Page {
        name: "Relationen",
        items: [
            it("≤", r"\leq"),
            it("≥", r"\geq"),
            it("≠", r"\neq"),
            it("≈", r"\approx"),
            it("to", r"\to"),
            it("=>", r"\Rightarrow"),
            it("<=>", r"\Leftrightarrow"),
            it("in", r"\in"),
        ],
    },
    Page {
        name: "Operatoren",
        items: [
            it("·", r"\cdot"),
            it("×", r"\times"),
            it("±", r"\pm"),
            it("÷", r"\div"),
            it("...", r"\ldots"),
            it("cdots", r"\cdots"),
            it("circ", r"\circ"),
            it("mapsto", r"\mapsto"),
        ],
    },
    Page {
        name: "Mengen",
        items: [
            it("all", r"\forall"),
            it("ex", r"\exists"),
            it("cup", r"\cup"),
            it("cap", r"\cap"),
            it("sub", r"\subseteq"),
            it("R", r"\mathbb{R}"),
            it("empty", r"\emptyset"),
            it("¬", r"\neg"),
        ],
    },
    Page {
        name: "Math-Akzente",
        items: [
            it("hat", r"\hat{‸}"),
            it("bar", r"\bar{‸}"),
            it("tilde", r"\tilde{‸}"),
            it("dot", r"\dot{‸}"),
            it("ddot", r"\ddot{‸}"),
            it("mathbf", r"\mathbf{‸}"),
            it("mathcal", r"\mathcal{‸}"),
            it("text", r"\text{‸}"),
        ],
    },
    Page {
        name: "Umgebung",
        items: [
            it("equation", "\\begin{equation}\n  ‸\n\\end{equation}"),
            it(
                "align",
                "\\begin{align*}\n  ‸ &= \\\\\n  &= \n\\end{align*}",
            ),
            it("itemize", "\\begin{itemize}\n  \\item ‸\n\\end{itemize}"),
            it("enum.", "\\begin{enumerate}\n  \\item ‸\n\\end{enumerate}"),
            it("Satz", "\\begin{theorem}\n  ‸\n\\end{theorem}"),
            it("Beweis", "\\begin{proof}\n  ‸\n\\end{proof}"),
            it("section", r"\section{‸}"),
            it("fett", r"\textbf{‸}"),
        ],
    },
    Page {
        name: "Struktur",
        items: [
            it("subsec", r"\subsection{‸}"),
            it("label", r"\label{‸}"),
            it("ref", r"\ref{‸}"),
            it("kursiv", r"\textit{‸}"),
            it("Tabelle", "\\begin{tabular}{ll}\n  ‸ & \\\\\n  & \\\\\n\\end{tabular}"),
            it("Def.", "\\begin{definition}\n  ‸\n\\end{definition}"),
            it("Lemma", "\\begin{lemma}\n  ‸\n\\end{lemma}"),
            it("cite", r"\cite{‸}"),
        ],
    },
];

/// Sonderzeichen, die auf einer deutschen Tastatur nicht direkt verfügbar sind.
/// Segment 0 liegt oben, danach im Uhrzeigersinn.
pub static SPECIAL_PAGES: [Page; 7] = [
    Page {
        name: "Akzente",
        items: [
            it("é", "é"),
            it("è", "è"),
            it("ê", "ê"),
            it("ë", "ë"),
            it("à", "à"),
            it("â", "â"),
            it("ç", "ç"),
            it("ñ", "ñ"),
        ],
    },
    Page {
        name: "Großbuchstaben",
        items: [
            it("É", "É"),
            it("È", "È"),
            it("Ê", "Ê"),
            it("À", "À"),
            it("Â", "Â"),
            it("Ç", "Ç"),
            it("Ø", "Ø"),
            it("Æ", "Æ"),
        ],
    },
    Page {
        name: "Währung & Mathe",
        items: [
            it("€", "€"),
            it("£", "£"),
            it("¥", "¥"),
            it("©", "©"),
            it("₹", "₹"),
            it("±", "±"),
            it("×", "×"),
            it("÷", "÷"),
        ],
    },
    Page {
        name: "Satzzeichen",
        items: [
            it("…", "…"),
            it("—", "—"),
            it("–", "–"),
            it("«", "«"),
            it("»", "»"),
            it("„", "„"),
            it("“", "“"),
            it("”", "”"),
        ],
    },
    Page {
        name: "Pfeile",
        items: [
            it("←", "←"),
            it("↑", "↑"),
            it("→", "→"),
            it("↓", "↓"),
            it("↔", "↔"),
            it("⇒", "⇒"),
            it("⇔", "⇔"),
            it("↗", "↗"),
        ],
    },
    Page {
        name: "Symbole",
        items: [
            it("★", "★"),
            it("☆", "☆"),
            it("♥", "♥"),
            it("♡", "♡"),
            it("☀", "☀"),
            it("☕", "☕"),
            it("✓", "✓"),
            it("⚠", "⚠"),
        ],
    },
    Page {
        name: "Emoji",
        items: [
            it("😀", "😀"),
            it("😃", "😃"),
            it("😄", "😄"),
            it("😉", "😉"),
            it("😊", "😊"),
            it("😎", "😎"),
            it("😍", "😍"),
            it("☂", "☂"),
        ],
    },
];

/// LaTeX-Schreibweise eines Zeichens aus dem Alt-Kreismenü (`±` → `\pm`).
/// Zeichen ohne Standard-Befehl (Emoji, `₹`, `☀` …) liefern `None` und bleiben Zeichen.
pub fn special_latex(code: &str) -> Option<&'static str> {
    Some(match code {
        // Akzente und Großbuchstaben
        "é" => r"\'e",
        "è" => r"\`e",
        "ê" => r"\^e",
        "ë" => r#"\"e"#,
        "à" => r"\`a",
        "â" => r"\^a",
        "ç" => r"\c{c}",
        "ñ" => r"\~n",
        "É" => r"\'E",
        "È" => r"\`E",
        "Ê" => r"\^E",
        "À" => r"\`A",
        "Â" => r"\^A",
        "Ç" => r"\c{C}",
        "Ø" => r"\O",
        "Æ" => r"\AE",
        // Währung & Mathe
        "€" => r"\texteuro",
        "£" => r"\pounds",
        "¥" => r"\textyen",
        "©" => r"\copyright",
        "±" => r"\pm",
        "×" => r"\times",
        "÷" => r"\div",
        // Satzzeichen
        "…" => r"\ldots",
        "—" => "---",
        "–" => "--",
        "«" => r"\guillemotleft",
        "»" => r"\guillemotright",
        "„" => r"\glqq",
        "“" => r"\grqq",
        "”" => r"\textquotedblright",
        // Pfeile
        "←" => r"\leftarrow",
        "↑" => r"\uparrow",
        "→" => r"\to",
        "↓" => r"\downarrow",
        "↔" => r"\leftrightarrow",
        "⇒" => r"\Rightarrow",
        "⇔" => r"\Leftrightarrow",
        "↗" => r"\nearrow",
        // Symbole (amssymb)
        "★" => r"\bigstar",
        "♥" => r"\varheartsuit",
        "♡" => r"\heartsuit",
        "✓" => r"\checkmark",
        _ => return None,
    })
}

/// Ist das Zeichen ein Buchstabe (é, ç, Ø …) und kein Symbol (±, →, …)?
pub fn is_letter_code(code: &str) -> bool {
    code.chars().next().is_some_and(char::is_alphabetic)
}

/// Text, der beim Auswählen im Alt-Kreismenü eingefügt wird.
/// `symbols_latex`: Symbole/Satzzeichen als Befehl (`\\pm`), `letters_latex`: Buchstaben als Befehl (`\\^e`).
pub fn special_insert_code(
    code: &'static str,
    symbols_latex: bool,
    letters_latex: bool,
) -> &'static str {
    let latex = if is_letter_code(code) {
        letters_latex
    } else {
        symbols_latex
    };
    if latex {
        special_latex(code).unwrap_or(code)
    } else {
        code
    }
}

/// Welches Segment liegt unter dem Zeiger? (Auch weit außerhalb des Rings, damit "Wischen" klappt.)
fn hit(c: Pos2, pos: Option<Pos2>) -> Option<usize> {
    let d = pos? - c;
    let dist = d.length();
    if !(R0..=R1 * 1.8).contains(&dist) {
        return None;
    }
    let step = TAU / N as f32;
    let theta = d.x.atan2(-d.y); // Winkel von oben, im Uhrzeigersinn
    Some((((theta + step / 2.0).rem_euclid(TAU)) / step) as usize % N)
}

pub struct Wheel {
    pub open: bool,
    blocked: bool,
    since: Option<f64>,
    center: Pos2,
    page: usize,
    last_switch: f64,
    /// Gehaltene Taste, die das Rad öffnet (einstellbar)
    pub trigger: Trigger,
    /// Haltezeit in Sekunden, bevor das Rad erscheint (einstellbar)
    pub delay: f64,
}

impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            open: false,
            blocked: false,
            since: None,
            center: Pos2::ZERO,
            page: 0,
            last_switch: 0.0,
            trigger: Trigger::Ctrl,
            delay: OPEN_DELAY,
        }
    }
}

impl Wheel {
    pub fn cancel(&mut self) {
        self.open = false;
        self.blocked = true;
        self.since = None;
    }

    /// Einmal pro Frame aufrufen, bevor Shortcuts verarbeitet werden.
    /// Liefert ein Schnipsel, wenn Strg über einem Segment losgelassen wurde.
    pub fn update(
        &mut self,
        ctx: &Context,
        at_mouse: bool,
        caret: Option<Pos2>,
    ) -> Option<&'static str> {
        let (ctrl, alt, t, key, press, scroll_y, hover) = ctx.input_mut(|i| {
            let scroll_y = if i.raw_scroll_delta.y.abs() > 0.0 {
                i.raw_scroll_delta.y
            } else {
                (i.zoom_delta() - 1.0) * 100.0
            };
            // `ctrl` = Auslöser gehalten, `alt` = eine störende andere Taste (z. B. AltGr)
            let (ctrl, alt) = self.trigger.state(&i.modifiers);
            if self.open && ctrl && !alt && !self.blocked {
                i.raw_scroll_delta = Vec2::ZERO;
                i.smooth_scroll_delta = Vec2::ZERO;
            }
            (
                ctrl,
                alt,
                i.time,
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key { pressed: true, .. }
                            | Event::Copy
                            | Event::Cut
                            | Event::Paste(_)
                    )
                }),
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::PointerButton { pressed: true, .. })),
                scroll_y,
                i.pointer.hover_pos(),
            )
        });

        if !ctrl {
            let picked = if self.open && !alt {
                hit(self.center, hover).map(|k| PAGES[self.page].items[k].code)
            } else {
                None
            };
            self.open = false;
            self.blocked = false;
            self.since = None;
            return picked;
        }

        // Strg+S, Strg+C, AltGr/Strg+Alt … sollen das Rad abbrechen bzw. nicht öffnen.
        if alt || key || (press && !self.open) {
            self.blocked = true;
        }
        if self.blocked {
            self.open = false;
            return None;
        }

        let since = *self.since.get_or_insert(t);
        if !self.open {
            if t - since >= self.delay {
                let s = ctx.screen_rect();
                let raw = (if at_mouse { hover } else { caret })
                    .or(hover)
                    .unwrap_or_else(|| s.center());
                let m = R1 + 50.0;
                self.center = pos2(
                    raw.x.clamp(s.left() + m, (s.right() - m).max(s.left() + m)),
                    raw.y.clamp(s.top() + m, (s.bottom() - m).max(s.top() + m)),
                );
                self.open = true;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        } else if scroll_y.abs() > 0.0 && t - self.last_switch > 0.15 {
            let n = PAGES.len();
            self.page = if scroll_y < 0.0 {
                (self.page + 1) % n
            } else {
                (self.page + n - 1) % n
            };
            self.last_switch = t;
        }
        None
    }

    /// Zeichnet das Rad. Liefert ein Schnipsel, wenn ein Segment angeklickt wurde.
    pub fn show(&mut self, ctx: &Context, pal: &Palette) -> Option<&'static str> {
        if !self.open {
            return None;
        }
        let c = self.center;
        let page = &PAGES[self.page];
        let pos = ctx.input(|i| i.pointer.hover_pos());
        let hover = hit(c, pos);
        let hub = pos.is_some_and(|p| (p - c).length() < R0);
        let mut clicked = false;

        Area::new(Id::new("latex_wheel"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                // Unsichtbare Fläche über dem ganzen Fenster: Klicks erreichen den Editor nicht.
                let resp = ui.allocate_rect(ctx.screen_rect(), Sense::click());
                clicked = resp.clicked();
                let p = ui.painter();

                p.circle_filled(c + vec2(0.0, 5.0), R1 + 14.0, Color32::from_black_alpha(45));
                p.circle_filled(c, R1 + 10.0, alpha(pal.panel, 238));
                p.circle_stroke(c, R1 + 10.0, Stroke::new(1.0_f32, pal.border));

                let step = TAU / N as f32;
                for (i, item) in page.items.iter().enumerate() {
                    let mid = i as f32 * step - FRAC_PI_2;
                    let hov = hover == Some(i);
                    let (a0, a1) = (mid - step / 2.0 + 0.035, mid + step / 2.0 - 0.035);
                    let outer = if hov { R1 + 8.0 } else { R1 };
                    let fill = if hov { pal.accent } else { pal.hover };
                    p.add(sector(c, R0 + 4.0, outer, a0, a1, fill));

                    let n = item.label.chars().count();
                    let size = match n {
                        0..=1 => 22.0,
                        2..=3 => 16.0,
                        4..=5 => 13.5,
                        _ => 12.0,
                    };
                    let col = if hov {
                        contrast_text(pal.accent)
                    } else {
                        pal.text
                    };
                    let at = c + Vec2::angled(mid) * ((R0 + R1) / 2.0 + 2.0);
                    p.text(
                        at,
                        Align2::CENTER_CENTER,
                        item.label,
                        FontId::proportional(size),
                        col,
                    );
                }

                // Mitte: Seitenname + Position
                p.circle_filled(c, R0, pal.bg);
                let ring = if hub { pal.accent } else { pal.border };
                p.circle_stroke(
                    c,
                    R0,
                    Stroke::new(if hub { 2.0_f32 } else { 1.0_f32 }, ring),
                );
                p.text(
                    c + vec2(0.0, -7.0),
                    Align2::CENTER_CENTER,
                    page.name,
                    FontId::proportional(12.0),
                    pal.text,
                );
                p.text(
                    c + vec2(0.0, 9.0),
                    Align2::CENTER_CENTER,
                    format!("{}/{}", self.page + 1, PAGES.len()),
                    FontId::proportional(11.0),
                    pal.muted,
                );

                // LaTeX-Code des markierten Segments bzw. Hinweis
                let below = c + vec2(0.0, R1 + 34.0);
                if let Some(k) = hover {
                    let mut code = page.items[k].code.replace(MARK, "").replace('\n', " ");
                    if code.chars().count() > 44 {
                        code = format!("{}…", code.chars().take(43).collect::<String>());
                    }
                    let font = FontId::monospace(13.0);
                    let w = p
                        .layout_no_wrap(code.clone(), font.clone(), pal.text)
                        .size()
                        .x;
                    let r = Rect::from_center_size(below, vec2(w + 20.0, 26.0));
                    p.rect_filled(r, 8.0, pal.panel);
                    p.rect_stroke(r, 8.0, Stroke::new(1.0_f32, pal.border));
                    p.text(r.center(), Align2::CENTER_CENTER, code, font, pal.text);
                } else {
                    p.text(
                        below,
                        Align2::CENTER_CENTER,
                        "Strg loslassen oder klicken · Mitte/Scrollen: Seite",
                        FontId::proportional(12.0),
                        pal.muted,
                    );
                }
            });

        if clicked {
            if hub {
                self.page = (self.page + 1) % PAGES.len();
                return None;
            }
            self.open = false;
            self.blocked = true; // bis Strg losgelassen wird nicht neu öffnen
            return hover.map(|k| page.items[k].code);
        }
        None
    }
}

/// Zweites Wheel für Sonderzeichen und Emoji. AltGr (Strg+Alt) wird in `update`
/// ausgeschlossen, damit es auf deutschen Tastaturen nicht versehentlich öffnet.
pub struct SpecialWheel {
    pub open: bool,
    blocked: bool,
    since: Option<f64>,
    center: Pos2,
    page: usize,
    last_switch: f64,
    /// Gehaltene Taste, die das Rad öffnet (einstellbar)
    pub trigger: Trigger,
    /// Haltezeit in Sekunden, bevor das Rad erscheint (einstellbar)
    pub delay: f64,
}

impl Default for SpecialWheel {
    fn default() -> Self {
        SpecialWheel {
            open: false,
            blocked: false,
            since: None,
            center: Pos2::ZERO,
            page: 0,
            last_switch: 0.0,
            trigger: Trigger::Alt,
            delay: OPEN_DELAY,
        }
    }
}

impl SpecialWheel {
    pub fn cancel(&mut self) {
        self.open = false;
        self.blocked = true;
        self.since = None;
    }

    /// Einmal pro Frame aufrufen, bevor das Wheel gezeichnet wird.
    pub fn update(
        &mut self,
        ctx: &Context,
        at_mouse: bool,
        caret: Option<Pos2>,
    ) -> Option<&'static str> {
        let (alt, ctrl, t, key, press, scroll_y, hover) = ctx.input_mut(|i| {
            let scroll_y = if i.raw_scroll_delta.y.abs() > 0.0 {
                i.raw_scroll_delta.y
            } else {
                (i.zoom_delta() - 1.0) * 100.0
            };
            // `alt` = Auslöser gehalten, `ctrl` = eine störende andere Taste
            let (alt, ctrl) = self.trigger.state(&i.modifiers);
            if self.open && alt && !ctrl && !self.blocked {
                i.raw_scroll_delta = Vec2::ZERO;
                i.smooth_scroll_delta = Vec2::ZERO;
            }
            (
                alt,
                ctrl,
                i.time,
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key { pressed: true, .. }
                            | Event::Copy
                            | Event::Cut
                            | Event::Paste(_)
                    )
                }),
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::PointerButton { pressed: true, .. })),
                scroll_y,
                i.pointer.hover_pos(),
            )
        });

        if !alt {
            let picked = if self.open && !ctrl {
                hit(self.center, hover).map(|k| SPECIAL_PAGES[self.page].items[k].code)
            } else {
                None
            };
            self.open = false;
            self.blocked = false;
            self.since = None;
            return picked;
        }

        if ctrl || key || (press && !self.open) {
            self.blocked = true;
        }
        if self.blocked {
            self.open = false;
            return None;
        }

        let since = *self.since.get_or_insert(t);
        if !self.open {
            if t - since >= self.delay {
                let s = ctx.screen_rect();
                let raw = (if at_mouse { hover } else { caret })
                    .or(hover)
                    .unwrap_or_else(|| s.center());
                let m = R1 + 50.0;
                self.center = pos2(
                    raw.x.clamp(s.left() + m, (s.right() - m).max(s.left() + m)),
                    raw.y.clamp(s.top() + m, (s.bottom() - m).max(s.top() + m)),
                );
                self.open = true;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        } else if scroll_y.abs() > 0.0 && t - self.last_switch > 0.15 {
            let n = SPECIAL_PAGES.len();
            self.page = if scroll_y < 0.0 {
                (self.page + 1) % n
            } else {
                (self.page + n - 1) % n
            };
            self.last_switch = t;
        }
        None
    }

    /// Zeichnet das Sonderzeichen-Wheel.
    pub fn show(&mut self, ctx: &Context, pal: &Palette) -> Option<&'static str> {
        if !self.open {
            return None;
        }
        let c = self.center;
        let page = &SPECIAL_PAGES[self.page];
        let pos = ctx.input(|i| i.pointer.hover_pos());
        let hover = hit(c, pos);
        let hub = pos.is_some_and(|p| (p - c).length() < R0);
        let mut clicked = false;

        Area::new(Id::new("special_wheel"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(ctx.screen_rect(), Sense::click());
                clicked = resp.clicked();
                let p = ui.painter();

                p.circle_filled(c + vec2(0.0, 5.0), R1 + 14.0, Color32::from_black_alpha(45));
                p.circle_filled(c, R1 + 10.0, alpha(pal.panel, 238));
                p.circle_stroke(c, R1 + 10.0, Stroke::new(1.0_f32, pal.border));

                let step = TAU / N as f32;
                for (i, item) in page.items.iter().enumerate() {
                    let mid = i as f32 * step - FRAC_PI_2;
                    let hov = hover == Some(i);
                    let (a0, a1) = (mid - step / 2.0 + 0.035, mid + step / 2.0 - 0.035);
                    let outer = if hov { R1 + 8.0 } else { R1 };
                    let fill = if hov { pal.accent } else { pal.hover };
                    p.add(sector(c, R0 + 4.0, outer, a0, a1, fill));

                    let n = item.label.chars().count();
                    let size = match n {
                        0..=1 => 22.0,
                        2..=3 => 16.0,
                        4..=5 => 13.5,
                        _ => 12.0,
                    };
                    let col = if hov {
                        contrast_text(pal.accent)
                    } else {
                        pal.text
                    };
                    let at = c + Vec2::angled(mid) * ((R0 + R1) / 2.0 + 2.0);
                    p.text(
                        at,
                        Align2::CENTER_CENTER,
                        item.label,
                        FontId::proportional(size),
                        col,
                    );
                }

                p.circle_filled(c, R0, pal.bg);
                let ring = if hub { pal.accent } else { pal.border };
                p.circle_stroke(
                    c,
                    R0,
                    Stroke::new(if hub { 2.0_f32 } else { 1.0_f32 }, ring),
                );
                p.text(
                    c + vec2(0.0, -7.0),
                    Align2::CENTER_CENTER,
                    page.name,
                    FontId::proportional(12.0),
                    pal.text,
                );
                p.text(
                    c + vec2(0.0, 9.0),
                    Align2::CENTER_CENTER,
                    format!("{}/{}", self.page + 1, SPECIAL_PAGES.len()),
                    FontId::proportional(11.0),
                    pal.muted,
                );

                let below = c + vec2(0.0, R1 + 34.0);
                if let Some(k) = hover {
                    let code = page.items[k].code;
                    let font = FontId::proportional(16.0);
                    let w = p
                        .layout_no_wrap(code.to_owned(), font.clone(), pal.text)
                        .size()
                        .x;
                    let r = Rect::from_center_size(below, vec2(w + 20.0, 26.0));
                    p.rect_filled(r, 8.0, pal.panel);
                    p.rect_stroke(r, 8.0, Stroke::new(1.0_f32, pal.border));
                    p.text(r.center(), Align2::CENTER_CENTER, code, font, pal.text);
                } else {
                    p.text(
                        below,
                        Align2::CENTER_CENTER,
                        "Alt loslassen oder klicken · Mitte/Scrollen: Seite",
                        FontId::proportional(12.0),
                        pal.muted,
                    );
                }
            });

        if clicked {
            if hub {
                self.page = (self.page + 1) % SPECIAL_PAGES.len();
                return None;
            }
            self.open = false;
            self.blocked = true;
            return hover.map(|k| page.items[k].code);
        }
        None
    }
}

/// Ringsegment als Mesh (egui hat keine Bogen-Füllung für konkave Formen).
fn sector(c: Pos2, r0: f32, r1: f32, a0: f32, a1: f32, col: Color32) -> Shape {
    let mut m = Mesh::default();
    let seg = 14u32;
    for k in 0..=seg {
        let a = a0 + (a1 - a0) * k as f32 / seg as f32;
        let d = Vec2::angled(a);
        m.colored_vertex(c + d * r0, col);
        m.colored_vertex(c + d * r1, col);
        if k > 0 {
            let b = k * 2;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b + 1, b);
        }
    }
    Shape::Mesh(m)

}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Modifiers, RawInput};

    fn page(name: &str) -> &'static Page {
        PAGES
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("Seite {name} fehlt"))
    }

    #[test]
    fn latex_pages_are_well_formed() {
        let mut names: Vec<&str> = PAGES.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PAGES.len(), "Seitennamen müssen eindeutig sein");
        for p in PAGES.iter() {
            assert!(p.name.chars().count() <= 12, "{} ist zu lang für die Mitte", p.name);
            for item in &p.items {
                assert!(!item.label.is_empty() && !item.code.is_empty());
                assert!(item.label.chars().count() <= 8, "{}", item.label);
                assert!(item.code.matches(MARK).count() <= 1, "{}", item.code);
                for env in ["pmatrix", "bmatrix", "vmatrix", "cases", "tabular", "definition", "lemma"] {
                    assert_eq!(
                        item.code.matches(&format!("\\begin{{{env}}}")).count(),
                        item.code.matches(&format!("\\end{{{env}}}")).count(),
                        "{}",
                        item.code
                    );
                }
            }
        }
    }

    #[test]
    fn matrix_page_offers_the_common_matrix_shapes() {
        let m = page("Matrizen");
        let codes: Vec<&str> = m.items.iter().map(|i| i.code).collect();
        assert!(codes.iter().any(|c| c.contains("pmatrix") && c.matches("\\\\").count() == 1));
        assert!(codes.iter().any(|c| c.contains("pmatrix") && c.matches("\\\\").count() == 2));
        assert!(codes.iter().any(|c| c.contains("bmatrix")));
        assert!(codes.iter().any(|c| c.contains("vmatrix")));
        assert!(codes.iter().any(|c| c.contains("cases")));
    }

    #[test]
    fn segments_follow_direction() {
        let c = pos2(300.0, 300.0);
        assert_eq!(hit(c, Some(c + vec2(0.0, -80.0))), Some(0)); // oben
        assert_eq!(hit(c, Some(c + vec2(80.0, 0.0))), Some(2)); // rechts
        assert_eq!(hit(c, Some(c + vec2(0.0, 80.0))), Some(4)); // unten
        assert_eq!(hit(c, Some(c + vec2(-80.0, 0.0))), Some(6)); // links
        assert_eq!(hit(c, Some(c + vec2(-1.0, -80.0))), Some(0)); // knapp links von oben
        assert_eq!(hit(c, Some(c + vec2(10.0, 10.0))), None); // Mitte
        assert_eq!(hit(c, Some(c + vec2(500.0, 0.0))), None); // zu weit weg
    }

    #[test]
    fn symbol_labels_have_glyph_safe_fallbacks() {
        let relations = page("Relationen");
        assert_eq!(relations.items[4].label, "to");
        assert_eq!(relations.items[4].code, r"\to");
        let sets = page("Mengen");
        assert_eq!(sets.items[3].label, "cap");
        assert_eq!(sets.items[3].code, r"\cap");
        assert_eq!(sets.items[6].label, "empty");
        assert_eq!(sets.items[6].code, r"\emptyset");
    }

    #[test]
    fn pi_uses_the_greek_pi_character() {
        let capital = page("Griech. groß");
        assert_eq!(capital.items[0].label, "π");
        assert_eq!(capital.items[0].code, r"\pi");
    }

    #[test]
    fn special_wheel_contains_requested_characters_and_emoji() {
        assert_eq!(SPECIAL_PAGES[0].items[0].code, "é");
        assert_eq!(SPECIAL_PAGES[1].items[6].code, "Ø");
        assert_eq!(SPECIAL_PAGES[6].items[0].code, "😀");
    }

    #[test]
    fn special_wheel_excludes_glyphs_without_a_reliable_fallback() {
        let codes: Vec<&str> = SPECIAL_PAGES
            .iter()
            .flat_map(|page| page.items.iter().map(|item| item.code))
            .collect();
        assert!(!codes.contains(&"₿"));
        assert!(!codes.contains(&"🤔"));
    }

    #[test]
    fn pressing_second_modifier_cancels_open_wheels_without_inserting() {
        let ctx = Context::default();
        let mut wheel = Wheel::default();
        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        for t in [0.0, 0.35] {
            let _ = ctx.run(
                RawInput {
                    time: Some(t),
                    modifiers: ctrl,
                    ..Default::default()
                },
                |ctx| {
                    assert!(wheel.update(ctx, true, Some(pos2(300.0, 300.0))).is_none());
                },
            );
        }
        assert!(wheel.open);

        let _ = ctx.run(
            RawInput {
                time: Some(0.40),
                modifiers: Modifiers { alt: true, ..ctrl },
                ..Default::default()
            },
            |ctx| {
                assert!(wheel.update(ctx, true, Some(pos2(300.0, 300.0))).is_none());
            },
        );
        assert!(!wheel.open);

        let _ = ctx.run(
            RawInput {
                time: Some(0.45),
                modifiers: Modifiers::NONE,
                ..Default::default()
            },
            |ctx| {
                assert!(wheel.update(ctx, true, Some(pos2(300.0, 300.0))).is_none());
            },
        );
    }

    #[test]
    fn special_wheel_consumes_scroll_delta_when_open() {
        let ctx = Context::default();
        let mut sw = SpecialWheel::default();
        let alt = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        for t in [0.0, 0.35] {
            let _ = ctx.run(
                RawInput {
                    time: Some(t),
                    modifiers: alt,
                    ..Default::default()
                },
                |ctx| {
                    sw.update(ctx, true, Some(pos2(300.0, 300.0)));
                },
            );
        }
        assert!(sw.open);

        let _ = ctx.run(
            RawInput {
                time: Some(0.55),
                modifiers: alt,
                ..Default::default()
            },
            |ctx| {
                ctx.input_mut(|i| {
                    i.raw_scroll_delta = vec2(0.0, -40.0);
                    i.smooth_scroll_delta = vec2(0.0, -40.0);
                });
                sw.update(ctx, true, Some(pos2(300.0, 300.0)));
                ctx.input(|i| {
                    assert_eq!(i.raw_scroll_delta, Vec2::ZERO);
                    assert_eq!(i.smooth_scroll_delta, Vec2::ZERO);
                });
            },
        );
        assert_eq!(sw.page, 1);
    }

    #[test]
    fn special_wheel_has_latex_forms_for_math_and_punctuation() {
        assert_eq!(special_latex("±"), Some(r"\pm"));
        assert_eq!(special_latex("×"), Some(r"\times"));
        assert_eq!(special_latex("→"), Some(r"\to"));
        assert_eq!(special_latex("é"), Some(r"\'e"));
        assert_eq!(special_latex("ç"), Some(r"\c{c}"));
        assert_eq!(special_latex("Ø"), Some(r"\O"));
        assert_eq!(special_latex("—"), Some("---"));
        assert_eq!(special_latex("😀"), None);
        assert_eq!(special_latex("₹"), None);
        // in Klartext-Dokumenten bleibt es das Zeichen
        assert_eq!(special_insert_code("±", false, false), "±");
        assert_eq!(special_insert_code("±", true, false), r"\pm");
        assert_eq!(special_insert_code("😀", true, true), "😀");
    }

    #[test]
    fn special_latex_forms_are_plain_ascii_commands() {
        for page in SPECIAL_PAGES.iter() {
            for item in &page.items {
                if let Some(l) = special_latex(item.code) {
                    assert!(l.is_ascii(), "{l}");
                    assert!(!l.is_empty());
                    assert!(
                        l.starts_with('\\') || l.starts_with("--"),
                        "{} → {l}",
                        item.code
                    );
                }
            }
        }
    }

    #[test]
    fn letters_and_symbols_are_switched_independently() {
        // Standard: Symbole als LaTeX, Buchstaben als Buchstabe
        assert_eq!(special_insert_code("ê", true, false), "ê");
        assert_eq!(special_insert_code("±", true, false), r"\pm");
        // Buchstaben als LaTeX, Symbole als Zeichen
        assert_eq!(special_insert_code("ê", false, true), r"\^e");
        assert_eq!(special_insert_code("±", false, true), "±");
        assert_eq!(special_insert_code("Ç", false, true), r"\c{C}");
        // beide an / beide aus
        assert_eq!(special_insert_code("é", true, true), r"\'e");
        assert_eq!(special_insert_code("é", false, false), "é");
        // Zeichen ohne LaTeX-Befehl bleiben in jedem Fall Zeichen
        assert_eq!(special_insert_code("₹", true, true), "₹");
        assert!(is_letter_code("ê") && is_letter_code("Ø"));
        assert!(!is_letter_code("±") && !is_letter_code("→") && !is_letter_code("😀"));
    }

    #[test]
    fn every_accent_letter_in_the_alt_wheel_counts_as_a_letter() {
        for page in SPECIAL_PAGES.iter().filter(|p| p.name == "Akzente" || p.name == "Großbuchstaben") {
            for item in &page.items {
                assert!(is_letter_code(item.code), "{}", item.code);
            }
        }
        // Währung, Pfeile und Satzzeichen sind keine Buchstaben
        for page in SPECIAL_PAGES.iter().filter(|p| matches!(p.name, "Währung & Mathe" | "Pfeile" | "Satzzeichen")) {
            for item in &page.items {
                assert!(!is_letter_code(item.code), "{}", item.code);
            }
        }
    }

    fn hold(ctx: &Context, t: f64, m: Modifiers, mut f: impl FnMut(&Context)) {
        let _ = ctx.run(
            RawInput {
                time: Some(t),
                modifiers: m,
                ..Default::default()
            },
            |ctx| f(ctx),
        );
    }

    #[test]
    fn latex_wheel_trigger_key_and_delay_are_configurable() {
        let ctx = Context::default();
        let mut wheel = Wheel::default();
        wheel.trigger = Trigger::Shift;
        wheel.delay = 0.5;
        let shift = Modifiers {
            shift: true,
            ..Modifiers::NONE
        };
        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        let at = pos2(300.0, 300.0);
        // Strg ist nicht mehr der Auslöser
        for t in [0.0, 0.7, 1.4] {
            hold(&ctx, t, ctrl, |c| {
                wheel.update(c, true, Some(at));
            });
        }
        assert!(!wheel.open);
        // Umschalt öffnet erst nach der eingestellten Haltezeit von 0,5 s
        for t in [2.0, 2.3] {
            hold(&ctx, t, shift, |c| {
                wheel.update(c, true, Some(at));
            });
        }
        assert!(!wheel.open, "nach 0,3 s noch zu früh");
        hold(&ctx, 2.6, shift, |c| {
            wheel.update(c, true, Some(at));
        });
        assert!(wheel.open);
    }

    #[test]
    fn special_wheel_trigger_is_configurable_and_defaults_stay_the_same() {
        let defaults = (Wheel::default(), SpecialWheel::default());
        assert_eq!(defaults.0.trigger, Trigger::Ctrl);
        assert_eq!(defaults.1.trigger, Trigger::Alt);
        assert!((defaults.1.delay - OPEN_DELAY).abs() < 1e-9);

        let ctx = Context::default();
        let mut wheel = SpecialWheel::default();
        wheel.trigger = Trigger::Ctrl;
        let alt = Modifiers {
            alt: true,
            ..Modifiers::NONE
        };
        let ctrl = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        let at = pos2(300.0, 300.0);
        for t in [0.0, 0.5] {
            hold(&ctx, t, alt, |c| {
                wheel.update(c, true, Some(at));
            });
        }
        assert!(!wheel.open, "Alt öffnet das Sonderzeichen-Menü nicht mehr");
        for t in [1.0, 1.5] {
            hold(&ctx, t, ctrl, |c| {
                wheel.update(c, true, Some(at));
            });
        }
        assert!(wheel.open);
    }
}
