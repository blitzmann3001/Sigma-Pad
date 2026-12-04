# Drittanbieter-Lizenzen

Sigma-Pad enthält bzw. verwendet Drittanbieter-Komponenten. Die Lizenz für den eigenen Sigma-Pad-Quellcode steht in `LICENSE` und gilt nicht automatisch für diese Komponenten.

## Rust-Abhängigkeiten

Die direkten Abhängigkeiten von Sigma-Pad werden über `Cargo.toml` und `Cargo.lock` bezogen. Die relevanten Lizenzangaben lauten:

- `eframe` — MIT OR Apache-2.0
- `rfd` — MIT
- `serde` — MIT OR Apache-2.0
- `serde_json` — MIT OR Apache-2.0
- `winres` — MIT

Die Abhängigkeiten können weitere transitive Rust-Pakete einbinden. Für eine vollständige, versionsgenaue Liste sind `Cargo.lock` und die jeweiligen Paketmetadaten maßgeblich. Die Lizenztexte der Pakete werden mit den Paketquellen ausgeliefert und sind über crates.io bzw. die jeweiligen Quellrepositories einsehbar.

- Rust Crates: https://crates.io/
- Rust-Lizenzkennzeichnungen: https://spdx.org/licenses/
- MIT-Lizenz: https://spdx.org/licenses/MIT.html
- Apache-Lizenz 2.0: https://www.apache.org/licenses/LICENSE-2.0

## Schriftarten

### DejaVu Sans

Datei:

```text
assets/DejaVuSans.ttf
```

Die DejaVu-Schrift steht unter den DejaVu-/Bitstream-Vera-Lizenzbedingungen. Bei der Weitergabe müssen die Copyright-, Marken- und Lizenzhinweise erhalten bleiben.

Original-Lizenztext:

https://dejavu-fonts.github.io/License.html

### Noto Sans Symbols

Dateien:

```text
assets/NotoSansSymbols-Regular.ttf
assets/NotoSansSymbols2-Regular.ttf
```

Die Noto-Schriftdateien stehen unter der SIL Open Font License, Version 1.1. Die Schriftdateien dürfen zusammen mit Software weitergegeben werden, müssen aber unter ihren ursprünglichen Font-Lizenzbedingungen bleiben. Der vollständige Lizenztext ist hier verfügbar:

https://scripts.sil.org/OFL

Noto-Lizenzdatei:

https://github.com/notofonts/latin-greek-cyrillic/blob/main/OFL.txt

## Hinweis zu eigenen und übernommenen Dateien

Die MIT-Lizenz in `LICENSE` darf nur auf Dateien angewendet werden, an denen der Projektinhaber die entsprechenden Rechte besitzt. Vor der Veröffentlichung sollte geprüft werden, dass die App-Icons, Grafiken und alle zusätzlich übernommenen Dateien entweder selbst erstellt wurden oder eine Weitergabe unter ihren jeweiligen Lizenzbedingungen erlauben.
