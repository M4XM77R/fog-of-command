# STATUS.md

Stand: 2026-12-13, Meilenstein **M9 gebaut** (Front und Gegenangriffe), Version 0.9.0. Handtest durch Max steht aus.

- Kampagne = Feldzug in Tagen: Start mit Schwierigkeitswahl (leicht/normal/schwer). Alte Kampagnen aus M8 werden verworfen, Einstellungen bleiben.
- Frontkarte: Gebiet je Feld (uns/Miliz/niemand), gelbe Frontlinie, Kampfgruppen (Nummernkästchen), sichtbare Räuber (✕). Gruppe anklicken: blau gestrichelt = Marschziele, rot = Angriffsziele mit Siegchance.
- Angriff: „Auto-resolve“ (sofort, 60 % Belohnung) oder „Command ▸“ (generierter Einsatz wie in M8, volle Belohnung je Urteil). „End day ▸“ lässt die Miliz ziehen, zahlt das Tagesgeld.
- Sim: `front.rs` (Gebiet, Gruppen, Marsch per Breitensuche, Gefechte, Räuber-KI, Basisverteidigung, Sicht), `campaign.rs` (Version, Schwierigkeit, Gruppen-Einsätze). Region: nur die größte Landmasse bleibt.
- Brücke: `form_group`, `disband_group`, `move_group`, `attack`, `end_day`, `launch_operation(group, outpost)`, `new_campaign(difficulty)`.
- Balance-Bot: `cargo test -p sim --lib front_balance -- --ignored --nocapture` (ein simpler Bot gewinnt normal 7/30 in 120 Tagen, verliert 0/30).
- Updates: `tauri-plugin-updater` + `tauri-plugin-process` (neu). Beim Start Prüfung gegen GitHub-Releases, Banner „Update and restart“. Release-Workflow baut bei Tag `v*` ein signiertes AppImage. Signierschlüssel liegt nur in `~/.tauri/` und als GitHub-Secret.
- Launcher: `scripts/install-launcher.sh` installiert jetzt ein AppImage (`--release` lädt das neueste Release statt zu bauen).
- Repo: https://github.com/M4XM77R/fog-of-command (öffentlich), CI für Tests, Clippy, Format, `npm run check`.
- Tests: sim 184 Unit + Integrationstests, Brücke 20. Clippy, Format, `npm run check` sauber.
- Nächster Schritt: Handtest, dann M10 (Gefechte selbst führen).
