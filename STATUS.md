# STATUS.md

Stand: 2026-12-05, Meilenstein **M1 fertig** (nicht committet).

- `crates/sim`: deterministische Simulation, fester Tick (100 ms), Positionen in ganzen Millimetern.
- Ein Trupp folgt Wegpunkten, Marschtempo schwankt über einen geseedeten ChaCha8-RNG.
- Befehle (`Command`): Halt, Resume, SetRoute, jeweils an festem Tick.
- Meldungen (`ReportKind`): Acknowledged, WaypointReached, Position, RouteComplete, jeweils mit Tick.
- `WorldState` ist `pub(crate)`, nach außen gibt es nur `PlayerPicture` aus Meldungen.
- Festgelegt: Resume ohne Halt wird quittiert und ändert nichts. Eine neue Route hebt ein Halt nicht auf.
- Mission: `missions/m1_test.json`. Runner: `cargo run -p sim --example run -- 42`.
- Tests: 29 (26 Unit, 3 Determinismus). Clippy und Format sind sauber. `npm run check` entfällt bis M2.
- Abhängigkeiten: serde, serde_json, rand_chacha 0.9.
- Nächster Schritt: M2 (Tauri-Fenster mit Karte und Funkprotokoll).
