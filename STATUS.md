# STATUS.md

Stand: 2026-12-15, Umbau auf **native Rust-App (Bevy)**, Etappe **N1 gebaut**. Handtest durch Max steht aus (M10-Handtest auch noch, jetzt in der neuen App ab N3).

- Plan: Bevy 0.20.1 + bevy_egui 0.43.2, Etappen N1 Gerüst/ein Einsatz, N2 Einsatz komplett, N3 Kampagne, N4 Tauri/Node raus.
- Neu `crates/game`: `Game` (vorher `App` in `src-tauri/src/lib.rs`), `Session`, `Store`. Tauri ruft nur noch `Game` auf, läuft unverändert weiter.
- Neu `crates/app` (Binary `fog-of-command`): Hauptmenü (Training, Einsätze, Einstellungen), Phasenleiste vor dem Start (nutzt den vorgeschlagenen Plan), laufender Einsatz mit Karte, Einheitenliste, Funklog, Befehlsleiste, Codewörtern, Kartenpunkten, Pause-Menü (Esc), Tutorial-Karte, Kurz-Debrief.
- Karte: Bevy-Gizmos und Meshes, Zoom per Mausrad, Verschieben per Ziehen, Pos1 passt neu ein. Beschriftung per egui.
- Spielstand: gleicher Ordner wie Tauri (`~/.local/share/local.fogofcommand.app/save.json`).
- Symbole (▸ ⊕ ▒ ...) kommen aus DejaVu Sans des Systems, falls vorhanden.
- Rust-Mindestversion 1.97.1. Neue Clippy-Lints (is_multiple_of, let-chains) im Sim-Code behoben, ohne Verhaltensänderung.
- Tests: sim 217 + Integration, game 22, app 5. Clippy, Format sauber.
- Nach N1-Handtest: Trupps weichen seitlich ab (`Mission::squad_sway_pct`, Nachtlicht und Einsätze 70 %, Training 0, damit Range' Ablauf sicher bleibt), Schätzkreis wächst mit. Karte lässt Einheiten zur Schätzung gleiten statt springen. Mauern + Pathfinding: eigener Meilenstein nach N2 (Max' Wahl).
- Fehlt noch (N2): Aufklärung/Planung bearbeiten, volles Debrief mit Replay, Ton, Hilfe/Steuerung, Intro. (N3): Kampagne.
