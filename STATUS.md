# STATUS.md

Stand: 2026-12-13, Meilenstein **M10 gebaut** (Gefechte selbst führen), Version 0.10.0. Handtest durch Max steht aus.

- Neue Einsatzart Gefecht: Sektor nehmen oder halten, per Funk geführt. Regeln in DESIGN.md „Gefechte (ab M10)“.
- Sim: `combat.rs` (Feuerrunden alle 2 s, Stärke, Rückzug, Brechen, Deckung, Sektoruhr, Ergebnis), `skirmish.rs` (Gefecht als `Mission`-Daten, Bot, `auto_resolve`). `Mission.battle`, `EnemySpec.delay_s/assault`, `SquadSpec.power`.
- Neue Meldungen: under_fire, casualties, falling_back, out_of_action, enemy_broken, enemy_destroyed, sector_clear. Fehlschläge: overrun, sector_lost.
- Front: Ziele haben „Assault/Engage/Hold ▸“ (Gefecht), Posten zusätzlich „Infiltrate ▸“ (Nachteinsatz aus M8). Auto-resolve, Räuber gegen Basis/Gruppe/Besatzung laufen jetzt durch dieselbe Sim mit Bot.
- Siegchance in der UI: quadratisches Kräfteverhältnis (5–95 %), kalibriert mit `cargo test -p sim --release --lib skirmish_balance -- --ignored --nocapture`.
- Balance: Basis 12 + 4/Stufe, Besatzung 4, 6 Kämpfer je Stärkepunkt. Front-Bot: leicht 16/30, normal 14/30, schwer 0/30 Siege, nie verloren.
- UI: Sektor auf der Karte, Stärkebalken je Trupp, gebrochene/vernichtete Kontakte, Nachbesprechung mit Reststärke.
- Verluste bleiben (`RosterUnit.strength`), Einheit bei 0 % verloren, Heilung bei Tagesanbruch (Basis 15 % + 10 %/Lazarett, Feld 5 %). Abbruch eines Gefechts ist keine Niederlage mehr (`LogEntry::CalledOff`).
- Brücke: `launch_battle(group, target)`.
- Tests: sim 219 Unit + Integrationstests, Brücke 22. Clippy, Format, `npm run check` sauber.
- Nächster Schritt: Handtest, dann M11.
