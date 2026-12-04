# Sigma-Pad 2.0

Sigma-Pad ist ein minimalistischer LaTeX-Texteditor in Rust mit Tabs, Syntaxvorschau, lokalem Rechner und konfigurierbaren Kreismenüs.

## Funktionen

- Mehrere Dokumente in Tabs mit **Neu**, **Öffnen**, **Speichern** und **Speichern unter**
- LaTeX-Syntaxhervorhebung und kompakte Vorschau für mathematische Konstrukte
- LaTeX-Kreismenü mit Schnipseln für Matrizen, Funktionen, Integrale, Akzente und weitere Strukturen
- Platzhalter in Schnipseln und Seitenwechsel über die Mitte oder per Scrollen
- Sonderzeichen-Kreismenü für internationale Buchstaben, Pfeile, mathematische Zeichen, Symbole und Emoji
- Rechner für Rechnungen, Gleichungen, Funktionen, Ableitungen und Grenzwerte
- Der Rechner arbeitet lokal und kann Definitionen aus dem aktuellen Dokument verwenden
- Suchen und Ersetzen mit Hervorhebung aller Treffer
- Rückgängig und Wiederholen mit begrenzter Historie
- Hell- und Dunkelmodus
- Frei wählbare Akzentfarbe
- Einstellbare Schriftgröße, Zeilennummern, Zeilenumbruch und Hervorhebung der aktuellen Zeile
- Automatische Session-Snapshots zur Wiederherstellung geöffneter Dokumente
- Export als BAT, TXT, RTF, Markdown und TEX
- Drag-and-drop zum Öffnen von Dateien
- Konfigurierbare Tastenkürzel für Rechner, Suchen/Ersetzen und Einstellungen
- Einstellbare Dateiformate im Menü „Datei → Als … speichern“
- Einstellbare Auslöser und Haltezeit für die Kreismenüs
- Fenster können auf Wunsch durch einen Klick außerhalb geschlossen werden

## Einstellungen

Das Menü **Einstellungen** öffnet direkt das vollständige Einstellungsfenster. Dort stehen folgende Bereiche zur Verfügung:

- **Darstellung:** Hell- oder Dunkelmodus, Akzentfarbe und Tab-Leiste
- **Editor:** Zeilennummern, Zeilenumbruch, Zeilenhervorhebung und Schriftgröße
- **Kreismenüs:** Aktivierung, Position, Auslöser, Haltezeit sowie LaTeX-Ausgabe für Sonderzeichen
- **Rechner:** Dezimalkomma und weitere Rechneroptionen
- **Speichern:** Dateiformate hinzufügen, entfernen, sortieren und zurücksetzen
- **Tastenkürzel:** Tastenkombinationen anzeigen, ändern und zurücksetzen

Änderungen an den Einstellungen gelten sofort und werden gespeichert.

## Starten

Voraussetzungen:

- Rust 1.88 oder neuer
- Unter Linux eine übliche Fenster-/Grafikumgebung mit X11 oder Wayland

Projekt im Entwicklungsmodus starten:

```text
cargo run
```

Optimierten Release-Build starten:

```text
cargo run --release
```

Eine Datei direkt beim Start öffnen:

```text
cargo run --release -- dokument.tex
```

Unter Windows wird das App-Icon beim Build automatisch in die `.exe` eingebettet.

## Bedienung

| Aktion | Kürzel |
|---|---|
| Neues Dokument / Öffnen / Speichern | Strg+N / Strg+O / Strg+S |
| Speichern unter | Strg+Umschalt+S |
| Tab schließen / wechseln | Strg+W / Strg+Tab / Strg+Umschalt+Tab |
| Rückgängig / Wiederholen | Strg+Z / Strg+Y |
| Suchen / Ersetzen | Strg+F / Strg+H |
| Nächster / vorheriger Treffer | F3 / Umschalt+F3 |
| Rechner | Strg+Leertaste |
| Einstellungen | Strg+, |
| LaTeX-Kreismenü | Strg etwa 0,3 Sekunden halten |
| Sonderzeichen-Kreismenü | Alt etwa 0,3 Sekunden halten |

Die einstellbaren Tastenkürzel können im Einstellungsfenster geändert werden. Ein markierter Text wird beim Einfügen eines LaTeX-Schnipsels automatisch in dessen Platzhalter eingesetzt.

## Projektstruktur

- `src/` enthält den Rust-Quellcode der Anwendung
- `assets/` enthält Schriftarten und die App-Icons
- `build.rs` bettet das Windows-Icon beim Windows-Build in die `.exe` ein
- `Cargo.toml` enthält Paket-, Abhängigkeits- und Build-Konfiguration
