# ImageXar 0.7.0 / Phase 07 – Quellcodeaudit

Datum: 15.12.2026. Geprüfte Ausgangsbasis: `33251990541be899d4d07f957efa01553ab676d1`.
Referenz: [Spezifikation und Abnahmematrix](IMAGEXAR-0.7.0-SPEC.md).

Historischer Ausgangsstatus der Phase 07: statische Prüfung und Korrekturen, **keine Freigabe**. Lokale Rust/Windows-Toolchain nicht vorhanden. Die nachfolgenden historischen Abschnitte werden durch die tatsächlich ausgeführten Windows-Prüfläufe und Nacharbeiten am Dokumentende ergänzt; eine native UI-Sichtprüfung bleibt erforderlich.

## Befunde und Korrekturen

1. Hoch: Automatischer Zuschnitt mit extremem Seitenverhältnis konnte durch resize_to_fill eine unverhältnismäßig große Zwischenfläche erzeugen. Jetzt zuerst begrenzten Quellausschnitt berechnen, dann auf Zielgröße skalieren. Rundung auf ganze Quellpixel bleibt bei extremen Verhältnissen sichtbar möglich; native Vorschau und Bildqualität überprüfen.
2. Hoch: Beim Archivieren wurden nach Freigabe des Windows-Quellhandles noch alle Ausgabeprüfsummen neu gelesen. Dadurch war das Zeitfenster für externe Quelländerungen unnötig groß. Jetzt Ausgabeprüfungen und erneute Archivkopieprüfung unter dem Quellhandle, begrenzter bytegenauer Quellvergleich nach Freigabe und erneute Abbruchprüfung unmittelbar vor Entfernung. Keine atomare Garantie gegen externe Ersetzung nach letzter Prüfung.
3. Mittel: Ein nach Vorabprüfung fehlender Zielordner konnte sämtliche Ausgaben einer Quelle oder den ganzen Archivierungsauftrag blockieren. Zielprüfung in geprüfter Ausführung jetzt einzeln; globale Archivkonflikte bleiben blockierend. Gültige Geschwisterausgaben können erhalten bleiben.
4. Mittel: Originalgröße wurde durch ungenutzte Zielmaße in Profilvalidierung blockiert. Prüfung dieser Maße nur bei aktiver Größenanpassung.
5. Mittel: Nach blockierendem Dateisystembefund sah die Hauptaktion weiterhin wie normaler Export aus. Jetzt erneute Prüfung benennen und Status nicht grün darstellen. Die tatsächliche Schreibfreigabe bleibt ausschließlich beim erfolgreichen Preflight.

## Matrix (statisch, nicht bestanden)

| ID | Quellcode-/Testindiz oder verbleibender Prüfbedarf |
|---|---|
| F01 | Job-Kombinationen und Ausführung vorhanden; kombinierter 2×3-Dateitest noch offen |
| F02 | Einzelner Originalsnapshot, profilbezogene Transformation; Reihenfolge-/Pixelvergleich offen |
| F03 | preferences- und app-Tests für getrennte Modi |
| F04 | job- und app-Tests für temporäre Overrides |
| F05 | stabile IDs, Löschpfad und Standardvorlage; UI-Test offen |
| F06 | remove_source und set_source; native Navigation/Listenprüfung offen |
| F07 | neuer Geometrietest mit 640×360, 800×1200 und 3440×1440 |
| F08 | Geometrie-/Transformtests, zusätzlicher Extremfall; visuelle Rundungsqualität offen |
| F09 | job-Test für zu kleinen manuellen Ausschnitt |
| F10 | job-Test für vier Bestätigungen |
| F11 | job-Tests für Quell-/Ratioänderung, UI-Änderungspfad |
| F12 | job-Tests für Qualität und gleiches Verhältnis; Format/Ziel zusätzlich praktisch prüfen |
| F13 | automatische Geometrie und Preflight-Fixture; native Kurzablaufprüfung offen |
| F14 | Auswahl während Vorschau gesperrt; schneller Wechsel und veraltete Texturen praktisch prüfen |
| F15 | Preflight-Tests für Quelle, Ordner, Geometrie; defekte/überlange Quellen praktisch ergänzen |
| F16 | Prüfansicht und Sprunglogik vorhanden; native Prüfung offen |
| F17 | create_new, Konfliktwarnung und Zieltests; Windows-Pfade prüfen |
| F18 | Archivkonflikt-/Zustimmungs-Tests; native Abfrage offen |
| F19 | editable/locked und Worker; native Mutation/Abbruch prüfen |
| F20 | Execution-Events und Ergebniszähler; native Darstellung prüfen |
| F21 | Runtime-Fehler und neuer Test für fehlenden Zielordner nach Prüfung |
| F22 | geprüfte Ausgaben, bytegenaue Archivkopie; Tests vorhanden |
| F23 | kooperativer Abbruch und Tests; letzte Abbruchprüfung ergänzt |
| F24 | veränderte Quelle/Ausgabe und Archivfehler in Tests; externe Race-Grenze bleibt |
| F25 | Retry-Fixture ohne Duplikate |
| F26 | Invalidated- und SourceChanged-Tests; keine automatische Neuerzeugung |
| F27 | Retry- und Archive-only-Tests; erneute Archivkopieprüfung |
| F28 | vorhandene Migrationstests und drei App-Zustandstests; reale 0.6.1-Einstellungen isoliert prüfen |
| F29 | Updater und Speicherformat unverändert in Integration; Regressionstest und Clean-Storage-Prüfung offen |
| U01 | 760×560 ist vorläufig; Deutsch/Englisch und DPI noch nicht geprüft |
| U02 | Scrollbereiche und Thumbnail-Paging vorhanden; lange Namen/große Listen prüfen |
| U03 | Quellcode ohne SidePanel, einheitliche Fläche; Sichtprüfung offen |
| U04 | Modals, Fokus und kleine Fenster praktisch prüfen |
| U05 | Tastatur, Fenstersteuerung, Konfliktsprünge praktisch prüfen |
| U06 | Echter Arbeitsablauf Karte/Filmcover/Wallpaper mit getrennten Ausschnitten ausstehend |

## Weiteres Release-Gate

- Windows-Workflow manuell mit draft_release=false ausführen. Kein Versionswechsel und kein Release-Entwurf. Bestehenden Workflow verwenden, keine zusätzliche Routine.
- cargo test --locked und cargo build --locked --release müssen erfolgreich sein; Logs mit exakter Commit-ID prüfen. Binärdatei aus dem Workflow-Artefakt separat testen, nicht als Update installieren.
- Native Abnahme mit isolierten Testdateien und separatem APPDATA, beide Sprachen, normale/kleine Fenster und DPI. Besonders Originalschutz, Profile, Wiederholung, Aktualisierung und Cleanup.
- Weitere Grenzen: Speicherplatz pro Ordner statt Volumenaggregation; Prüfdatei kann bei Unterbrechung zurückbleiben; technische Fehler teilweise Englisch; keine transaktionale Absicherung gegen externe Schreib-/Rename-Races oder Stromausfall. Rundung sehr kleiner Ausschnitte bleibt Gegenstand der Bildqualitätsprüfung.
- Vier zusätzliche Regressionstests erstellt. Die ursprünglichen 26 plus vier sind nicht ausgeführt. Kein bestandenes Kriterium behauptet.

## Erster Windows-Prüfstand und UI-Nacharbeit

- Workflow #15 (49418923416), Commit `99e1355f6b78551d30abd93ff52b3388aca4dd21`: 44 Bibliotheks- und 14 Binärtests bestanden; Windows-Release-Build erfolgreich. Kein Release-Entwurf. Drei Compilerwarnungen (ungenutzter Import und zwei alte Theme-Helfer).
- Nutzer-Praxistest: drei Ausgaben eines Originals erfolgreich, 0 Fehler, Original nicht verschoben. Screenshot belegt das Ergebnis, nicht die tatsächlichen Maße oder manuelle Zuschnittbestätigung. Nutzer meldet fehlende Ausschnittwahl; gespeicherte Anpassungsmethoden nicht bekannt.
- Nacharbeit: Anpassungsmethode in Vorschau sichtbar, direkter Wechsel zu manuellem Zuschnitt nur für ausgewählte Ausgabe, Sprung zu offenem Zuschnitt; kein automatisches Umstellen gespeicherter Profile. Ergebnisdarstellung kompakter, sichtbare Dateinamen statt kanonischer Pfade (voller Pfad per Tooltip), keine abgeschlossene Fortschrittsleiste, neuer Auftrag im Footer. Explizite Panel-Trennlinien deaktiviert. Drei Warnungsursachen entfernt. Zwei neue Tests für Methodenwechsel und Pfaddarstellung. Erneute Kompilierung, Tests und native Abnahme ausstehend; Sicherheitspfad unverändert.

## Zweiter Windows-Prüfstand und geführte Zuschnittvorbereitung

Workflow #16 (49422086860), Commit `07c9ce99ac28c93cb5575cc8cb683fe6a76af08f`: 60/60 Tests bestanden (44 Lib, 16 Binär), keine Compilerwarnungen, Windows-Build und Artefakt erfolgreich, kein Release. Nutzer meldet fehlende erzwungene Ausschnittwahl. Screenshots zeigen 2/3 vorbereitete Ausgaben und anschließend 3 erfolgreiche Exporte (News 1280×720, Karten 333×499, Filmcover 800×1200). Die Screenshots belegen keinen Export eines unbestätigten manuellen Zuschnitts; effektive Anpassungsmethoden und zwischenzeitliche Bedienung sind nicht dokumentiert. Quellcode sperrt unbestätigte manuelle Ausgaben bereits in readiness und preflight. Ursache der beobachteten Bedienung nicht abschließend belegt.

Nacharbeit: Hauptaktion bei offenen manuellen Ausgaben führt direkt zum nächsten Zuschnitt statt einer deaktivierten Konvertieren-Schaltfläche; nach Bestätigung folgt der nächste offene Zuschnitt, keine automatische Ausführung. Export zeigt tatsächliche Methoden und offene Zuschnitte je aktivem Profil; explizite profilweite Umstellung auf manuell bewahrt individuelle Overrides und gespeicherte Vorlagen. Profilbearbeitung bietet bewusstes Speichern und Übernehmen in den aktuellen Auftrag. Automatische Methoden bleiben gemäß F13 ohne Zuschnittpflicht. Zwei weitere Tests für Startblockade und profilweite Umstellung. Neue Windows-Abnahme erforderlich; F10/F16/U06 offen.

## Bewerbungsfassung – geführter Workflow

Ausgangscommit `7e8e299fcd47ac67017ce9c3f1dd07ed1b0b815f`: Windows-Lauf #17 (49424536508) erfolgreich, 62/62 Tests, keine Compilerwarnungen. Neue Anforderung: UI-Schritte verbindlich sequenzieren und die Anwenderführung nicht durch globale Konvertierung umgehen. Abschnitt 09 der Spezifikation ersetzt freie Navigation. Vier zusätzliche App-Regressionen: Schrittfolge/Pflichtzuschnitt, automatisches Überspringen und Verwaltungsrückkehr, kein Preflight aus früherer Station, erfolgreiche Vorprüfung ohne automatische Ausführung und Rückkehr verwirft Snapshot. Vorhandener Core und Updater unverändert. Sichtprüfung und neue Windows-Prüfung stehen aus. Keine Veröffentlichung.

UI-Nacharbeit: eine kompakte Zeile je Profil (Auswahl, tatsächliche Methode/Maße, offene Zuschnitte und kontextbezogene Anpassung), optionale Vorschau auch bei automatischen Aufträgen, paginierte vollständige Dateiliste mit geplantem Basisnamen, Abmessungen, Methode und Ziel. Bei Kollision bleibt die bestehende sichere Nummerierung maßgeblich; der Basisname ist keine Reservierung. Vorschau nutzt den verfügbaren Fensterbereich, Bilderband nur im Vorschau-Schritt. Keine neue Verarbeitungslogik.

Zwei weitere Entwicklerprüfungen: 2 echte temporäre PNG-Originale × 3 Profile, vier individuell bestätigte Ausschnitte, tatsächlicher Preflight/Export über die App-Zustandsmaschine, sechs pixelgenau gegen den direkten Originaltransform verglichene PNG-Ausgaben, vorhandene Zieldatei und Originalbytes unverändert; zusätzlich egui-Headless-Render aller sieben Ansichten in Deutsch/Englisch bei 760×560, 1120×760, 1920×1080 (42 Ansichten, Tessellierung, keine native Sichtprüfung). Insgesamt 68 vorgesehene Rust-Tests. Ausführung noch nicht nachgewiesen.

Letzte UI-Konsolidierung: im Zuschnitt gibt es genau eine vorwärtsführende Hauptaktion im Footer. Sie bestätigt den aktuellen Ausschnitt erst bei einer gültigen aktuellen kodierten Vorschau; ein veraltetes Vorschauergebnis sperrt die Bestätigung. Danach folgt automatisch der nächste offene Ausschnitt, nach dem letzten die separate Weiter-Aktion zur Prüfung. E2E-Test verwendet jetzt echte kodierte Vorschauen und dieselbe Bestätigungsaktion. Verwaltungs-/Ausgabeansichten zentriert auf maximal 1080 logische Pixel, Schrittleiste und Verwaltung kompakt in einer bei Bedarf umbrechenden Zeile. Prüflauf wird erneut für diesen Stand ausgelöst.

Einmaliger Windows-Prüfstand ausschließlich für die Bewerbungsfassung: Run 49426968815, Commit `09d27a8f206064cd52074c36af06a58516730393`, Testschritt erfolgreich (Gesamtbuild zum Zeitpunkt dieses Eintrags noch laufend). Finaler Quellstand `34f59b4ec31e8d098c7e593571eb1f585383c214`, Run 49427360295, Gesamtbuild und Log-Auswertung noch offen. Der nur auf eine Änderung der eigenen Workflow-Datei reagierende temporäre Prüfauslöser wird nach Registrierung beider Läufe entfernt; bestehender Release-Workflow, Versionsdatei und Produktquellen bleiben bei dieser Bereinigung unverändert. Kein Zeitplan, keine Release- oder Schreibberechtigung im Prüflauf.

## Entwicklerprüflauf #2 – Ergebnis

Run 49427360295, Quellcommit `34f59b4ec31e8d098c7e593571eb1f585383c214`: 44/44 Bibliotheks- und 24/24 Binärtests bestanden; E2E-Test mit sechs Ausgaben und Headless-Renderprüfung erfolgreich. Release-Build und portables Artefakt erfolgreich, kein Release. Eine identische Zukunftskompatibilitätswarnung in Test- und Release-Build (`float_literal_f32_fallback`, app.rs:1170). Explizite Typangabe `1.0_f32` korrigiert die Ursache ohne Änderung des effektiven Werts. Erneute Verifikation erforderlich; native Sichtprüfung offen.

## Entwicklerprüflauf #3 – technisches Abnahmeergebnis

15.12.2026: [Windows-Prüflauf 49428626568](https://github.com/RendoXar/ImageXar/actions/runs/49428626568), Quellcommit `884bc8c5f8f8e7d4b43747ea13ab74067ea01dcd`. 44/44 Bibliothekstests und 24/24 Anwendungstests bestanden, keine Fehler, keine Compilerwarnungen in Test- und Release-Build. E2E-Test mit zwei Originalen, drei Profilen, vier bestätigten Zuschnitten, sechs pixelgeprüften Ausgaben und unveränderten Originalen erfolgreich; Headless-Renderprüfung der 42 Ansichtskombinationen erfolgreich. Portables Artefakt 16828501057 (SHA-256 `8dd240aabfb4505f4e98a2abb5cfe3edfb17d05e145a50a8edd855d542c2b11a`). Main `96495a28e3573a21be37659e90f20a1c1e94c562` vor diesem reinen Dokumentationseintrag: die acht geprüften Produktdateien (app, theme, job, processing, preflight, execution, updater, Cargo.toml) byteidentisch mit dem geprüften Quellstand. Temporärer Prüfauslöser entfernt; kein Release. Technische Entwicklerabgabe erreicht. Native Darstellung, tatsächliche Bedienung und verbleibende praktische Abnahmekriterien sind nicht durch Headless-Rendering nachgewiesen; abschließende Sichtprüfung offen.

## Einmalige native Sichtprüfung – 15.12.2026

Neun Screenshots in 1120×760: Import einer 832×1248-WebP-Quelle, drei gespeicherte Fit-Profile, automatisches Überspringen des Zuschnitts, separate Auftragsprüfung und Freigabe. Danach Rückkehr zur Ausgabeauswahl, HP-Karten manuell umgestellt, 2/3 bereit, sichtbarer frei gewählter Ausschnitt mit Vorschau, Bestätigung, 3/3 bereit und Ergebnis 3 erfolgreich / 0 Fehler / 0 offen. Angezeigte Ausgaben 480×720 (News, Fit), 960×499 (Karte, manuell), 800×1200 (Filmcover, Fit). Original laut Ergebnis nicht verschoben; nummerierte Dateien angezeigt. Keine unabhängige Prüfung der realen Dateibytes oder gespeicherten Hochskalierungswahl anhand der Screenshots. Quellbreite 832 und Ausgabe 960 bedeuten tatsächliche Vergrößerung des manuellen Ausschnitts; bestehende Geometrie erlaubt dies nur bei aktivierter Hochskalierung. Kein Beleg für unzulässigen Upscale. Nicht sichtbar: Profilverwaltung, DPI, Tastatur, tatsächliche Archivierung und Wiederholung.

Sichtbare Mängel: fehlendes Häkchenglyph (Kästchen), 1 Bilder, Auftragsbereitschaft bereits im Importschritt, zu hohe Profilzeilen mit weggescrollter Überschrift, unterhalb der sichtbaren Vorschau liegende Regler/Metriken, repetitive Prüfung mit langen Dateinamen/Zielen, fehlende eindeutige Unterscheidung Zielgrenze/Resultat/Hochskalierung. Begrenzte Nacharbeit ohne neue Funktionen: Haken zeichnen, Kopf und Zusammenfassung bei Profilscroll festhalten, kompaktere Zeilen, Vorschauhöhe reduziert, konkrete Skalierungshinweise, Wiederholung von Quelle/Standardziel reduzieren, Namenskonflikte gruppieren mit individuellem Hinweis. Ein zusätzlicher Test für tatsächliche Vergrößerung, Fit und Pad. Keine Profilwerte geändert; erneute technische Prüfung erforderlich. Keine zweite native Sichtprüfung behauptet.

Nachprüfung des UI-Schliffs: Windows-Run 49520359501, Quellcommit `78d50139e1c35d9104068c46535d0f2800a54ff8`, 69 vorgesehene Tests. Prüfauslöser nach Registrierung entfernt. Ergebnis noch offen; kein Release.

## Abschluss der Bewerbungsarbeit

15.12.2026: Windows-Run [49520359501](https://github.com/RendoXar/ImageXar/actions/runs/49520359501), Quellcommit `78d50139e1c35d9104068c46535d0f2800a54ff8`: 44/44 Bibliotheks- und 25/25 Anwendungstests bestanden, keine Compilerwarnungen oder Compilerfehler, Release-Build und portables Artefakt erfolgreich. Artefakt 16868927773, SHA-256 `0cbd9edcbcbe8498a51e52746717c355b3cc828cd5205c2a76dd867a081da236`. Entwicklerabgabe abgeschlossen; die einmalige native Sichtprüfung wurde ausgewertet, die danach vorgenommenen optischen Änderungen sind automatisiert geprüft, aber nicht erneut nativ betrachtet. Keine vollständige praktische Abnahme aller 35 Kriterien behauptet. Kein Versionswechsel, kein Release; 0.7.0-Veröffentlichung bleibt eine ausdrückliche Entscheidung des Auftraggebers. Keine weitere Sichtprüfung im Rahmen der Bewerbungsaufgabe verlangt.
