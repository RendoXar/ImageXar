<div align="center"><img src="assets/readme-banner.svg" alt="ImageXar" width="100%"></div>

# ImageXar

**Bilder lokal konvertieren und skalieren.** Rust · Windows x64 · GPL-3.0 · Deutsch / Englisch.

Dateien und Ordner importieren, WebP/JPEG/PNG erzeugen, proportional skalieren, zentriert zuschneiden oder auffüllen. Eigene Abmessungsvorlagen speichern, bearbeiten und löschen. Echte Ausgabevorschau, Größenvergleich, Stapelverarbeitung und optionale Originalverschiebung.

## Start

Nach Veröffentlichung das Windows-ZIP unter [Releases](https://github.com/RendoXar/ImageXar/releases) herunterladen, entpacken und `ImageXar.exe` starten. Die EXE ist nicht digital signiert; Windows kann deshalb SmartScreen anzeigen. Vor dem Start die veröffentlichte SHA-256-Prüfsumme vergleichen.

1. Bilder hinzufügen.
2. Abmessungen, Format und Qualität wählen.
3. Vorschau ansehen und Zielordner festlegen.
4. Konvertieren.

**Originalverschiebung ist bei jedem Programmstart deaktiviert.** Nach ausdrücklicher Aktivierung und Bestätigung wird das Original erst nach erfolgreichem, geprüftem Export und bytegenau geprüfter Kopie entfernt. Namenskonflikte werden nummeriert, vorhandene Dateien nie ersetzt. Bei einem Verschiebefehler bleibt der erzeugte Export erhalten. Quelldateien während der Verarbeitung nicht anderweitig bearbeiten oder ersetzen. Dateisystem-Zeitstempel und Rechte werden beim Kopieren nicht garantiert übernommen.

Vorlagen, Ordner und Sprache werden unter `%APPDATA%\ImageXar\settings.json` gespeichert.

Eingabe: PNG, JPEG, WebP, TIFF, GIF, BMP (erstes Bild). Ausgabe: WebP/JPEG/PNG, 8 Bit. EXIF-Ausrichtung wird berücksichtigt, Quellmetadaten werden nicht übernommen. Keine ICC-Farbverwaltung, AVIF- oder Animationsexporte. Maximal 64 MiB, 12.000 px je Seite, 80 MP und 1.000 Dateien.

## Quellcode bauen

Rust stable (MSVC) und Visual Studio C++ Build Tools:

```powershell
cargo test
cargo build --release
```

Kein Electron, Node.js, Cloud-Dienst oder Telemetrie.

**0.3.0 — Release-Kandidat.** Neuer Build und praktischer Test der Vorlagen und Originalverschiebung stehen vor der Veröffentlichung aus.

[English README](README.md) · [Lizenz](LICENSE) · by RendoXar
