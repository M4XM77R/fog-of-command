# STATUS.md

Stand: 2026-12-05, Meilenstein **M3 fertig**, Handtest bestanden. M1 committet als `956635a`, M2 als `b890533`.

- Mission (optional, `m1_test.json` bleibt gültig): `enemies` (Wahrheit, stehend oder Patrouille in Schleife), `intel` (Informant, darf falsch sein), `squad.spot_range_m`, `radio_delay_s {min, max}`. Testmission `missions/m3_test.json` ist Standard in Fenster und Runner.
- Sichtung: nach Entfernung, Drittel der Sichtweite → `confirmed` (exakt) / `probable` (±10 m, Stärke ±1) / `unclear` (±25 m, Stärke unbekannt). Meldung bei Erstsicht, Stufenwechsel und im Positionsintervall, `ContactLost` beim Verlassen der Sicht. Kontaktnummern C1, C2 … bleiben pro Gruppe gleich.
- Funk: jede Trupp-Meldung hat `tick` (gesendet/gesehen) und `received`. Laufzeit zufällig, Warteschlange ohne Überholen. Befehle kommen sofort an.
- RNG-Streams pro Zweck (Marsch, Funk, Sichtung). M1/M2-Determinismustests unverändert grün.
- `PlayerPicture.contacts`: Intel (INF1 …) und Sichtungen (C1 …), nie zusammengeführt. Mit Quelle, Verlässlichkeit, Unsicherheitsradius, gesehen, empfangen, verloren.
- Wahrheitsabgleich: `cargo run -p sim --features truth-dump --example run -- 42 --truth`. `src-tauri` schaltet das Feature nie ein.
- UI: Kontakte mit Symbol + Farbe (rot ◆ gefüllt = bestätigt, rot ◇ = wahrscheinlich, gelb ? = unklar, gestrichelt = verloren), Unsicherheitskreis, Verblassen (ab 30 s, 30 % bei 3 min), Klick zeigt Details. Funkprotokoll: Briefing-Block, Empfangszeit plus „seen …“.
- Tests: 61 (sim: 53 Unit + 5 Determinismus; Brücke: 3). Clippy (auch `--all-features`), Format, `npm run check` sauber. Keine neuen Abhängigkeiten.
- Nächster Schritt: M4 (Planungsphase und eine komplette Mission).
