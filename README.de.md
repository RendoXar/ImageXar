# ImageXar

**Bilder lokal konvertieren und skalieren.** Ein kompaktes Rust-Werkzeug von RendoXar.

Entwicklungsstand 0.1.1 · zunächst Windows x64 · Deutsch / Englisch.

Datei- und Ordnerimport, WebP/JPEG/PNG-Ausgabe, proportionale Größenanpassung, zentrierter Zuschnitt und Hintergrundfläche. Echte Ausgabevorschau, Dateigrößenvergleich, Stapelverarbeitung mit Fortschritt und Abbruch zwischen Bildern. Originale bleiben unverändert; vorhandene Dateien werden nie überschrieben. Metadaten werden nicht übernommen, EXIF-Ausrichtung wird berücksichtigt.

Eingabe: PNG, JPEG, WebP, TIFF, GIF und BMP, jeweils erstes Bild. Ausgabe: 8 Bit pro Kanal. Eine Exportkonfiguration pro Stapel. AVIF, individuell gespeicherte Profile, interaktiver Zuschnitt, adaptiver Hintergrund, Metadatenübernahme und automatische Originalverschiebung sind noch nicht enthalten. Keine Farbprofilverwaltung.

## Start

Rust (stable, Windows MSVC) und Visual Studio C++ Build Tools installieren:

```powershell
cargo test
cargo run --release
```

`cargo build --release` erzeugt `target/release/imagexar.exe`.

Kein Electron, Node.js oder JavaScript. WebP nutzt libwebp über eine Rust-Bindung.

Version 0.1.0 wurde erfolgreich unter Windows gebaut, die Kerntests bestanden und die Anwendung gestartet. Version 0.1.1 verfeinert Kontraste, Überschriften und das Fenstersymbol. Neuer Build und Sichtprüfung stehen noch aus.

[English README](README.md) · GPL-3.0-only · by RendoXar
