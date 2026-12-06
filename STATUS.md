# STATUS.md

Stand: 2026-12-05, Meilenstein **M6 gebaut**, Handtest steht aus. M1 `956635a`, M2 `b890533`, M3 `a75fba8`, M4 `584fb1c`, M5 `844d5cd`.

- Spiel heißt jetzt „Fog of Command“. Start im Hauptmenü: Training, Operations, The story so far, Settings, Controls, Quit. Radar-Hintergrund, Tastatur (↑↓, Enter, M).
- Erster Start: Intro (Lantern Ops Log, 4 Karten, Schreibmaschine, überspringbar). Danach jederzeit über „The story so far“.
- Missionen sind in `src-tauri/src/lib.rs` (`MISSIONS`) registriert: `training` („Dry Run“) und `nightlight`. `FOG_MISSION` hängt eine eigene Mission an.
- Training: eigene Mission mit festem Seed 7, ohne Zeitlimit, nicht verlierbar. 30 Tutorial-Schritte als Missionsdaten (`tutorial` in JSON, `crates/sim/src/tutorial.rs`). Auslöser nur aus dem, was der Spieler weiß (Phase, Pause, Tempo, Funkprotokoll). Bei Erklärschritten steht die Zeit. Überspringbar.
- Story: Task Unit Lantern, Valdora, Dossier in Auftrag und Einsatzliste, Truppführer (Brandt, Lindqvist) mit Charakterzeile, Epilog und Konsequenzen in der Nachbesprechung.
- Urteil in der Nachbesprechung: Commendation / Satisfactory / Under review / Inquiry (`Verdict` in `debrief.rs`).
- Speicherstand `save.json` im App-Datenordner (Linux: `~/.local/share/local.fogofcommand.app/`): Einstellungen (Ton, Lautstärke, Hinweise, Starttempo, Vollbild) und Fortschritt (Intro gesehen, Versuche, bestes Urteil). Kaputte Datei → Standardwerte.
- Im Einsatz: Esc = Pausenmenü (Weiter, Steuerung, Einstellungen, ABORT, Neustart, Hauptmenü), F1/? = Hilfe, Hinweiszeile pro Phase (abschaltbar).
- Fix: erneutes Sichern mit der Geisel an der Hand meldet jetzt „gesichert“ statt „nicht gefunden“.
- Tests: 164 (sim 132 Unit + 6 Determinismus + 4 Nightlight + 3 Training + 1 Balance; Brücke 18). Clippy, Format, `npm run check` sauber. Keine neuen Abhängigkeiten.
- Nächster Schritt: Handtest durch Max, dann committen.
