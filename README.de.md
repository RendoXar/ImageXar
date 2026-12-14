<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Lokale Bildkonvertierung, präzise Größenanpassung und Stapelverarbeitung.**

Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Quellcode](https://github.com/RendoXar/ImageXar) · [Fehler melden](https://github.com/RendoXar/ImageXar/issues) · [Xar-Familie](https://github.com/RendoXar#xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

---

## Überblick

ImageXar ist ein portables Windows-Werkzeug für die Aufbereitung von Bildern für Webseiten, digitale Sammlungen und Desktophintergründe. Die Verarbeitung erfolgt vollständig lokal – ohne Benutzerkonto, Internetverbindung oder separat installierte Laufzeitumgebung.

**Geplanter Meilenstein:** [ImageXar 0.7.0 – THE SEAMLESS UPDATE (Konzeptspezifikation)](docs/IMAGEXAR-0.7.0-SPEC.md). Die nachfolgenden Funktionsbeschreibungen beziehen sich auf die aktuelle Implementierung, nicht auf den geplanten Umbau.

## Funktionen

| Bereich | Möglichkeiten |
| --- | --- |
| Import | Dateien, Ordner, Drag-and-drop, optionale Unterordner |
| Konvertierung | WebP (verlustbehaftet oder verlustfrei), JPEG, PNG |
| Größenanpassung | Originalabmessungen, proportionales Einpassen, zentrierter oder interaktiver Zuschnitt, Auffüllen |
| Ausgabeprofile | Vollständige benannte Profile mit Abmessungen, Format, Qualität, Zielordner und optionalem Dateinamenszusatz; individuelle Direktausgabe |
| Vorschau | Original und tatsächlich kodierte Ausgabe, Abmessungen, Dateigrößen und Ersparnis |
| Stapelverarbeitung | Mehrere aktive Ausgabeprofile aus demselben Original, profilbezogene Ergebnisse, Abbruch zwischen Ausgaben |
| Originale | Optionale Verschiebung nach geprüftem Export und geprüfter Originalkopie |

Interaktive Bildausschnitte sind je Bild und Ausgabeprofil unabhängig. Ohne manuelle Auswahl wird ein zentrierter Ausschnitt verwendet.

## Ausgabeprofile und Mehrfach-Export

Die Ausgabespalte besitzt drei getrennte Menüs: **Export** (Einzel- oder Mehrfachausgabe, Profilauswahl, Originalarchivierung und Auftragsübersicht), **Profile** (zentrale Auswahl und Bearbeitung) und **Ordner** (Standard-Zielordner und Originalordner). In der Einzelausgabe wird genau ein Profil oder die individuelle Ausgabe verwendet; die separat gespeicherte Mehrfachauswahl bleibt erhalten. Bei Mehrfachausgabe wählst du die gewünschten Profile per Checkbox. Die Vorschauauswahl befindet sich oberhalb des Ausgabebildes und bietet die aktiven Ausgaben an. Die Profilbearbeitung öffnet sich als zentrierter Dialog. Ordner werden mit ihrem Namen angezeigt; der vollständige Pfad erscheint beim Überfahren. Profile ohne eigenen Zielordner nutzen den Standard-Zielordner. Der Originalordner gilt für den gesamten Auftrag. Neue Profile und automatisch übernommene alte Abmessungsvorlagen sind in der Mehrfachauswahl zunächst deaktiviert; deren übrige Werte werden aus den zuletzt gespeicherten Konvertierungseinstellungen übernommen. Dateinamenszusätze dürfen ASCII-Buchstaben, Ziffern, Bindestriche und Unterstriche enthalten. Namenskonflikte werden wie bisher nummeriert. Die Programmeinstellungen und Sicherheitsabfragen öffnen sich ebenfalls innerhalb des Hauptfensters.

## Download und Bedienung

1. Windows-x64-ZIP aus dem [aktuellen Release](https://github.com/RendoXar/ImageXar/releases/latest) herunterladen.
2. ZIP mit der veröffentlichten SHA-256-Prüfsumme vergleichen, entpacken und `ImageXar.exe` starten.
3. Bilder hinzufügen, Direktausgabe oder gewünschte Ausgabeprofile aktivieren und bei Bedarf bearbeiten.
4. Zielordner und Vorschau prüfen, dann Konvertierung starten.

Die fertige EXE benötigt weder Rust noch einen Installer. Sie ist nicht digital signiert; Windows kann deshalb eine Sicherheitswarnung anzeigen. Nur Pakete aus vertrauenswürdigen Quellen ausführen.

Prüfsumme mit PowerShell ermitteln:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

`YOUR-DOWNLOADED-FILE.zip` durch den tatsächlichen Namen der heruntergeladenen ZIP ersetzen.

## Schutz der Originale

Bei normaler Konvertierung bleiben die Originale an ihrem bisherigen Ort. Die optionale Verschiebung benötigt einen separaten Originalordner, der weder Ausgabe- noch Quellordner sein darf. Seit Version 0.4.4 wird die Verschiebeoption dauerhaft gespeichert. Bei Neuinstallationen und älteren Einstellungen ist sie zunächst deaktiviert. Jeder Stapel mit Originalverschiebung erfordert weiterhin eine ausdrückliche Bestätigung.

ImageXar legt neue Dateinamen an, ohne vorhandene Dateien zu überschreiben. Vor dem Entfernen der Quelle werden alle vorgesehenen Exporte und die Originalkopie bytegenau geprüft. Bei Teilfehlern oder rechtzeitigem Abbruch bleibt das Original erhalten; erfolgreiche Ausgaben bleiben bestehen. Bei einem Verschiebefehler bleibt der Export erhalten und der Fehler wird gemeldet. Quelldateien während der Verarbeitung nicht anderweitig bearbeiten oder ersetzen. Dateisystem-Zeitstempel und Berechtigungen werden nicht garantiert übernommen.

## Formate und Grenzen

| | Spezifikation |
| --- | --- |
| Eingabe | PNG, JPEG, WebP, TIFF, GIF, BMP (erstes Bild/Frame) |
| Ausgabe | WebP, JPEG, PNG; 8 Bit pro Kanal |
| Maximale Quelldateigröße | 64 MiB |
| Maximale Abmessungen | 12.000 px je Seite, 80 Megapixel |
| Stapelgröße | 1.000 Bilder |

EXIF-Ausrichtung wird berücksichtigt. EXIF-, XMP- und ICC-Daten der Quelle werden nicht übernommen. ICC-Farbmanagement, AVIF- und Animationsexporte werden nicht unterstützt. Originalabmessungen bedeuten keine byteidentische oder farbverwaltete Ausgabe.

## Aktualisierungen

Über **Einstellungen** im Footer nach veröffentlichten Releases suchen. Optionale Prüfungen beim Start sind standardmäßig deaktiviert. Download, SHA-256-Prüfung und Installation sind getrennte Schritte; die Installation benötigt Zustimmung und startet die portable EXE neu. Standarddateiname und beschreibbarer Programmordner sind erforderlich. Ein temporärer Helfer wartet auf das Programmende und behält eine Wiederherstellungskopie bis zum bestätigten Start. Bei Updates, die diese Version startet, führen Startfehler, vorzeitiges Prozessende oder eine nach 40 Sekunden fehlende Startbestätigung zur automatischen Wiederherstellung. Falls nötig, wird ausschließlich der gestartete Ersatzprozess beendet; die Sicherung bleibt bis zur Startbestätigung der wiederhergestellten Anwendung erhalten. Kann die Wiederherstellung nicht bestätigt werden, den Sicherungsordner für die manuelle Wiederherstellung behalten. Bekannte temporäre Dateien werden nach bestätigtem Erfolg oder Rollback bereinigt; bei Unterbrechungen können Reste verbleiben. Das erste Update von einer älteren Version verwendet noch deren Helfer. Unsignierte Releases werden über HTTPS und SHA-256 geprüft, nicht über eine Herausgebersignatur.

## Lokale Daten und Datenschutz

Einstellungen werden unter `%APPDATA%\RendoXar\ImageXar\settings.json` gespeichert. Dazu gehören Ausgabeprofile, Ordnerwahl, Konvertierungsoptionen, Sprache und die Verschiebeoption. Vorschauen und Bildausschnitte bleiben im Arbeitsspeicher.

Keine Telemetrie oder Benutzerkonten. Optionale Updateprüfungen kontaktieren GitHub; Bilder werden nicht übertragen. Keine dauerhaften Vorschaucaches, anwendungseigenen Registry-Einträge, Hintergrunddienste oder permanenten Protokolle. Der ausdrückliche Einstellungsreset entfernt ImageXar-Einstellungen, nicht Bilder oder andere Xar-Anwendungen. Siehe [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

## Aus dem Quellcode bauen

Voraussetzungen: Rust stable mit Windows-MSVC-Toolchain und Visual Studio C++ Build Tools einschließlich Windows SDK.

```powershell
cargo test
cargo build --release
```

Programmdatei: `target/release/imagexar.exe`. Der [Windows-Workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) führt Tests aus, baut die EXE und erstellt bei Änderungen der Versionsdatei auf Main automatisch einen Release-Entwurf. Manuelle Builds bleiben möglich, die Veröffentlichung erfolgt ausdrücklich.

Entwickelt mit Rust, egui/eframe, image, libwebp, rfd und serde. Versionshistorie und Downloads unter [Releases](https://github.com/RendoXar/ImageXar/releases).

## Lizenz

ImageXar ist freie Open-Source-Software unter der [GNU General Public License v3.0 only](LICENSE).

---

<div align="center">

**Xar utility family · by RendoXar**

Eigenständig. Lokal. Auf das Wesentliche konzentriert.

[RENDOXAR HQ](https://rendoxar.de/) · [GitHub](https://github.com/RendoXar)

</div>
