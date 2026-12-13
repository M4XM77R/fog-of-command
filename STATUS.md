# STATUS.md

Stand: 2026-12-13, Meilenstein **M8 gebaut** (Kampagne mit Basisbau), Handtest steht aus. Nichts committet: M7 (Takedown) und M8 liegen zusammen uncommittet im Arbeitsbaum. Letzter Commit: M6 `77e17d6`.

- Hauptmenü → **Campaign**: erster Klick startet eine neue Kampagne (Seed aus der Uhr, `FOG_SEED=7` legt ihn fest), danach geht es zur Basis.
- Basis-Screen: links Gebäude und Rekrutierung, Mitte Regionskarte (SVG, Außenposten anklickbar), rechts Akte des Postens, Truppauswahl, „Plan operation ▸“, Logbuch.
- Sim: `catalog.rs` (6 Einheitenklassen, 8 Gebäude, Preise), `region.rs` (Gelände-Rauschen nur mit Ganzzahlen, Basis, 7 Posten), `operation.rs` (erzeugt eine komplette `Mission` mit 3 Varianten), `campaign.rs` (Stand, Kauf, Einsatz vorbereiten/beginnen/abrechnen, `CampaignView` ohne wahre Stärke).
- Neue Missionsfelder: `text_params` (Platzhalter in Missionstexten), pro Trupp `class`, `signature_pct` (Lautstärke), `subdue_bonus_pct`.
- Brücke: `get_campaign`, `new_campaign`, `build_facility`, `recruit_unit`, `launch_operation`. Spritkosten beim Start der Mission, Abrechnung genau einmal im Debrief. Kein Neustart bei Einsätzen. Kampagne steht in `save.json`.
- Terminal: `cargo run -p sim --example campaign -- 42` zeigt die Region als ASCII.
- Tests: sim 168 Unit + operations 3 (Bot gewinnt 11 von 12 schwachen Posten) + Brücke 19. Clippy, Format, `npm run check` sauber. Keine neuen Abhängigkeiten.
- Handtest-Fix Subdue: Der Trupp rückt beim Heranpirschen jetzt an die Gruppe heran (bisher stand er still, Streifen liefen aus der Reichweite: „Nothing there“). Außer Reichweite gibt es die eigene Meldung `TooFar`. Beim Subdue-Befehl zeigt die Karte einen Reichweitenring um den Trupp und die geschätzte Entfernung zum Kontakt. Damit ist auch der Trainingstest bei Seed 5 grün.
- Vollbild ist jetzt Standard (tauri.conf und Einstellungen).
- Plan für M9 bis M14 (Feldzug mit Front, Gefechte, Nachschub, Veteranen, Luft/See, Wetter, Basisbau): https://claude.ai/artifact/3sFn2ktTSuC3Ua55KUgo1U, wartet auf Max.
- Launcher: `scripts/install-launcher.sh` baut die Release-Version und legt „Fog of Command“ ins Startmenü (`--remove` entfernt es).
- Nächster Schritt: Handtest durch Max, dann M7 und M8 committen.
