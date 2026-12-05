# STATUS.md

Stand: 2026-12-05, Meilenstein **M5 fertig**, Handtest bestanden. M1 `956635a`, M2 `b890533`, M3 `a75fba8`, M4 `584fb1c`.

- Ablauf wie M4: Auftrag → Aufklärung → Planung → Briefing → Einsatz → Nachbesprechung. Standardmission `missions/nachtlicht.json`.
- Seed pro Lauf (Systemzeit), `FOG_SEED` gilt nur für den ersten Lauf. „Same night again“ = gleicher Seed, „New night“ = neuer Seed.
- 3 Nachtvarianten (`variants` in der Mission, Wahl per Seed, RNG-Strom 10): barn, workshop, silo. Je Variante andere Lage der Geisel, Wachen und andere falsche Tipps.
- Funkkanal (`radio.rs`): ein Kanal, Schlange (Notmeldungen zuerst, dann Befehle, dann Routine), Sendezeit pro Meldung, Rückruf noch nicht gesendeter Befehle. Quittung, nach 20 s „no answer“, „Send again“.
- Störungen: Chance aus Grundwert + Entfernung zur Zentrale + Stress. Verstümmelt = Lücken (▒▒▒), nie falsche Werte; verstümmelter Befehl → „say again“. Funkloch Hollow (Drohne verliert dort den Datenlink).
- Versteckter Stress (0–100): neue Kontakte, Gegnernähe, Alarm, Abgeschnittenheit, wieder entdeckt. Ton der Meldungen ruhig/angespannt/erschüttert, ungenauere Meldungen, erschütterter Trupp geht in Deckung. Erfahrung (veteran/regular/green) im Auftrag sichtbar.
- Vertrauen: Widerruf binnen 60 s kostet Vertrauen, darunter fragt der Trupp nach („confirm order“). Nur mit Stressmodell.
- Alarm: nächster Gegner sucht 3 min um den Alarmort, Entdeckung +50 %. Neue Aktion „Report“ → Lagemeldung.
- Nachbesprechung: Replay (Schnappschuss alle 30 s, Regel 1: erst nach Missionsende), x1/x4/x16, Marker, Stresskurve, entschlüsselte Funksprüche („was: …“), Nachtvariante + Seed.
- Ton per Web Audio (Rauschen, Piep, Knacken), Taste M schaltet stumm.
- Tests: 141 (sim 121 Unit + 6 Determinismus + 4 Nightlight + 1 Balance; Brücke 9). Balance-Bot (spielt nur nach Lagebild) gewinnt 29/50 Seeds, alle Varianten, verschiedene Verläufe. Clippy, Format, `npm run check` sauber. Keine neuen Abhängigkeiten.
- Nächster Schritt: M6. Max nach dem Handtest: noch nicht spielwürdig, es fehlen Hauptmenü, Tutorial und Story.
