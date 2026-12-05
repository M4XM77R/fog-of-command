# STATUS.md

Stand: 2026-12-05, Meilenstein **M4 fertig**, Handtest bestanden. M1 `956635a`, M2 `b890533`, M3 `a75fba8`.

- Ablauf im Fenster: Auftrag → Aufklärung → Planung → Briefing → Einsatz → Nachbesprechung. Standardmission `missions/nachtlicht.json` („Nightlight“), Runner bleibt bei `m3_test.json`.
- Aufklärung: 5 Punkte. INF1 gratis (falsch: House), INF2/INF3 je 1 Punkt, Beobachtungsposten Owl 2 Punkte (Hill oder Mill, 150 m), Drohne Hawk 1 Punkt = 4 min, sieht 80 m, nachts höchstens „probable“, fliegt mit 10 s Reserve heim. Nach der Planung fest.
- Planung (`sim::Plan`): Route pro Trupp (Klick, Shift-Klick), Rückzug bei „Abort“, Aktionen auf Anchor/Lantern/Granite/Heron. Briefing: Tempo leise/schnell, Kontaktregel halten/weiter/ausweichen.
- Wahrheit: Geisel in der Scheune, House mit 4 Zivilisten. Gegner bemerken Trupps auf 20 m (leise 10 m) → Alarm, 5 min später ist sie weg. Sichern 30 s in 15 m. Falsches Gebäude = „nicht gefunden“ plus Alarm. Erfolg, wenn der Trupp mit ihr am Pickup ist. Sonst Abbruch (alle am Pickup) oder Misserfolg (Morgengrauen, verlegt).
- Gebäudemeldungen (Personen, bewaffnet) nach Sichtstufe. Phasenlinien melden, Sperrzone Village zählt als Regelverstoß.
- `Debrief` erst nach Missionsende (Regel 1 in CLAUDE.md ergänzt): Ausgang, 5 Kriterien ✓/~/✗ ohne Punkte, Tipps richtig/falsch, Gegner/Gebäude/Einheiten Wahrheit vs. Lagebild. Karte mit Umschalter Lagebild/Wahrheit/beides.
- Einsatz: Zeitraffer x1/x2/x4 (+/−), Codewort-Leiste, Abort mit Doppelklick, Tasten 1–n wählen Einheit.
- Koppelnavigation (Max' Wunsch nach dem ersten Test): `UnitPicture.estimate` schätzt jede Einheit ab der letzten Meldung entlang der Restroute im gebrieften Tempo (leise 70 %), Radius = maximale Tempoabweichung seit der Meldung. Nur Spielerwissen. Karte gleitet, springt bei neuer Meldung.
- Tests: 110 (sim 92 Unit + 6 Determinismus + 4 Nightlight; Brücke 8). Vorsichtiger Plan gewinnt auf Seeds 0–29. Clippy (beide Varianten), Format, `npm run check` sauber. Keine neuen Abhängigkeiten.
- Fenstertest in der Cloud: Komplettlauf bis Erfolg + Debrief, Aufklärungskauf, Drohnenflug mit Heimkehr.
- Nächster Schritt: M5.
