# STATUS.md

Stand: 2026-12-05, Meilenstein **M2 fertig**. M1 ist committet als `956635a`.

- `crates/sim`: Befehle auch zur Laufzeit (`Simulation::issue`), laufen im nächsten Tick. `command_log()` macht jeden Lauf wiederholbar (Test: live == Replay).
- `PlayerPicture`: Briefing, befohlene und verbleibende Route, letzte gemeldete Position, Status aus Quittungen, Funkprotokoll (Befehle + Meldungen). Alles per serde als JSON.
- `src-tauri`: dünne Brücke. Ticker-Thread, 100 ms = 1:1, Event `sim://update`, Commands `get_view`, `issue_command`, `set_paused`. Pause gehört zur Brücke, nicht zur Simulation.
- Mission `missions/m1_test.json` und Seed 42 als Standard, änderbar über `FOG_MISSION` und `FOG_SEED`.
- `src/`: Svelte 5 + Vite (ohne SvelteKit). Karte (SVG) zeigt nur Gemeldetes, Funkprotokoll, Trupp-Liste, Uhr, Befehlsleiste (Eagle + Halt/Weiter/Vorrücken + Wegpunkt oder Kartenpunkt).
- Spieltexte in `src/lib/i18n/en.json`. TS-Typen in `src/lib/types.ts`, JSON-Form per Rust-Test festgenagelt.
- Tastatur: Leertaste pausiert, `1` wählt Eagle.
- Tests: 40 (sim: 34 Unit + 4 Determinismus; Brücke: 2). Clippy, Format, `npm run check` sauber.
- Neue Abhängigkeiten: tauri 2.11, tauri-build; npm: svelte, vite, svelte-check, typescript, @tauri-apps/api + cli (auf 2.11 gepinnt, passend zur Crate).
- Nächster Schritt: M3 (Lagebild: Gegner, Verlässlichkeit, verspätete Meldungen).
