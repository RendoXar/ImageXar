# ImageXar 0.7.0 / THE SEAMLESS UPDATE

**Compact. Consistent. Focused.**

Stand: 14.12.2026 · Freigegebene Konzeptphasen 01–05 · Implementierung und Abnahme offen.
Ausgangsbasis: [ImageXar 0.6.1](https://github.com/RendoXar/ImageXar/commit/6d222e0e1e6ecee453b5a87ca0998a444c235b3e).

Diese Spezifikation beschreibt das vereinbarte Ziel, nicht bereits vorhandene Funktionen. Sie dient als verbindliche Referenz für Implementierung und Audit. Technische Konkretisierungen und offene Detailentscheidungen sind unten ausdrücklich gekennzeichnet.

English summary: This is the agreed German design and functional specification for the planned 0.7.0 milestone, not a released feature list. It covers shared job state, independent outputs, manual crop confirmation, preflight, safe execution and retry, and the seamless interface. Existing safety and storage contracts remain binding.

## 00 / Unveränderte Grundlagen

- [RENDOXAR // SEAMLESS UI](https://github.com/RendoXar/RendoXar/blob/95518ebb3dd48c91acdf82ae9c59ba9f3de60288/docs/XAR-SEAMLESS-UI.md), Konzept E.
- [Xar Function Logic](https://github.com/RendoXar/RendoXar/blob/95518ebb3dd48c91acdf82ae9c59ba9f3de60288/docs/XAR-FUNCTION-LOGIC.md): gemeinsamer Arbeitszustand statt unabhängiger Menülogik.
- [Updater Standard](XAR-UPDATER-STANDARD.md), [Updater Audit](XAR-UPDATER-AUDIT.md), [Clean Storage](XAR-CLEAN-STORAGE.md) und bestehender Originalschutz.
- Eigenständige portable Windows-Anwendung, lokale Bildverarbeitung, vorhandenes Rust-/egui-/eframe-Fundament. Funktionierende Bildverarbeitung wiederverwenden. Keine neue Engine, kein Launcher, keine Datenbank, kein neues UI-Framework, keine zusätzlichen Abhängigkeiten als Selbstzweck.
- Vorhandene Formate, EXIF-Ausrichtung, Metadatenentfernung und dokumentierte Grenzen bleiben erhalten: 64 MiB pro Quelle, 12.000 px je Seite, 80 MP, 1.000 Bilder pro Stapel. Keine unbeabsichtigte Änderung vorhandener Profile oder Benutzerdaten.
- Keine automatische Veröffentlichung. Native Abnahme unter Windows vor Freigabe des Releases; bestehender Release-Workflow bleibt erhalten.

## 01 / Funktionsarchitektur

| Ebene | Verantwortung |
| --- | --- |
| Programm | Sprache, Update-Optionen, Standard-Zielordner, Originalordner, dauerhaft gespeicherte Profile und bestehende Voreinstellungen |
| Auftrag | Importierte Originale, aktive Profile, Einzel-/Mehrfachmodus, temporäre Anpassungen, Archivierungsentscheidung, Ausführung und Abbruch |
| Ausgabe | Eigene Abmessungen, Anpassungsmethode, Hochskalierung, Format, Qualität, Hintergrund, Ziel, Namenszusatz, manueller Ausschnitt und Verarbeitungszustand |

Ein Profil ist eine dauerhafte Vorlage, der Auftrag eine unabhängige Arbeitskopie. Temporäre Änderungen überschreiben das gespeicherte Profil nicht. Eine dauerhafte Änderung erfolgt ausdrücklich in Profile. Die individuelle Direktausgabe bleibt verfügbar.

Jede Kombination aus Original und aktivem Ausgabeprofil ist eine eigene geplante Ausgabe. Zwei Bilder und drei aktive Profile ergeben sechs Ausgaben. Alle Ausgaben werden direkt aus dem jeweiligen unveränderten Original berechnet, niemals aus einem vorangegangenen Export. Profilreihenfolge darf die Bildinhalte und Abmessungen nicht verändern.

Einzelausgabe enthält genau eine aktive Ausgabevorlage; Mehrfachausgabe enthält die ausgewählte Menge. Die bisherige getrennte Auswahl beider Modi bleibt erhalten. Neue gespeicherte Profile werden nicht automatisch aktiviert. Nur die aktive Menge wird verarbeitet.

## 02 / Menüorganisation und Zusammenspiel

| Menü | Hauptaufgabe | Enthält |
| --- | --- | --- |
| Bilder / Images | Quellmaterial | Dateien/Ordner, Drag-and-drop, optionale Unterordner, Liste, Auswahl, Dateiinformationen, aus Liste entfernen |
| Vorschau / Preview | Ergebnis und Zuschnitt | Original und tatsächlich kodierte Ausgabe, Auswahl aktiver Ausgabe, manuelle Ausschnitte, Bestätigung, Maße, Dateigrößen, Ersparnis |
| Export | Aktueller Auftrag | Einzel-/Mehrfachausgabe, aktive Profile, temporäre Anpassungen, Archivierung, Anzahl und Vollständigkeit |
| Profile / Profiles | Dauerhafte Vorlagen | Anlegen, bearbeiten, löschen, Maße, Anpassung, Hochskalierung, Format, Qualität, Hintergrund, Zielordner und Namenszusatz |
| Ordner / Folders | Standard-Speicherorte | Ziel- und Originalordner, Verfügbarkeit, kurze Anzeige mit vollständigem Pfad bei Bedarf |

Programmeinstellungen bleiben über das Zahnrad zugänglich. Konvertieren ist eine globale Hauptaktion. Prüfung und Ergebnisse sind kontextbezogene Ansichten, keine zusätzlichen permanenten Hauptmenüs. Der Auftragsstatus öffnet die Prüfung; ein Problem führt unmittelbar zum betroffenen Bild und Profil oder zum zuständigen Einstellungsbereich.

Die Menüs sind Ansichten desselben Auftrags. Menüwechsel verändern keine Auswahl, keinen Zuschnitt und keine temporäre Einstellung. Bilderband und Bildliste verwenden dieselbe Auswahl. Entfernen aus der Liste löscht niemals eine Quelldatei.

| Aktion | Wirkung |
| --- | --- |
| Bild hinzufügen | Neue Ausgaben nur für dieses Bild vorbereiten |
| Profil aktivieren/deaktivieren | Nur zugehörige Ausgaben in den Auftrag aufnehmen/entfernen |
| Zuschnitt ändern | Nur betroffene Bild-/Profilkombination neu prüfen und anzeigen |
| Temporäre Qualität/Format ändern | Betroffene Ausgabe neu berechnen; andere Ausgaben und gespeichertes Profil unverändert |
| Zielgröße ändern | Betroffene Geometrie erneut prüfen |
| Hochskalierung ändern | Nur betroffene Ausgabe(n) dieser Konfiguration neu prüfen |
| Profil bearbeiten | Dauerhafte Vorlage ändern; keine stille Überschreibung aktueller Arbeitskopien |
| Menü wechseln | Zustand erhalten |

Der übliche Ablauf bleibt kurz: Bilder importieren, Ausgabeprofile wählen, erforderliche Zuschnitte vorbereiten, konvertieren. Profile und Ordner sind keine Pflichtstationen für jeden Auftrag. Automatische Aufträge benötigen keine manuelle Zuschnittbestätigung.

## 03 / Größen-, Skalierungs- und Zuschnittlogik

Hochskalierung ist eine Erlaubnis, kein Befehl. Sie gilt ausschließlich für die betreffende Ausgabe. Zielmaße sind keine globalen Einstellungen. Beispiele wie 640 × 360, 800 × 1200 oder 3440 × 1440 sind Testdaten, keine neuen festen Profilvorgaben.

| Methode | Ergebnis und Verhalten ohne Hochskalierung |
| --- | --- |
| Originalgröße | Originalabmessungen; keine Größenanpassung. Format/Kompression weiterhin unabhängig. |
| Einpassen | Vollständiges Bild, proportionales Seitenverhältnis; Zielbreite und -höhe sind Obergrenzen. Kleinere tatsächliche Ausgabe zulässig. |
| Automatischer Zuschnitt | Zentrierter Ausschnitt mit exaktem Zielseitenverhältnis und Zielmaßen; sperren, wenn Vergrößerung notwendig, aber verboten. |
| Manueller Zuschnitt | Nutzer wählt Bildbereich im festen Zielseitenverhältnis; exakte Zielmaße; ohne ausreichende Ausschnittpixel oder erlaubte Vergrößerung nicht bereit. |
| Auffüllen | Bild proportional einpassen und mit Hintergrundfarbe auf exakte Zielmaße ergänzen. Rand darf Zielgröße auch ohne Bildvergrößerung erreichen. |

Keine Verzerrung, keine heimliche Änderung der Zielmaße, keine automatische Freigabe verbotener Hochskalierung. Die tatsächliche Größe des ausgewählten Bildbereichs zählt, nicht nur die Größe des Originals. Vorschau, Größenprüfung und Export müssen dieselben Regeln benutzen. Originalgröße ignoriert nicht relevante Skalierungsfelder. Format- und Qualitätsgrenzen bleiben erhalten.

Manueller Zuschnitt wird je Original und Ausgabeprofil unabhängig festgelegt und ausdrücklich bestätigt. Auch ein bewusst gewählter mittiger Zuschnitt kann bestätigt werden. Ein nicht bestätigter Standardausschnitt ist niemals ein gültiger manueller Auftrag. Der Nutzer sieht, welche Ausschnitte fehlen.

| Änderung | Bestätigung |
| --- | --- |
| Menü-/Bild-/Ausgabewechsel | Erhalten |
| Format, Qualität, Zielordner | Erhalten |
| Zielgröße bei gleichem Seitenverhältnis | Ausschnitt erhalten, Größe erneut prüfen |
| Neues Zielseitenverhältnis | Erneute Bestätigung erforderlich |
| Ausschnitt manuell verändern | Erneute Bestätigung erforderlich |
| Original ersetzen/verändern | Alte Bestätigung nicht mehr gültig |

Bei einem Größenkonflikt bleibt die betroffene Ausgabe gesperrt. Nutzer kann Ausschnitt vergrößern, Zielmaße oder Methode bewusst ändern, Hochskalierung ausdrücklich für diese Ausgabe erlauben oder das Profil aus dem Auftrag nehmen.

## 04 / Auftrag, Prüfung, Ausführung und Sicherheit

### 04.1 Zustände

Leerlauf → Vorbereitung → Bereit → Verarbeitung → Abgeschlossen.
Der Zustand wird automatisch ermittelt. Ausgaben besitzen einen individuellen Prüf-/Verarbeitungszustand (z. B. Zuschnitt fehlt, Größenkonflikt, bereit, läuft, erfolgreich, fehlgeschlagen, nicht ausgeführt). Abgeschlossen bedeutet nicht zwangsläufig erfolgreich. Änderungen in der Vorbereitung machen betroffene Prüfungen erneut erforderlich.

### 04.2 Vorabprüfung

Vor Ausführung alle vorhersehbaren Konflikte prüfen: vorhandene und lesbare Originale, mindestens eine aktive Ausgabe, zulässige/erreichbare Maße, erlaubte Skalierung, bestätigte manuelle Ausschnitte, vorhandene und beschreibbare Ziele, gültige Dateinamen, Namenskonflikte, gültiges getrenntes Originalarchiv, sofern gewählt, und geschätzter Speicherbedarf. Speicherplatzprüfung ist keine Garantie für spätere Schreibvorgänge; unbekannte Werte nicht als gesichert darstellen.

Kein Export vor vollständiger Vorbereitung. Prüfung zeigt betroffene Originale/Ausgaben und verständliche Abhilfe. Bei vollständig automatischen Profilen keine unnötigen Pflichtschritte. Zielordner und Dateiänderungen unmittelbar vor tatsächlicher Verwendung erneut prüfen; Laufzeitfehler bleiben möglich.

Archivierung bleibt optional, standardmäßig aus bei neuen Einstellungen, mit bestehender expliziter Bestätigung je Stapel und Anzeige der Speicherorte. Kein Überschreiben vorhandener Dateien. Bestehende sichere Namensnummerierung bleibt erhalten; Konflikte müssen nachvollziehbar sein.

### 04.3 Laufender Auftrag

Beim Start eine unveränderliche Kopie der geprüften Auftragskonfiguration verwenden. Navigation, Status und Ergebnisansicht bleiben erreichbar. Änderungen an Bildliste, Profilen, Zuschnitten, Zielordnern und übriger Auftragskonfiguration während der Verarbeitung sperren. Konfliktbehaftete Wartungsaktionen und Updates erst nach Abschluss. Abbruch verfügbar, keine neue Ausgabe nach erkanntem Abbruch beginnen; laufende Arbeit sicher beenden.

Fortschritt nach abgearbeiteten Ausgaben und Originalen darstellen; erfolgreiche, fehlgeschlagene, ausstehende und abgebrochene Ausgaben unterscheiden. Fehler nicht als Erfolg zählen. Prozentwert ist bearbeiteter Anteil, keine Restzeitprognose. Archivierungsstatus getrennt erfassen.

### 04.4 Ergebnisse und Originalschutz

Alle Ausgaben werden einzeln verifiziert; erfolgreiche Dateien bleiben bei Teilfehler oder Abbruch erhalten. Fehler pro Original und Profil verständlich melden. Weitere Originale bearbeiten, soweit kein grundlegender Fehler oder Abbruch entgegensteht.

Ein Original darf erst archiviert werden, wenn **alle** vorgesehenen Ausgaben dieses Originals erfolgreich geschrieben und geprüft sind. Bestehende bytegenaue Prüfung der Originalkopie und Quellprüfung vor Entfernung erhalten. Bei Fehler, fehlender Ausgabe, nicht bestätigter Archivierung oder rechtzeitigem Abbruch Original behalten. Bei Archivierungsfehler Erfolg der Exporte getrennt vom Fehler der Archivierung anzeigen. Keine ungeprüfte Wiederherstellungsbehauptung bei Absturz oder Stromverlust. Keine fremden Dateien oder Ordner bereinigen.

### 04.5 Gezielte Wiederholung

Fehlgeschlagene Ausgaben des aktuellen Auftrags gezielt erneut verarbeiten, nicht alle erfolgreichen Exporte neu erzeugen. Ursache beheben und betroffene Voraussetzungen erneut prüfen. Original und zuvor erfolgreiche Ausgaben müssen vor einer ausstehenden Archivierung wieder verifiziert werden. Keine Archivierung aufgrund alter Erfolgsmeldungen allein.

Wiederholung bleibt auf den aktuellen Auftrag im Arbeitsspeicher beschränkt. Keine Datenbank, keine persistente Auftragshistorie, keine neue Wiederherstellungsengine. Bereits archivierte Originale nicht unbemerkt erneut verarbeiten. Bei geänderten oder fehlenden Quellen bzw. erfolgreichen Ausgaben muss der Zustand neu bewertet und die sichere Fortsetzung erklärt werden; keine stillschweigende Erfolgsmeldung.

## 05 / SEAMLESS UI – endgültige Designrichtung

- Bestehendes X-Logo, Produktname, dezente Version und eigene rahmenlose Fenstersteuerung erhalten.
- Durchgängige Graphitfläche; keine harten Trennlinien zwischen Header, Navigation, Arbeitsfläche, Bilderband und Footer; Rahmen nur bei funktionaler Notwendigkeit.
- Schmale horizontale Textnavigation: Bilder, Vorschau, Export, Profile, Ordner. Kleiner cyanfarbener Aktivindikator, keine großen Navigationsbuttons.
- Eine flexible Arbeitsfläche, keine permanenten Seitenleisten.
- Vorschau Original/Ausgabe nebeneinander, aktive Ausgabe wählbar, echte Maße und Dateigrößen, interaktiver Zuschnitt mit eindeutiger Bestätigung.
- Horizontales Bilderband für schnelle Auswahl, bei vielen Bildern horizontal scroll-/navigierbar. Bildliste und Band teilen denselben Zustand.
- Auftragsstatus (z. B. 3/6 bereit) öffnet Prüfung; Klick auf Konflikt springt zur konkreten Korrektur. Keine unnötige Suche in Menüs.
- Integrierter Footer: / by RendoXar, Einstellungen, Status, Hauptaktion Konvertieren. Cyan gezielt auf Hauptaktion und aktive Navigation beschränken; Statusfarben semantisch verwenden.
- Programmeigene Profilbearbeitung, Einstellungen und Bestätigungen zentriert im Hauptfenster; native Dateiauswahl bleibt zulässig.
- Kompakte Fenster zuerst: Vorschau passt sich an, umfangreicher Inhalt scrollt; Navigation, Status und Hauptaktion bleiben erreichbar. Lesbare Texte, ausreichende Klickflächen, sichtbarer Tastaturfokus. Deutsche und englische Oberfläche prüfen.
- Kein Pflichtassistent, keine verschachtelte Navigation, keine zusätzlichen dauerhaften Fenster für einzelne Einstellungen.

Die interaktiven Chat-Konzeptentwürfe waren Demonstrationen mit Beispieldaten, keine echte Dateiverarbeitung. Pixelgenaue Mindestfenstergröße und native Darstellung werden erst in der Implementierung und Windows-Abnahme bestimmt.

## 06 / Technische Konkretisierungen und offene Detailentscheidungen

Die folgenden Punkte dienen der sicheren Umsetzung des vereinbarten Verhaltens, nicht der Erweiterung des Funktionsumfangs.

- Bestehende Einstellungen aus 0.6.1 ohne Datenverlust laden. Temporäre Auftragsänderungen, Ausschnitte und Ergebnisdaten nicht dauerhaft speichern. Bisherige dauerhaft gespeicherte Einstellungen bleiben nutzbar.
- Identität von Bild und Profil muss stabil genug sein, damit Löschen/Sortieren keine fremden Zuschnitte oder Ergebnisse zuordnet. Interne Datenstruktur bleibt Implementierungsentscheidung.
- Voransicht und Validierung dürfen keine veralteten Ergebnisse für eine andere Bild-/Profilkombination anzeigen. Ungültige Vorschau kenntlich machen. Vorschauarbeit darf bei großen Stapeln nicht alle vollständigen Bilder gleichzeitig im Speicher halten.
- Technisch auszuarbeiten: Quelle und erfolgreiche Ausgabe für die Wiederholung zuverlässig identifizieren; bei Konflikten keine alte Bestätigung übernehmen. Wenn eine zuvor erfolgreiche Datei fehlt oder verändert ist, sichere Neubewertung statt unbemerkter Archivierung. Konkrete Wiederholungsführung bei geänderten Einstellungen/Dateien und reinen Archivierungsfehlern im Audit prüfen.
- Genaue UI für temporäre Anpassungen (profilweit im Auftrag bzw. für eine einzelne Ausgabe), bewusste Übernahme einer geänderten dauerhaften Vorlage in einen bestehenden Auftrag, Behandlung deaktivierter und erneut aktivierter Ausgaben, Mindestfenstergröße/DPI und konkrete Speicherabschätzung sind Implementierungsdetails, die vor Abnahme geprüft werden. Keine stille Änderung von Arbeitskopien, Verlust bestätigter Ausschnitte oder automatische Archivierung als Abkürzung.

## 07 / Verbindliche Abnahmematrix

Alle folgenden Prüfungen stehen noch aus. Automatisierbare Verarbeitungs- und Zustandsprüfungen durch Rust-Tests abdecken; native Bedienung und visuelle Darstellung praktisch unter Windows prüfen. Testdateien isolieren, keine produktiven Originale gefährden. Dokumentation und tatsächliches Verhalten müssen übereinstimmen.

| ID | Prüffall | Erwartung |
| --- | --- | --- |
| F01 | 2 Originale, 3 Profile | 6 unabhängige Ausgaben aus Originalen |
| F02 | Profile in anderer Reihenfolge | Gleiche Bildinhalte und Maße je Ausgabe, kein Kettenexport |
| F03 | Einzelausgabe ↔ Mehrfachausgabe | Jeweilige Auswahl bleibt erhalten, nur aktive Menge läuft |
| F04 | Temporäre Qualitätsänderung | Nur betroffene Ausgabe(n), gespeicherte Vorlage und andere Profile unverändert |
| F05 | Profil neu anlegen/bearbeiten/löschen | Keine automatische Aktivierung, keine falsche Zuordnung oder stille Auftragsänderung |
| F06 | Bild hinzufügen/entfernen, Menüwechsel | Bestehende nicht betroffene Ausgaben erhalten, keine Löschung auf Disk |
| F07 | Drei Profile mit unterschiedlichen Zielmaßen, Hochskalierung nur bei Wallpaper erlaubt | Karte und Filmcover bleiben unabhängig; Wallpaper allein darf bei Bedarf vergrößern |
| F08 | Alle fünf Anpassungsmethoden, kleine/große Originale | Definierte Maße, Verhältnis und erlaubte Skalierung eingehalten |
| F09 | Manueller Ausschnitt kleiner als Ziel, Hochskalierung aus | Gesperrt, klare Abhilfe |
| F10 | 2 Bilder × 2 manuelle Profile | Vier unabhängige Zuschnitte; Start erst nach vier gültigen Bestätigungen |
| F11 | Zuschnitt/Verhältnis/Quelle ändern | Betroffene Bestätigung ungültig, andere bleiben erhalten |
| F12 | Qualität/Format/Ziel oder gleiche Zielratio ändern | Ausschnitt erhalten, nötige Prüfungen aktualisiert |
| F13 | Automatischer Stapel ohne Konflikt | Kein erzwungener Zuschnitt oder Pflichtmenü |
| F14 | Schnellwechsel Bild/Profil bei laufender Vorschau | Keine fremde oder veraltete Vorschau als aktuell |
| F15 | Fehlende/defekte/zu große Quelle, ungültige Maße, Ziel fehlt | Vorhersehbarer Konflikt blockiert; Problem eindeutig angezeigt |
| F16 | Klick auf offenen Zuschnitt/Größenkonflikt | Richtige Bild-/Profilkombination oder zuständige Korrektur |
| F17 | Namenskollisionen, gemeinsame Ziele, individuelle Profilziele | Kein Überschreiben, korrekte Zielauflösung und verständliche Ergebnisse |
| F18 | Ungültiger Archivordner / Archivierung aus / Bestätigung abgelehnt | Kein unzulässiges Verschieben |
| F19 | Verarbeitung läuft, Versuch Auftrag zu verändern | Mutation gesperrt, Navigation/Abbruch möglich |
| F20 | Mehrfachverarbeitung | Fortschritt nach Ausgaben, Erfolge und Fehler separat |
| F21 | Zweite Ausgabe fehlerhaft | Erste bleibt erhalten, Original bleibt unverändert |
| F22 | Alle Ausgaben erfolgreich und Archiv bestätigt | Erst Verifikation, dann geprüfte Originalverschiebung |
| F23 | Abbruch vor bzw. zwischen Ausgaben | Kein neuer Export nach erkanntem Abbruch; Original nicht voreilig entfernen |
| F24 | Archivschreibfehler/Quelländerung/Exportänderung | Kein ungeprüfter Verlust, klare Rückmeldung |
| F25 | Wiederholung nur fehlgeschlagener Ausgaben | Keine unnötige Neuverarbeitung oder Duplikate erfolgreicher Dateien |
| F26 | Wiederholung nach Änderung/Verlust einer erfolgreichen Ausgabe oder Quelle | Erneute Prüfung, keine unzulässige Archivierung |
| F27 | Wiederholung erfolgreich mit ausstehendem Archiv | Alle vorgesehenen Ausgaben erneut verifiziert vor Originalentfernung |
| F28 | Migration 0.6.1 / Neuinstallation / Einstellungsreset | Profile und Einstellungen korrekt erhalten bzw. zurückgesetzt; keine Bilddateien gelöscht |
| F29 | Clean Storage und Update-Sicherheit | Keine neuen dauerhaften Daten; vorhandene Schutzverträge und Tests intakt |
| U01 | Normale und kleinste unterstützte Fenstergröße, beide Sprachen, übliche DPI | Kein Abschneiden, Navigation/Status/Hauptaktion erreichbar |
| U02 | Leere Liste, viele Bilder/Profile, lange Namen/Pfade | Sinnvolle Anzeige, Scrollen, verständliche leere Zustände |
| U03 | Header/Navigation/Bilderband/Footer | Durchgängige Fläche, kompakte Navigation, keine harten Trenner oder dauerhaften Seitenleisten |
| U04 | Vorschau/Profil-/Systemdialog/Sicherheitsabfrage | Lesbar, funktional, zentriert, korrekter Fokus und Zustand nach Schließen |
| U05 | Maus/Tastatur, Fenstersteuerung und Konfliktsprünge | Eindeutige Bedienung, sichtbarer Fokus, keine ungewollte Aktion |
| U06 | Vollständiger realer Arbeitsablauf HP – Karte und HP – Filmcover, optional Wallpaper | Freie unabhängige Ausschnitte, korrekte Profilgrößen, nachvollziehbare Resultate |

## 08 / Meilenstein und Release-Gate

- [x] Phase 01 – Funktionsarchitektur konzeptionell freigegeben.
- [x] Phase 02 – Menüorganisation konzeptionell freigegeben.
- [x] Phase 03 – Größen-, Skalierungs- und Zuschnittlogik konzeptionell freigegeben.
- [x] Phase 04 – Arbeitsabläufe, Auftragsprüfung, Sicherheit und gezielte Wiederholung konzeptionell freigegeben.
- [x] Phase 05 – SEAMLESS UI als Designrichtung und Gesamtkonzept abgestimmt.
- [ ] Phase 06 – Implementierung, einschließlich Migration und gezielter Tests.
- [ ] Phase 07 – Gesamtaudit, native Windows-Abnahme, dokumentierte Ergebnisse und offene Grenzen.
- [ ] Phase 08 – Version 0.7.0, geprüfter Windows-Build, Release-Entwurf, ausdrückliche Veröffentlichung.

Implementierungsreihenfolge: erst gemeinsame Auftrags-/Ausgabelogik und Validierung, dann Navigation und Oberfläche daran anbinden, anschließend Ergebnis-/Wiederholungslogik und Integrationstests. Vorhandene Sicherheitsmechanismen nicht ersetzen, wenn keine Änderung nötig ist. Keine Veröffentlichung allein aufgrund dieses Dokuments.

## 09 / Freigegebene Änderung: geführter Arbeitsablauf (Bewerbungsfassung)

Die Entscheidung aus der Produktbesprechung ersetzt die bisherige freie Hauptmenü-Navigation und die globale Konvertierungsaktion in Abschnitten 02 und 05. Verarbeitung, Originalschutz, unabhängige Ausgaben und vorhandene Qualitätsregeln bleiben bindend. Der Auftrag besitzt eine lineare, rückwärts korrigierbare Folge: Bilder → Ausgaben → notwendige Zuschnitte → Prüfung → Ergebnisse. Automatische Ausgaben überspringen die Zuschnittstation; manuelle Bestätigungen sind weiterhin pro Bild und Profil erforderlich. Rückwärtsnavigation verwirft den geprüften Snapshot, nicht unveränderte Zuschnitte. Profile und Speicherorte sind Verwaltung mit Rückkehr zum Auftrag. Konvertieren erscheint ausschließlich nach erfolgreicher Vorabprüfung; auch eine Prüfung ohne Hinweise startet niemals selbst den Export. Archivierung benötigt die separate ausdrückliche Zustimmung. Keine neuen Abhängigkeiten, kein zweiter Schnellmodus, keine neue Engine. Abnahme durch Entwicklerprüfungen und abschließende native Sichtprüfung; kein automatisches Release.
