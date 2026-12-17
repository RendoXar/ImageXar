<div align="center">

<img src="assets/readme-banner.svg" alt="ImageXar — by RendoXar" width="100%">

**Lokale Bildkonvertierung, präzise Größenanpassung und Stapelverarbeitung – mit ressourcenschonender SEAMLESS-Oberfläche.**

**Verfügbar** · Windows x64 · Rust · GPL-3.0-only

[Downloads](https://github.com/RendoXar/ImageXar/releases/latest) · [Quellcode](https://github.com/RendoXar/ImageXar) · [Fehler melden](https://github.com/RendoXar/ImageXar/issues) · [Xar-Familie](https://github.com/RendoXar#02--xar-utility-family)

[English](README.md) · [Deutsch](README.de.md)

</div>

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="überblick"></a>

## 01 / Überblick

ImageXar ist ein portables Windows-Werkzeug für die Aufbereitung von Bildern für Webseiten, digitale Sammlungen und Desktophintergründe. Die Verarbeitung erfolgt vollständig lokal – ohne Benutzerkonto, Internetverbindung oder separat installierte Laufzeitumgebung.

**Veröffentlicht: [ImageXar 0.8.3 — FINAL UI POLISH](https://github.com/RendoXar/ImageXar/releases/tag/v0.8.3).** Dieses Release markiert den vorläufigen Abschluss des aktuellen Entwicklungsmeilensteins. Weitere Entwicklungen sind nicht ausgeschlossen.

### Ressourcenschonend by Design

- **Software-Rendering:** Slint 1.17.1 ersetzt egui und den bisherigen Renderer ohne aktiven GPU-Renderer. SEAMLESS-Arbeitsablauf und bestehender Bildverarbeitungskern bleiben erhalten.
- **Geringerer beobachteter Speicherbedarf nach Auftragsabschluss:** Der Projektinhaber berichtete im Task-Manager von etwa 55 MB vor der Umstellung und rund 5 MB nach Auftragsabschluss im getesteten Slint-Entwicklungskandidaten. Das ist weder eine vergleichbare Private-Commit-Messung noch ein Benchmark des finalen Releases oder eine garantierte Speicheranforderung. Der tatsächliche Verbrauch hängt von Bildern, Arbeitslast und System ab.
- **Isolierte native Dialoge:** Die Datei- und Ordnerauswahl läuft vorübergehend als separater Prozess derselben EXE. Ein Abbruch erhält die aktuelle Auswahl; ein zusätzlicher dauerhaft laufender Dienst oder eine separate EXE ist nicht erforderlich.

Downloads unter [Releases](https://github.com/RendoXar/ImageXar/releases), Änderungen des aktuellen Releases in den [Release Notes](RELEASE-NOTES.md), technische Nachweise im [Slint-Portierungsnachweis](docs/SLINT-PORT.md) und der etablierte Arbeitsablauf in der [Spezifikation 0.7.0](docs/IMAGEXAR-0.7.0-SPEC.md).

### SEAMLESS-Arbeitsfläche

Die veröffentlichte Oberfläche ist eine Referenz für den freigegebenen [XAR DESIGN MASTER 1.1 — SLINT REVISION](https://github.com/RendoXar/RendoXar/blob/main/docs/XAR-SEAMLESS-UI.md); daraus folgt keine neue native Abnahme.

- **0.8.1:** reguläre Schrift, dezente Graphit-Aktionen, Einstellungsreiter, optionale Kategorie-Unterordner und zusammengefasste identische Kollisionshinweise.
- **0.8.2:** responsive Bildergalerie mit an die Fensterbreite angepasster Spaltenzahl; nur die Galerie scrollt. Kompakte Importfunktionen und nebeneinander angeordnete globale Ziel-/Archivordner in Bilder ersetzen die separate Ansicht Speicherorte. Der zweispaltige Profileditor bündelt Maße, Vorlagen und Anpassung links, Format und Qualität rechts sowie Ziel und Namenszusatz darunter. Die Qualität lässt sich per Schieberegler und Zahlenfeld einstellen. Einstellungsreiter und Profilnavigation nutzen dezente Fokus-Unterstreichungen; doppelte Footertexte entfallen.
- **0.8.3:** Einstellungen wechseln neben Profile in die obere Navigation. Der vorhandene cyanfarbene Hinweis Update verfügbar erscheint bei bereitstehendem Download oder bereitstehender Installation und öffnet den Updates-Reiter. Checkboxen und Schalter sind vertikal ausgerichtet, inaktive Beschriftungen dezent, aktive Auswahlen bleiben cyan. Beim Ansichtswechsel verschwinden alte Statusmeldungen. Bildverarbeitungskern, Abhängigkeiten und Updater-Backend bleiben unverändert.

<a name="funktionen"></a>

## 02 / Funktionen

| Bereich | Möglichkeiten |
| --- | --- |
| 📂 **Import und Galerie** | Dateien, Ordner, Drag-and-drop, optional rekursiver Import, responsive Bildkacheln mit Dateinamen und Metadaten |
| 🔄 **Konvertierung** | WebP (verlustbehaftet oder verlustfrei), JPEG, PNG |
| 📐 **Größenanpassung** | Originalgröße, proportionales Einpassen, zentrierter Zuschnitt, bestätigter manueller Zuschnitt, Auffüllen |
| ⚙️ **Ausgabeprofile** | Unabhängige Maße, Formate, Qualität, Hochskalierung, Zielordner und Namenszusätze; kompakter Editor, Qualitätsregler/Zahlenfeld und Direktausgabe |
| 🗂️ **Kategorieordner und Speicherorte** | Optionaler Unterordner nach Profilname im globalen Ausgabeordner; integrierte Ziel-/Archivordner in Bilder |
| 🔎 **Vorschau** | Original und tatsächlich kodierte Ausgabe, Maße, Dateigrößen und Ersparnis |
| 📦 **Stapelverarbeitung** | Unabhängige Ausgaben aus dem Original, Vorabprüfung, ausdrückliche Konvertierung, Abbruch und gezielte Wiederholung |
| 🛡️ **Originale** | Optionale Verschiebung erst nach geprüften Ausgaben, geprüfter Originalkopie und separater Zustimmung |
| ⚡ **Ressourcenschonung** | Software-Rendering, begrenzte Vorschaubilder und vorübergehend isolierte native Datei-/Ordnerdialoge |
| 🔃 **Integrierter Updater** | Optionale Prüfungen, SHA-256-Verifizierung, ausdrückliche Installation und Wiederherstellung bei Startfehlern |

<a name="geführter-arbeitsablauf-quellstand-070"></a>

## 03 / Geführter Arbeitsablauf

1. **Bilder:** Dateien oder Ordner importieren, Bilder in der responsiven Galerie auswählen und globale Ausgabe- sowie optionale Originalarchivordner festlegen.
2. **Ausgaben:** Ein oder mehrere Profile auswählen; Arbeitskopien verändern, ohne gespeicherte Vorlagen unbemerkt zu überschreiben.
3. **Zuschnitt:** Jeden erforderlichen manuellen Ausschnitt bestätigen. Automatische Ausgaben überspringen diese Station; eine freiwillige Vorschau bleibt möglich.
4. **Prüfung:** Maße, tatsächliche Ziele und Konflikte prüfen (identische Kollisionshinweise werden zusammengefasst), anschließend die Konvertierung ausdrücklich starten.
5. **Ergebnisse:** Erfolge, Fehler und offene Ausgaben prüfen; geeignete Ausgaben gezielt wiederholen, ohne erfolgreiche Exporte neu zu erzeugen.

Profile bleiben eine separate Verwaltungsansicht. Globale Ordner werden in Bilder verwaltet; Schnellzugriffe in der Prüfung verwenden dieselben Einstellungen. Jede Ausgabe entsteht aus dem Original, nicht aus einem vorherigen Export. Manuelle Ausschnitte müssen ausdrücklich bestätigt werden; der automatische zentrierte Zuschnitt ist eine eigene Methode.

**Optionale Kategorie-Unterordner:** Ein benanntes Profil kann seinen geprüften Namen als einzelnen Unterordner des globalen Ausgabeordners verwenden. Die Option ist standardmäßig deaktiviert und erhält den bisherigen expliziten Zielpfad. Die Prüfung kontrolliert das tatsächliche Ziel; der Ordner entsteht bei Bedarf erst während der Konvertierung. Ungültige Namen und umgeleitete Kategorieordner werden abgelehnt. Die Direktausgabe bleibt unverändert. Nach einem fehlgeschlagenen Export kann ein neu angelegter leerer Ordner zurückbleiben.

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="download-und-bedienung"></a>

## 04 / Download und Bedienung

Windows-x64-ZIP aus dem [aktuellen Release](https://github.com/RendoXar/ImageXar/releases/latest) herunterladen, die SHA-256-Prüfsumme mit `SHA256SUMS.txt` vergleichen, entpacken und `ImageXar.exe` starten.

Die fertige EXE benötigt weder Rust noch einen Installer. Sie ist nicht digital signiert; Windows kann deshalb eine Sicherheitswarnung anzeigen. Nur Pakete aus vertrauenswürdigen Quellen ausführen.

Prüfsumme mit PowerShell ermitteln:

```powershell
Get-FileHash -LiteralPath '.\YOUR-DOWNLOADED-FILE.zip' -Algorithm SHA256
```

`YOUR-DOWNLOADED-FILE.zip` durch den tatsächlichen Namen der heruntergeladenen ZIP ersetzen.

<a name="schutz-der-originale"></a>

## 05 / Schutz der Originale

Bei normaler Konvertierung bleiben die Originale an ihrem bisherigen Ort. Die optionale Verschiebung benötigt einen separaten Originalordner, der weder Ausgabe- noch Quellordner sein darf. Seit Version 0.4.4 wird die Verschiebeoption dauerhaft gespeichert. Bei Neuinstallationen und älteren Einstellungen ist sie zunächst deaktiviert. Die Auswahl eines Archivordners erlaubt noch keine Verschiebung von Originalen. Jeder Stapel mit Originalverschiebung erfordert weiterhin eine separate ausdrückliche Bestätigung.

ImageXar legt neue Dateinamen an, ohne vorhandene Dateien zu überschreiben. Vor dem Entfernen der Quelle werden alle vorgesehenen Exporte und die Originalkopie bytegenau geprüft. Bei Teilfehlern oder rechtzeitigem Abbruch bleibt das Original erhalten; erfolgreiche Ausgaben bleiben bestehen. Bei einem Verschiebefehler bleibt der Export erhalten und der Fehler wird gemeldet. Quelldateien während der Verarbeitung nicht anderweitig bearbeiten oder ersetzen. Dateisystem-Zeitstempel und Berechtigungen werden nicht garantiert übernommen. Dateisystemprüfungen bieten keine transaktionale Absicherung gegen gleichzeitige externe Änderungen oder Stromausfälle.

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

Über den Reiter **Updates** in den Einstellungen nach veröffentlichten Releases suchen. Die Einstellungen befinden sich neben Profile in der oberen Navigation. Sobald ein Download oder eine Installation bereitsteht, öffnet der cyanfarbene Hinweis Update verfügbar den Updates-Reiter. Optionale Prüfungen beim Start sind standardmäßig deaktiviert. Download, SHA-256-Prüfung und Installation sind getrennte Schritte; die Installation benötigt Zustimmung und startet die portable EXE neu. Standarddateiname und beschreibbarer Programmordner sind erforderlich. Ein temporärer Helfer wartet auf das Programmende und behält eine Wiederherstellungskopie bis zum bestätigten Start. Bei Updates, die diese Version startet, führen Startfehler, vorzeitiges Prozessende oder eine nach 40 Sekunden fehlende Startbestätigung zur automatischen Wiederherstellung. Falls nötig, wird ausschließlich der gestartete Ersatzprozess beendet; die Sicherung bleibt bis zur Startbestätigung der wiederhergestellten Anwendung erhalten. Kann die Wiederherstellung nicht bestätigt werden, den Sicherungsordner für die manuelle Wiederherstellung behalten. Bekannte temporäre Dateien werden nach bestätigtem Erfolg oder Rollback bereinigt; bei Unterbrechungen können Reste verbleiben. Das erste Update von einer älteren Version (einschließlich 0.7.0) verwendet noch deren Helfer. Der neue Helfer prüft die Integrität der Update-Datei unmittelbar vor dem Austausch erneut. Unsignierte Releases werden über HTTPS und SHA-256 geprüft, nicht über eine Herausgebersignatur.

<a name="lokale-daten-und-datenschutz"></a>

## 08 / Lokale Daten und Datenschutz

Einstellungen werden unter `%APPDATA%\RendoXar\ImageXar\settings.json` gespeichert. Dazu gehören Ausgabeprofile (einschließlich der Kategorieordner-Option), Ordnerwahl, Konvertierungsoptionen, Sprache und die Verschiebeoption. Vorschauen und Bildausschnitte bleiben im Arbeitsspeicher.

Keine Telemetrie oder Benutzerkonten. Optionale Updateprüfungen kontaktieren GitHub; Bilder werden nicht übertragen. Keine dauerhaften Vorschaucaches, anwendungseigenen Registry-Einträge, Hintergrunddienste oder permanenten Protokolle. Der ausdrückliche Einstellungsreset entfernt ImageXar-Einstellungen, nicht Bilder oder andere Xar-Anwendungen. Siehe [Xar Clean Storage Standard](https://github.com/RendoXar/ImageXar/blob/main/docs/XAR-CLEAN-STORAGE.md).

<a name="architektur"></a>

## 09 / Architektur

Die Slint-Oberfläche verwendet die bestehenden Module für Bildverarbeitung, Auftrag, Vorabprüfung und Ausführung statt eines zweiten Bildverarbeitungskerns. Siehe [Modulverantwortlichkeiten und Sicherheitsvertrag (Englisch)](docs/ARCHITECTURE.md).

<img src="https://raw.githubusercontent.com/RendoXar/RendoXar/cc385fab7f50333fc9a7cc13e6bb49c7e1f57584/assets/section-divider.svg" alt="" width="100%">

<a name="aus-dem-quellcode-bauen"></a>

## 10 / Aus dem Quellcode bauen

Voraussetzungen: Rust 1.100.1 (Toolchain des Release-Builds) mit Windows-MSVC-Toolchain und Visual Studio C++ Build Tools einschließlich Windows SDK.

```powershell
cargo test --locked
cargo build --locked --release
```

Programmdatei: `target/release/imagexar.exe`. Der [Windows-Workflow](https://github.com/RendoXar/ImageXar/actions/workflows/windows-build.yml) führt Tests aus, baut die EXE und erstellt bei Änderungen der Versionsdatei auf Main automatisch einen Release-Entwurf. Manuelle Builds bleiben möglich, die Veröffentlichung erfolgt ausdrücklich.

Entwickelt mit Rust, Slint 1.17.1 (winit/Software-Rendering), image, libwebp, rfd und serde. Versionshistorie und Downloads unter [Releases](https://github.com/RendoXar/ImageXar/releases).

### Release-Prüfung

Der [Release-Build von 0.8.2](https://github.com/RendoXar/ImageXar/actions/runs/49820255136) bestand 66/66 automatisierte Tests, strikte Clippy-Prüfungen und die Prüfung des festgeschriebenen Software-Rendering-Abhängigkeitsgraphen. Der [Release-Build von 0.8.3](https://github.com/RendoXar/ImageXar/actions/runs/49828261606) bestand 66/66 automatisierte Tests (48 Bibliotheks- und 18 Anwendungstests), strikte Clippy-Prüfungen, festgeschriebene Abhängigkeiten, die Prüfung des Software-Rendering-Abhängigkeitsgraphen und die portable Paketierung. Der [Release-Build von 0.8.0](https://github.com/RendoXar/ImageXar/actions/runs/49717894787) bestand 64/64 Tests. Für 0.8.0 betrug die beobachtete CI-Laufzeit 3:37 Minuten gegenüber 14:41 in einem früheren Entwicklungslauf; das Zwischenspeichern von Abhängigkeiten trug zur Verbesserung bei. Der Build von 0.8.2 benötigte nach einem Runner-Image-Wechsel ohne Cache-Treffer 18:17 Minuten. Dies ist ein Vergleich einzelner CI-Läufe, kein Leistungsbenchmark der Anwendung und keine garantierte Build-Dauer.

Praktische Prüfungen am Entwicklungskandidaten umfassten Import, Vorschaubilder, Profilauswahl, manuellen Zuschnitt mit kodierter Vorschau, Auftragsprüfung, Konfliktbehandlung, nummerierten Export und Updatesuche. Der Projektinhaber demonstrierte die laufende 0.8.2-Galerie, integrierte Ordner und kompakte Importfunktionen. Die separate native Abnahme von 0.8.3 ist der normalen Live-Aktualisierung vorbehalten; der erfolgreiche CI-Lauf belegt weder diesen Updatepfad noch die visuelle Abnahme. Automatisierte Tests belegen keine vollständige native Abnahme: Die separate Slint-Rollback-Abnahme wurde zurückgestellt, das tatsächliche öffentliche Update von 0.7.0 auf 0.8.0 war zum dokumentierten Release-Übergabestand noch nicht bestätigt, und die vollständige native Abdeckung von Archivierung, Mehrfachausgaben, Wiederholung, Mindestfenstergröße, DPI und Sprache ist nicht nachgewiesen. Siehe [finalen Release-Nachweis (Englisch)](docs/SLINT-PORT.md#final-release-evidence--16-december-2026).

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
