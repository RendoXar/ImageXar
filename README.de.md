<div align="center"><img src="assets/readme-banner.svg" alt="ImageXar" width="100%"></div>

# ImageXar

**Bilder lokal konvertieren und skalieren.** Rust · Windows x64 · GPL-3.0 · Deutsch / Englisch.

Dateien und Ordner importieren, WebP/JPEG/PNG erzeugen, proportional skalieren, zentriert oder interaktiv zuschneiden oder auffüllen. Eigene Abmessungsvorlagen speichern, bearbeiten und löschen. Individuellen Ausschnitt je Bild direkt in der Originalvorschau verschieben und skalieren. Nicht bearbeitete Bilder verwenden den zentrierten Ausschnitt. Echte Ausgabevorschau, Größenvergleich, Stapelverarbeitung und optionale Originalverschiebung.

## Start

Nach Veröffentlichung das Windows-ZIP unter [Releases](https://github.com/RendoXar/ImageXar/releases) herunterladen, entpacken und `ImageXar.exe` starten. Die EXE ist nicht digital signiert; Windows kann deshalb SmartScreen anzeigen. Vor dem Start die veröffentlichte SHA-256-Prüfsumme vergleichen.

1. Bilder hinzufügen.
2. Abmessungen, Format und Qualität wählen.
3. Vorschau ansehen und Zielordner festlegen.
4. Konvertieren.

**Originalverschiebung ist bei jedem Programmstart deaktiviert.** Nach ausdrücklicher Aktivierung und Bestätigung wird das Original erst nach erfolgreichem, geprüftem Export und bytegenau geprüfter Kopie entfernt. Namenskonflikte werden nummeriert, vorhandene Dateien nie ersetzt. Bei einem Verschiebefehler bleibt der erzeugte Export erhalten. Quelldateien während der Verarbeitung nicht anderweitig bearbeiten oder ersetzen. Dateisystem-Zeitstempel und Rechte werden beim Kopieren nicht garantiert übernommen.

Vorlagen, Ordner, Sprache, zuletzt verwendete Konvertierungseinstellungen (Abmessungen, Größenanpassung, Format, Qualität, Verlustfreiheit, Hochskalierung und Hintergrundfarbe) sowie die Unterordneroption werden unter `%APPDATA%\RendoXar\ImageXar\settings.json` gespeichert. Bisherige Einstellungen werden übernommen und erst nach Prüfung am alten Ort entfernt. Keine dauerhaften Caches, Protokolle, Registry-Einträge oder Hintergrunddienste. Vorschauen und Ausschnitte bleiben im RAM. Fehlgeschlagene Einstellungs-Schreibvorgänge räumen ihre temporäre Datei auf; eindeutig zugehörige temporäre Dateien älter als 24 Stunden werden beim Start entfernt. Über „Lokale Einstellungen entfernen“ lassen sich ausschließlich ImageXar-Einstellungen löschen; Bilder bleiben unberührt.

Eingabe: PNG, JPEG, WebP, TIFF, GIF, BMP (erstes Bild). Ausgabe: WebP/JPEG/PNG, 8 Bit. EXIF-Ausrichtung wird berücksichtigt, Quellmetadaten werden nicht übernommen. Keine ICC-Farbverwaltung, AVIF- oder Animationsexporte. Maximal 64 MiB, 12.000 px je Seite, 80 MP und 1.000 Dateien.

## Quellcode bauen

Rust stable (MSVC) und Visual Studio C++ Build Tools:

```powershell
cargo test
cargo build --release
```

Kein Electron, Node.js, Cloud-Dienst oder Telemetrie.

**0.4.2 — Release-Kandidat.** Der Windows-Build 0.3.0 war mit sieben bestandenen Tests warnungsfrei. Version 0.4.0 bestand neun Tests ohne Warnungen. Version 0.4.1 korrigiert die automatische Vorschau nach Einstellungsänderungen und den Scrollbalken der Ausgabe. Version 0.4.2 speichert zusätzlich die zuletzt verwendeten Konvertierungseinstellungen und die Unterordneroption. Neuer Build und abschließende Abnahme stehen aus.

[English README](README.md) · [Lizenz](LICENSE) · by RendoXar
