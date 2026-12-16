<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Lokale Bildkonvertierung, präzise Größenanpassung und Stapelverarbeitung.**

**Verfügbar** · Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Quellcode](https://github.com/RendoXar/ImageXar) · [Fehler melden](https://github.com/RendoXar/ImageXar/issues) · [Xar-Familie](https://github.com/RendoXar#02--xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="überblick"></a>

## 01 / Überblick

ImageXar ist ein portables Windows-Werkzeug für die Aufbereitung von Bildern für Webseiten, digitale Sammlungen und Desktophintergründe. Die Verarbeitung erfolgt vollständig lokal – ohne Benutzerkonto, Internetverbindung oder separat installierte Laufzeitumgebung.

**Quellversion:** ImageXar 0.8.0. Veröffentlichte Downloads unter [Releases](https://github.com/RendoXar/ImageXar/releases), aktuelle technische Änderungen im [Slint-Portierungsnachweis](docs/SLINT-PORT.md) und der etablierte Arbeitsablauf in der [Spezifikation 0.7.0](docs/IMAGEXAR-0.7.0-SPEC.md).

<a name="funktionen"></a>

## 02 / Funktionen

| Bereich | Möglichkeiten |
| --- | --- |
| 📂 **Import** | Dateien, Ordner, Drag-and-drop, optionale Unterordner |
| 🔄 **Konvertierung** | WebP (verlustbehaftet oder verlustfrei), JPEG, PNG |
| 📐 **Größenanpassung** | Originalgröße, proportionales Einpassen, zentrierter Zuschnitt, bestätigter manueller Zuschnitt, Auffüllen |
| ⚙️ **Ausgabeprofile** | Unabhängige Maße, Formate, Qualität, Hochskalierung, Zielordner und Namenszusätze; individuelle Direktausgabe |
| 🔎 **Vorschau** | Original und tatsächlich kodierte Ausgabe, Maße, Dateigrößen und Ersparnis |
| 📦 **Stapelverarbeitung** | Unabhängige Ausgaben aus dem Original, Vorabprüfung, ausdrückliche Konvertierung, Abbruch und gezielte Wiederholung |
| 🛡️ **Originale** | Optionale Verschiebung erst nach geprüften Ausgaben, geprüfter Originalkopie und separater Zustimmung |

<a name="geführter-arbeitsablauf-quellstand-070"></a>

## 03 / Geführter Arbeitsablauf

1. **Bilder:** Dateien oder Ordner importieren.
2. **Ausgaben:** Ein oder mehrere Profile auswählen; Arbeitskopien verändern, ohne gespeicherte Vorlagen unbemerkt zu überschreiben.
3. **Zuschnitt:** Jeden erforderlichen manuellen Ausschnitt bestätigen. Automatische Ausgaben überspringen diese Station; eine freiwillige Vorschau bleibt möglich.
4. **Prüfung:** Maße, Ziele und Konflikte prüfen, anschließend die Konvertierung ausdrücklich starten.
5. **Ergebnisse:** Erfolge, Fehler und offene Ausgaben prüfen; geeignete Ausgaben gezielt wiederholen, ohne erfolgreiche Exporte neu zu erzeugen.

Profile und Speicherorte sind getrennte Verwaltungsansichten. Jede Ausgabe entsteht aus dem Original, nicht aus einem vorherigen Export. Manuelle Ausschnitte müssen ausdrücklich bestätigt werden; der automatische zentrierte Zuschnitt ist eine eigene Methode.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="download-und-bedienung"></a>

## 04 / Download und Bedienung

Windows-x64-ZIP aus dem [aktuellen Release](https://github.com/RendoXar/ImageXar/releases/latest) herunterladen, die SHA-256-Prüfsumme vergleichen, entpacken und `ImageXar.exe` starten.

Die fertige EXE benötigt weder Rust noch einen Installer. Sie ist nicht digital signiert; Windows kann deshalb eine Sicherheitswarnung anzeigen. Nur Pakete aus vertrauenswürdigen Quellen ausführen.

Prüfsumme mit PowerShell ermitteln:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

`YOUR-DOWNLOADED-FILE.zip` durch den tatsächlichen Namen der heruntergeladenen ZIP ersetzen.

<a name="schutz-der-originale"></a>

## 05 / Schutz der Originale

Bei normaler Konvertierung bleiben die Originale an ihrem bisherigen Ort. Die optionale Verschiebung benötigt einen separaten Originalordner, der weder Ausgabe- noch Quellordner sein darf. Seit Version 0.4.4 wird die Verschiebeoption dauerhaft gespeichert. Bei Neuinstallationen und älteren Einstellungen ist sie zunächst deaktiviert. Jeder Stapel mit Originalverschiebung erfordert weiterhin eine ausdrückliche Bestätigung.

ImageXar legt neue Dateinamen an, ohne vorhandene Dateien zu überschreiben. Vor dem Entfernen der Quelle werden alle vorgesehenen Exporte und die Originalkopie bytegenau geprüft. Bei Teilfehlern oder rechtzeitigem Abbruch bleibt das Original erhalten; erfolgreiche Ausgaben bleiben bestehen. Bei einem Verschiebefehler bleibt der Export erhalten und der Fehler wird gemeldet. Quelldateien während der Verarbeitung nicht anderweitig bearbeiten oder ersetzen. Dateisystem-Zeitstempel und Berechtigungen werden nicht garantiert übernommen.

<a name="formate-und-grenzen"></a>

## 06 / Formate und Grenzen

| | Spezifikation |
| --- | --- |
| Eingabe | PNG, JPEG, WebP, TIFF, GIF, BMP (erstes Bild/Frame) |
| Ausgabe | WebP, JPEG, PNG; 8 Bit pro Kanal |
| Maximale Quelldateigröße | 64 MiB |
| Maximale Abmessungen | 12.000 px je Seite, 80 Megapixel |
| Stapelgröße | 1.000 Bilder |

EXIF-Ausrichtung wird berücksichtigt. EXIF-, XMP- und ICC-Daten der Quelle werden nicht übernommen. ICC-Farbmanagement, AVIF- und Animationsexporte werden nicht unterstützt. Originalabmessungen bedeuten keine byteidentische oder farbverwaltete Ausgabe.

<a name="aktualisierungen"></a>

## 07 / Aktualisierungen

Über **Einstellungen** im Footer nach veröffentlichten Releases suchen. Optionale Prüfungen beim Start sind standardmäßig deaktiviert. Download, SHA-256-Prüfung und Installation sind getrennte Schritte; die Installation benötigt Zustimmung und startet die portable EXE neu. Standarddateiname und beschreibbarer Programmordner sind erforderlich. Ein temporärer Helfer wartet auf das Programmende und behält eine Wiederherstellungskopie bis zum bestätigten Start. Bei Updates, die diese Version startet, führen Startfehler, vorzeitiges Prozessende oder eine nach 40 Sekunden fehlende Startbestätigung zur automatischen Wiederherstellung. Falls nötig, wird ausschließlich der gestartete Ersatzprozess beendet; die Sicherung bleibt bis zur Startbestätigung der wiederhergestellten Anwendung erhalten. Kann die Wiederherstellung nicht bestätigt werden, den Sicherungsordner für die manuelle Wiederherstellung behalten. Bekannte temporäre Dateien werden nach bestätigtem Erfolg oder Rollback bereinigt; bei Unterbrechungen können Reste verbleiben. Das erste Update von einer älteren Version verwendet noch deren Helfer. Unsignierte Releases werden über HTTPS und SHA-256 geprüft, nicht über eine Herausgebersignatur.

<a name="lokale-daten-und-datenschutz"></a>

## 08 / Lokale Daten und Datenschutz

Einstellungen werden unter `%APPDATA%\RendoXar\ImageXar\settings.json` gespeichert. Dazu gehören Ausgabeprofile, Ordnerwahl, Konvertierungsoptionen, Sprache und die Verschiebeoption. Vorschauen und Bildausschnitte bleiben im Arbeitsspeicher.

Keine Telemetrie oder Benutzerkonten. Optionale Updateprüfungen kontaktieren GitHub; Bilder werden nicht übertragen. Keine dauerhaften Vorschaucaches, anwendungseigenen Registry-Einträge, Hintergrunddienste oder permanenten Protokolle. Der ausdrückliche Einstellungsreset entfernt ImageXar-Einstellungen, nicht Bilder oder andere Xar-Anwendungen. Siehe [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

<a name="architektur"></a>

## 09 / Architektur

Siehe [Modulverantwortlichkeiten und Sicherheitsvertrag (Englisch)](docs/ARCHITECTURE.md).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="aus-dem-quellcode-bauen"></a>

## 10 / Aus dem Quellcode bauen

Voraussetzungen: Rust 1.100.1 (Toolchain des Release-Builds) mit Windows-MSVC-Toolchain und Visual Studio C++ Build Tools einschließlich Windows SDK.

```powershell
cargo test --locked
cargo build --locked --release
```

Programmdatei: `target/release/imagexar.exe`. Der [Windows-Workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) führt Tests aus, baut die EXE und erstellt bei Änderungen der Versionsdatei auf Main automatisch einen Release-Entwurf. Manuelle Builds bleiben möglich, die Veröffentlichung erfolgt ausdrücklich.

Entwickelt mit Rust, Slint (Software-Rendering), image, libwebp, rfd und serde. Versionshistorie und Downloads unter [Releases](https://github.com/RendoXar/ImageXar/releases).

<a name="lizenz"></a>

## 11 / Lizenz

ImageXar ist freie Open-Source-Software unter der [GNU General Public License v3.0 only](LICENSE).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<div align="center">

**Xar utility family · by RendoXar**

**Professional Software. Unprofessional Developers.**

*Compact. Consistent. Focused.*

Eigenständig. Lokal. Auf das Wesentliche konzentriert.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="66%">

Quality Assurance by **IG Stein.**

[RENDOXAR HQ](https://rendoxar.de/) · [GitHub](https://github.com/RendoXar)

</div>
