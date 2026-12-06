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

## Rahmen und Story (ab M6)
Fiktives Bergland **Valdora**, elf Monate nach einem Waffenstillstand; Schmugglernetze füllen die Lücke. Der Spieler ist die neue Einsatzleitung ("Control") der **Task Unit Lantern**, einer kleinen Rettungseinheit unter internationalem Mandat. Truppführer: Sgt. Ida Brandt (Eagle, erfahren), Cpl. Theo Lindqvist (Viper, frisch). Ausbilder: Maj. Okoro, Rufname "Range". Ablauf: Intro → Training "Dry Run" (endet mit "This is real") → "Nightlight" → Epilog je Ergebnis. Story-Rahmen ohne Kampagne: Einsätze sind frei wählbar, nichts wird freigeschaltet. Ton: nüchtern, ohne Heldenpathos.

Gesamtbewertung in einem Wort: Commendation, Satisfactory, Under Review (auch sauberer Abbruch), Inquiry (gescheitert oder Einsatzregel verletzt).

## Erste Mission: "Nachtlicht"
Eine entführte Ingenieurin (Dr. Lena Aric, Chefingenieurin des Kaltbach-Staudamms) wird in einem abgelegenen Gehöft in einem fiktiven Land vermutet. Zwei Trupps, eine Drohne mit begrenzter Flugzeit, 40 Minuten bis zum Morgengrauen. Der Informant liegt bei einem Detail falsch.

## Nicht im ersten Release
Multiplayer, Spracherkennung, 3D, Kampagne, Missionseditor, KI-generierte Funksprüche.
