# CLAUDE.md

## Projekt
**Fog of Command.** Singleplayer-Taktikspiel. Der Spieler plant Einsätze einer **fiktiven** Spezialeinheit und führt sie per Funk. Er steuert nie selbst eine Figur. Seit M8 gibt es eine Kampagne: Basis ausbauen, Einheiten kaufen, Einsätze aus dem Seed. Seit M9 ist sie ein Feldzug auf einer Frontkarte (Kampfgruppen, Miliz-Gegenangriffe, Tage als Runden).
Spielregeln, Umfang und Optik stehen in `DESIGN.md`. Vor jeder Feature-Arbeit lesen.

## Stack
- Umbau läuft (Plan: N1–N4): native App mit **Bevy 0.20** + **bevy_egui** in `crates/app`. Bevy zeichnet die Karte (Gizmos, Meshes), egui Menüs, Listen, Funklog und Beschriftung.
- Bis N4 parallel: alte Desktop-App mit **Tauri 2** + **Svelte/TypeScript** (Karte als SVG). Beide teilen `crates/game`.
- Simulation: **Rust** (`crates/sim`)
- Missionen: JSON-Dateien in `missions/`, im Spiel registriert in `src-tauri/src/lib.rs` (`MISSIONS`). Kampagnen-Einsätze erzeugt `crates/sim/src/operation.rs` als `Mission`-Daten.
- Spielstand: Einstellungen, Fortschritt und die laufende Kampagne, `save.json` im App-Datenordner (Linux: `~/.local/share/local.fogofcommand.app/`)

## Struktur
```
crates/sim/     reine Simulation, ohne Tauri- oder UI-Abhängigkeit
crates/game/    offene Mission, Kampagne, Spielstand: die Brücke ohne UI (Session, Store, Game)
crates/app/     native App (Bevy + egui): main, menu, mission, map, text, theme
                (Kampagne: catalog.rs, region.rs, operation.rs, campaign.rs, front.rs;
                Gefechte: combat.rs, skirmish.rs)
src-tauri/      Tauri-Commands, ruft nur `game::Game` auf (fliegt in N4 raus)
src/            Svelte-UI
missions/       Missionsdaten
```

## Architekturregeln
1. **Wahrheit und Lagebild sind getrennt.** `WorldState` (was wirklich passiert) verlässt nie das Backend. Das Frontend bekommt nur `PlayerPicture` (was gemeldet wurde). Einzige Ausnahme: nach Missionsende bekommt das Frontend die Nachbesprechung (`Debrief`), die Wahrheit und Lagebild vergleicht. Nie vorher. Kampagne genauso: `Campaign` (mit wahrer Stärke der Posten) bleibt im Backend, die UI bekommt `CampaignView`.
2. **Deterministisch:** fester Tick, Zufall nur über einen RNG mit Seed. Gleicher Seed und gleiche Befehle ergeben denselben Verlauf.
3. Die UI enthält keine Spiellogik.
4. Missionen sind Daten. Eine neue Mission braucht keinen neuen Code.
5. Befehle und Meldungen sind typisierte Enums, keine freien Strings.

## Befehle
Nach dem Anlegen des Projekts hier eintragen und aktuell halten.
```
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run -p fog-of-command                # native App (Bevy); FOG_SEED und FOG_MISSION wie bei Tauri
cargo run -p sim --example run -- <seed> [mission.json]   # Terminal-Runner, z. B. Seed 42
cargo run -p sim --features truth-dump --example run -- 42 --truth   # plus Wahrheit vs. Lagebild
cargo clippy -p sim --all-targets --all-features -- -D warnings   # prüft auch truth-dump
npm install                                # einmalig, nach Änderungen an package.json
npm run check                              # svelte-check, Warnungen zählen als Fehler
npm run tauri dev                          # Fenster mit Hauptmenü; Seed pro Lauf neu, FOG_SEED=7 legt den ersten Lauf fest, FOG_MISSION=<pfad.json> springt direkt in eine Mission
cargo test -p sim --test balance -- --ignored show   # Funkprotokoll des Balance-Bots, SEED=<n>
cargo test -p sim --test training          # Training "Dry Run" läuft über 25 Seeds bis zum letzten Schritt
scripts/install-launcher.sh                # Release bauen und Startmenü-Eintrag (Linux) anlegen/aktualisieren
cargo run -p sim --example campaign -- 42  # Kampagnen-Region eines Seeds als ASCII (--json: CampaignView)
cargo test -p sim --test operations -- --ignored --nocapture   # Siegquote des Bots je Poststärke
cargo test -p sim --lib front_balance -- --ignored --nocapture # Feldzug-Bilanz eines simplen Bots je Schwierigkeit
cargo test -p sim --release --lib skirmish_balance -- --ignored --nocapture # Gefechts-Siegquote je Trupps/Stärke vs. angezeigte Chance
scripts/install-launcher.sh --release      # neuestes GitHub-Release als AppImage installieren
git tag vX.Y.Z && git push origin vX.Y.Z   # Release bauen lassen (GitHub Actions), Version vorher in tauri.conf.json, Cargo.toml, package.json anheben
```
Updates: Repo https://github.com/M4XM77R/fog-of-command (öffentlich). Der Updater-Signierschlüssel liegt in `~/.tauri/fog-of-command.key` und als Secret `TAURI_SIGNING_PRIVATE_KEY`, nie im Repo.
Voraussetzung: Rust 1.97.1 oder neuer (Edition 2024, Bevy 0.20), Node 20 oder neuer, Tauri-Systempakete (Linux: `libwebkit2gtk-4.1-dev` u. a., siehe https://v2.tauri.app/start/prerequisites/).
Die npm-Pakete `@tauri-apps/*` müssen in Major/Minor zur Rust-Crate `tauri` in `Cargo.lock` passen.

## Arbeitsweise
- Kleine Schritte: erst kurzer Plan, dann Code.
- Immer nur den aktuellen Meilenstein aus `DESIGN.md` bauen. Ideen darüber hinaus in `IDEAS.md` notieren.
- Jede Regel in `crates/sim` bekommt einen Test.
- "Fertig" heißt: Tests, Clippy, Format und `npm run check` laufen fehlerfrei.
- Texte der nativen App kommen bis N4 aus `src/lib/i18n/en.json` (per `include_str!`), danach aus `crates/app/assets/`.
- Neue Abhängigkeiten vorher begründen.
- Ich lerne Rust: neue Konzepte (Ownership, Traits, Lifetimes) beim ersten Auftauchen in 2 bis 3 Sätzen erklären.
- Bei Unklarheiten im Design nachfragen, nichts erfinden.

## Sprache
- Code, Bezeichner, Kommentare, Commits und Terminal-Ausgaben: Englisch
- Texte im Spiel: Englisch, gesammelt in Sprachdateien (ab M2)

## Inhaltliche Grenzen
Fiktive Einheit, fiktive Länder, keine echten Abzeichen, Personen oder laufenden Konflikte. Taktik bleibt spielerisch abstrakt.

## Usage sparen (ohne an Qualität zu sparen)
- Standard: im Plan-Modus planen, danach direkt und selbst umsetzen.
- Nur die Dateien lesen, die für die Aufgabe nötig sind. Erst suchen, dann gezielt lesen.
- Antworten kurz halten: kein Wiederholen von Code, keine langen Zusammenfassungen.
- Während der Arbeit leise testen (`cargo test -p sim -q`). Die volle Prüfung erst am Ende.
- Subagenten kosten zusätzliche Usage. Nur in diesen Fällen einsetzen:
  - `scout`: breite Suche über viele Dateien
  - `deep-solver`: derselbe Fehler nach 2 Versuchen noch da, kniffliger Borrow-Checker- oder Architekturfall
- Nach 3 erfolglosen Versuchen insgesamt: stoppen, Stand erklären, nachfragen.
- Nach jedem Meilenstein: Stand in `STATUS.md` (max. 20 Zeilen) festhalten, committen nur auf Anweisung, `/clear` empfehlen.
- Zu Beginn einer Sitzung zuerst `STATUS.md` lesen, falls vorhanden.
