# DESIGN.md: Fog of Command

## Idee in einem Satz
Du bist die Einsatzzentrale: Du planst, briefst und führst per Funk, und du weißt nie ganz sicher, was draußen passiert.

## Säulen
1. **Unsicherheit:** Informationen sind unvollständig, verspätet oder falsch.
2. **Planung zahlt sich aus:** Ein guter Plan verhindert Chaos.
3. **Funkdisziplin:** Der Kanal ist knapp. Wer alles fragt, blockiert die wichtige Meldung.
4. **Verantwortung:** Abbrechen ist eine legitime und manchmal die beste Entscheidung.

## Spielablauf
| Phase | Spieler tut | Ergebnis |
|---|---|---|
| 1. Auftrag | Ziel, Zeitfenster, Einsatzregeln lesen | Rahmen |
| 2. Aufklärung | Begrenzte Punkte auf Drohne, Informant, Beobachtung verteilen | Lagebild mit Verlässlichkeit |
| 3. Planung | Trupps, Ausrüstung, Routen, Phasenlinien, Codewörter, Ausweichplan | Einsatzplan |
| 4. Briefing | Prioritäten und Verhalten bei Feindkontakt festlegen | Wie selbstständig die Trupps handeln |
| 5. Durchführung | Echtzeit mit Pause: Meldungen bewerten, nachbriefen, umplanen | Verlauf |
| 6. Nachbesprechung | Wahrheit und eigenes Lagebild im Replay vergleichen | Lerneffekt, Bewertung |

## Kernsysteme

### Informationen
Jede Information hat Quelle, Zeitstempel und Verlässlichkeit (bestätigt, wahrscheinlich, unklar). Auf der Karte verblassen alte Kontakte.

### Funk
- Befehle werden aus Bausteinen gebaut: **Empfänger + Aktion + Ort + Bedingung**
- Beispiel: "Adler, vorrücken, Punkt Blau, auf Codewort Anker"
- Jeder Funkspruch belegt den Kanal für einige Sekunden.
- Störungen können Meldungen verstümmeln. Wichtige Befehle müssen quittiert werden.

### Trupps
- Werte: Stress, Ausdauer, Erfahrung, Vertrauen in die Führung
- Hoher Stress führt zu knappen, ungenauen Meldungen.
- Widersprüchliche Befehle senken das Vertrauen.
- Ohne Funkkontakt handeln Trupps nach dem Briefing.

### Bewertung
Auftrag erfüllt, eigene Leute sicher, Zivilisten geschützt, Einsatzregeln eingehalten, Zeit.

## Optik und Bedienung
- Stil: nüchterner Gefechtsstand, dunkel, wenig Schmuck
- Layout: Karte in der Mitte (ca. 60 %), Funkprotokoll rechts, Trupps links, Uhr und Phase oben, Befehlsbaukasten unten

| Zweck | Farbe |
|---|---|
| Hintergrund | `#0E1311` |
| Flächen | `#18201C` |
| Text | `#D8E2DC` |
| Eigene Trupps | `#4DA3FF` |
| Gegner | `#FF5C5C` |
| Unbekannt | `#F2C14E` |
| Zivilisten | `#8FD694` |

- Schrift: Monospace für Funk und Zeiten, serifenlos für den Rest
- Status immer mit Symbol **und** Farbe
- Tastatur: Leertaste pausiert, Zahlen wählen Trupps
- Ton: Funkrauschen und Quittungstöne, keine Dauermusik

## Meilensteine
| # | Inhalt | Fertig, wenn |
|---|---|---|
| M1 | Simulation im Terminal: ein Trupp, Wegpunkte, Meldungen | Tests zeigen deterministischen Verlauf |
| M2 | Tauri-Fenster mit Karte und Funkprotokoll | Trupp lässt sich per Befehl bewegen |
| M3 | Lagebild: Gegner, Verlässlichkeit, verspätete Meldungen | Spieler kann sich nachvollziehbar irren |
| M4 | Planungsphase und eine komplette Mission | Von Auftrag bis Nachbesprechung spielbar |
| M5 | Stress, Funkstörungen, Replay | Zwei Durchläufe fühlen sich verschieden an |
| M6 | Hauptmenü, Tutorial-Mission, Story-Rahmen | Ein neuer Spieler startet das Spiel, lernt im Training alle Bedienelemente ohne Erklärung von außen und spielt danach "Nightlight" mit Story-Einbettung bis zum Epilog |
| M7 | Gegner ausschalten (Takedown) | Trupps können Gruppen leise überwältigen (sie pirschen sich bis auf Reichweite heran, die Karte zeigt den Ring), laut gilt je nach Einsatzregel als Verstoß |
| M8 | Kampagne mit Basisbau, Region und Einsätzen aus dem Seed | Neue Kampagne starten, Basis ausbauen, Einheiten kaufen, generierte Einsätze spielen, bis alle Außenposten genommen sind |
| M9 | Front und Gegenangriffe | Kampfgruppen ziehen auf der Karte, die Front verschiebt sich, Miliz schlägt zurück; Gefechte automatisch oder selbst geführt; Kampagne kann gewonnen und verloren werden |
| M10 | Gefechte selbst führen | Gefechtseinsätze (Sektor nehmen/halten) mit abstraktem Abnutzungskampf; Auto-Gefechte über dieselbe Sim |
| M11 | Vorlagen und Ausrüstung (Start nach N3) | Zwei unterschiedlich ausgerüstete Verbände kämpfen und marschieren messbar anders (noch ohne Klettern) |
| M12 | Seile und Höhe | Ein Seiltrupp nimmt eine Festung über die Mauer, der Bot schafft das schneller als ohne Seile (braucht Mauern und Wegfindung) |
| M13 | Nachschub und Depots | Ein abgeschnittener Verband wird spürbar schwächer, ein Vorwärtsdepot ist eine echte Entscheidung |
| M14 | Konfliktkarte Valdora | Ein Konflikt über mehrere Bezirke ist von Anfang bis Ende spielbar |
| M15 | Miliz mit Plan | Die Miliz findet eine schwache Stelle, und man hätte es vorher ahnen können |
| M16 | Veteranen | Einheiten sammeln Erfahrung, können ausfallen |
| M17 | Luft und See | steuerbare Luft- und Seeeinheiten |
| M18 | Wetter, Tag/Nacht, sichtbarer Basisbau | |

## Rahmen und Story (ab M6)
Fiktives Bergland **Valdora**, elf Monate nach einem Waffenstillstand; Schmugglernetze füllen die Lücke. Der Spieler ist die neue Einsatzleitung ("Control") der **Task Unit Lantern**, einer kleinen Rettungseinheit unter internationalem Mandat. Truppführer: Sgt. Ida Brandt (Eagle, erfahren), Cpl. Theo Lindqvist (Viper, frisch). Ausbilder: Maj. Okoro, Rufname "Range". Ablauf: Intro → Training "Dry Run" (endet mit "This is real") → "Nightlight" → Epilog je Ergebnis. Die Story-Einsätze sind frei wählbar, nichts wird freigeschaltet. Die Kampagne (M8) ist ein eigener Modus daneben. Ton: nüchtern, ohne Heldenpathos.

Gesamtbewertung in einem Wort: Commendation, Satisfactory, Under Review (auch sauberer Abbruch), Inquiry (gescheitert oder Einsatzregel verletzt).

## Erste Mission: "Nachtlicht"
Eine entführte Ingenieurin (Dr. Lena Aric, Chefingenieurin des Kaltbach-Staudamms) wird in einem abgelegenen Gehöft in einem fiktiven Land vermutet. Zwei Trupps, eine Drohne mit begrenzter Flugzeit, 40 Minuten bis zum Morgengrauen. Der Informant liegt bei einem Detail falsch.

## Kampagne (ab M8)
Kurswechsel: Neben Training und Story-Einsätzen gibt es eine **Kampagne**. Lantern baut eine Vorwärtsbasis in einer Region von Valdora auf. Die Führung per Funk bleibt der Kern; neu ist, was zwischen den Einsätzen passiert.

- **Region aus dem Seed:** 20 × 14 Felder à 1 km (Meer im Westen, Berge im Osten, dazwischen Küste, Ebene, Wald, Hügel). Basis an der Küste. 7 feindliche Außenposten (Lager, Depot, Radarstation, Hafen, Flugfeld, zuletzt eine Festung), je weiter weg, desto stärker (Stärke 1 bis 5). Gleicher Seed, gleiche Region.
- **Nebel auch hier:** Die Stärke eines Postens sieht der Spieler nur als Spanne (z. B. 2 bis 4). Mit Radar wird sie genau.
- **Credits:** Start mit 600 (leicht 800, schwer 450). Einnahmen: jeden Morgen Mandatsgeld (50, leicht 70, schwer 40) plus 25 pro genommenem Posten, dazu die Belohnung eines genommenen Postens (gespielt: mal Urteil, Commendation 100 %, Satisfactory 75 %, Under Review 40 %, Inquiry 25 %; automatisch: 60 %).
- **Gebäude (Stufen):** Gefechtsstand (2/3/4 Einheiten pro Einsatz), Kaserne (Schützentrupp; Stufe 2 Aufklärer), Fahrzeughalle (Radpanzer; Stufe 2 Kampfpanzer), Hubschrauberlandeplatz (Luftlandetrupp), Hafen (Bootstrupp), Flugfeld (Aufklärungsflugzeug "Hawk" in jedem Einsatz), Radar (mehr Aufklärungspunkte, klarerer Funk, genaue Stärke), Feldlazarett (weniger Stress).
- **Einheiten:** Jede Klasse ist im Einsatz ein Trupp mit eigenen Werten: Tempo, Sicht, Stressfaktor, **Lautstärke** (Anteil der feindlichen Entdeckungsreichweite) und **Takedown-Bonus**. Panzer: stark, aber weithin zu hören. Aufklärer: leise, sehen weit, schwach im Zugriff. Luftlandetrupp startet nahe am Ziel, Bootstrupp an einer Anlandestelle (nur Küstenposten). Jeder Einsatz kostet Treibstoff und Munition pro Einheit.
- **Einsätze aus dem Seed:** Ein Einsatz gegen einen Posten wird als normale Missionsdatei erzeugt (Gebäude, Wachen, Checkpoint, Streifen, Informant mit 30 % Irrtum, Beobachtungsposten, Sperrzone, Funklöcher in Hügeln). Ziel: Geisel befreien, Unterlagen sichern oder Quartiermeister festnehmen; mechanisch immer sichern und zum Abholpunkt bringen. Drei Varianten, wo das Ziel wirklich ist.
- **Folgen:** Erfolg nimmt den Posten. Scheitern verstärkt ihn (+1). Abbruch ändert nichts. Ein Einsatz wird nur einmal gespielt (kein Neustart derselben Nacht).
- **Festung** erst nach 4 genommenen Posten. Alle 7 genommen: Kampagne gewonnen.
- Einheiten gehen nicht verloren (noch nicht, siehe IDEAS.md).

## Front (ab M9)
Die Kampagne ist ein Feldzug in Runden: Lantern stabilisiert die Region gegen Milizen. Ein Zug ist ein Tag („End day“).

- **Gebiet:** Jedes Landfeld gehört uns, der Miliz oder niemandem. Start: Umgebung der Basis unser, Umgebung der Posten ihres. Die Karte zeigt die Front (gelb) dort, wo unser Gebiet an ihres stößt. Nur die größte Landmasse bleibt, damit alles erreichbar ist.
- **Kampfgruppen:** bis zu Gefechtsstand+1 Gruppen, je bis zu so viele Einheiten wie Einsatzplätze. Gebildet und aufgelöst nur in der Basis. Eine Gruppe marschiert pro Tag so weit wie ihre langsamste Einheit (Schützen, Boot, Panzer 2 Felder, Aufklärer und Radpanzer 3, Luftlandetrupp 4), nicht durch Posten oder Räuber. Durchquerte Felder werden unser. Danach kann sie noch einmal angreifen.
- **Angriff** auf einen Nachbarposten oder sichtbare Räuber: **automatisch** (ab M10 in der Sim ausgekämpft, siehe „Gefechte“; die angezeigte Siegchance ist eine Schätzung zwischen 5 und 95 %, Gelände hilft dem Verteidiger: Wald und Hügel +25 %, Berge +50 %), **selbst geführt** als Gefecht (ab M10) oder bei Posten als verdeckter Nachteinsatz (M8). Beides kostet Treibstoff. Sieg: Posten genommen, Umgebung wird unser, Gruppe rückt ein. Niederlage: Posten verstärkt, Gruppe weicht ein Feld Richtung Basis.
- **Miliz:** Ab Tag 3 schickt alle paar Tage ein Posten eine Räuberbande los (Höchstzahl je Schwierigkeit). Räuber ziehen ein Feld pro Tag zum nächsten unbewachten genommenen Posten oder zur Basis und machen Felder wieder zu ihrem Gebiet. Eine Gruppe im Weg wird angegriffen. Ein genommener Posten hat eine kleine Besatzung, die verlieren kann; dann ist er wieder feindlich.
- **Basis:** verteidigt sich mit 12 + 4 pro Gefechtsstand-Stufe (als Schützentrupps im Halte-Gefecht). Jeder Durchbruch kostet eine Verteidigung (leicht 4, normal 3, schwer 2), jede Woche wird eine repariert. Bei 0 fällt die Basis: Kampagne verloren.
- **Nebel:** Räuber sieht man nur in Sichtweite (Basis 2 Felder, Gruppen 2, mit Aufklärer 3, genommene Posten 1; Radar +1 auf alles), ihre Stärke nur mit Radar. Die Siegchance zeigt die UI als Spanne aus der Schätzung.
- **Spielstand:** Kampagnen älterer Versionen werden verworfen (`CAMPAIGN_VERSION`), Einstellungen bleiben.
- **Updates:** Das Spiel prüft beim Start GitHub-Releases (signiert) und bietet „Update and restart“ an.

## Gefechte (ab M10)
Offene Kämpfe um einen Sektor, gespielt per Funk wie jeder Einsatz, aber ohne Tarnung.

- **Modell:** Alle 2 s schießen Gruppen in 150 m Reichweite aufeinander (jede auf den nächsten Gegner). Trupps haben Stärke in Prozent und Feuerkraft nach Klasse (Schützen 4, Aufklärer 3, Radpanzer 6, Panzer 10, Luftlande 6, Boot 4), Milizgruppen eine Zahl Kämpfer. Schaden mit Würfelglück je Runde und einer Tagesform beider Seiten je Gefecht.
- **Rückzug:** Ein Trupp unter 40 % weicht von selbst zum Start, bei 0 % ist er ausgefallen. Eine Milizgruppe bricht bei 20–70 % ihrer Kämpfer (je Gruppe gewürfelt) und flieht.
- **Deckung:** Miliz nahe Gebäuden oder Gelände (Posten, Wald, Hügel, Berge) nimmt 70 % Schaden; Trupps, die stehen, 80 %; Verteidiger im eigenen Sektor 85 %.
- **Sektor nehmen:** Sieg, wenn ein Trupp 30 s im Sektor steht und dort kein kämpfender Gegner mehr ist. Zeitlimit 15 min.
- **Sektor halten:** Angreifer kommen in Wellen (20 s Abstand). Sieg nach 7 min oder wenn alle Angreifer geschlagen sind. Steht der Gegner 30 s allein im Sektor, ist er verloren.
- **Abbruch:** Codewort „Abort“ holt alle zum Sammelpunkt. Kein Sieg, keine Niederlage: der Gegner wird nicht verstärkt, die Gruppe weicht beim Angriff ein Feld zurück. Erlittene Verluste bleiben.
- **Verluste bleiben:** Jede Einheit trägt ihre Stärke (Prozent) aus jedem Gefecht mit, auch aus Auto-Gefechten. Feuerkraft der Gruppe und Siegchance sinken mit. Bei 0 % ist die Einheit verloren; eine leere Gruppe löst sich auf. Heilung bei Tagesanbruch: in der Basis (auch in einer Gruppe dort) 15 % plus 10 % je Lazarett-Stufe, im Feld 5 %.
- **Bewertung:** Auftrag, eigene Leute (Reststärke im Schnitt: ab 70 % gut, ab 40 % teils) und beim Nehmen die Zeit.
- **Front:** „Assault“ (Posten), „Engage“ (Räuber im Feld) oder „Hold“ (Räuber neben einer Gruppe auf Basis oder genommenem Posten) öffnet ein Gefecht. Auto-Gefechte, Räuberangriffe auf Basis, Gruppen und Besatzungen laufen über dieselbe Sim mit einem einfachen Bot im Schnelldurchlauf. Je Stärkepunkt 6 Milizkämpfer. Sieg selbst geführt zahlt je Urteil 60–100 % der Belohnung.

## Konflikt (ab M11)
Aus dem Feldzug in einer Region wird der ganze Konflikt um Valdora. Bewusst klein: ein Abend pro Konflikt, keine Produktionsketten. Zwei Ebenen bleiben: Konfliktkarte in Tageszügen, Gefecht in Echtzeit mit Pause. Gesamtplan: https://claude.ai/artifact/4WG5CSrsuUiLjkHBN8o5Bf (von Max freigegeben 2026-12-16).

- **Konfliktkarte:** eine Karte, etwa 36 × 24 Felder, 6 bis 8 Bezirke mit Hauptort. Kontrolle = Hauptort plus Mehrheit der Felder. Die bisherige Region wird zum ersten Bezirk. Alles läuft gleichzeitig, ein Zug ist ein Tag. Verbände können Mehrtagesaufträge bekommen („Halte Pass“).
- **Vorlagen und Ausrüstung:** Trupp = Klasse + Ausrüstung. Zwei Plätze pro Infanterietrupp, einer pro Fahrzeug. Vorlagen („Sturmtrupp = Schützen + Seile + Sprengmittel“) werden einmal gebaut und beliebig oft aufgestellt, solange das Lager reicht. Umrüsten nur in Basis oder Depot. Zuerst: Seile, Sprengmittel, Funkgerät-Reserve, Sanitätsset; später Nachtsicht, Panzerabwehr, Kleindrohne.
- **Ausrüstung wirkt auf beiden Ebenen.** Seile: im Gefecht Mauern überwinden, auf Dächer (Sicht und Deckung), abseilen; dauert und ist laut. Auf der Karte: weniger Mauerbonus für Posten mit Mauer, +1 Feld Marsch in Berg und Hügel. Werte stehen in einer Katalogdatei, die Wirkung ist Code mit Test.
- **Lager und Werkstatt:** Ausrüstung wird gekauft oder in einer Werkstatt pro Tag hergestellt. Ein ausgefallener Trupp verliert seine Ausrüstung, Beute kann ins Lager.
- **Nachschub:** Credits, Treibstoff, Munition, Ausrüstung. Versorgt ist ein Verband mit einer Kette eigener Felder zu Basis oder Depot; abgeschnitten verliert er täglich Munition und Kampfkraft. Vorwärtsdepots in Bezirkshauptorten. Bezirke liefern Erträge je nach Art.
- **Nebel:** Milizverbände nur in Sichtweite, Stärke als Spanne. Miliz-Offensiven (ab M15) kündigen sich nur über Indizien an. Bezirke ohne eigene Präsenz zeigen den letzten Stand mit Datum.
- **Mandat:** zweiter Wert neben Geld. Verluste, Zivilschäden, Regelverstöße senken es, gehaltene Bezirke heben es. Mandat 0 oder Fall der Hauptbasis: verloren. Sieg: Miliz verliert ihren letzten Bezirk oder Mandat erfüllt (z. B. 5 von 7 Bezirken 10 Tage halten).
- **Technik:** `conflict.rs` über `front.rs`, `loadout.rs` mit `Equipment`-Enum, `ConflictView` statt `CampaignView`, neue `CAMPAIGN_VERSION`. UI nur in der Bevy-App.

## Nicht im ersten Release
Multiplayer, Spracherkennung, 3D, Missionseditor, KI-generierte Funksprüche.
