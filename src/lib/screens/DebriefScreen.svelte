<script lang="ts">
  // Phase 6: the truth next to the player's own picture, and the assessment.
  // With the replay (M5): any moment of the run, truth next to what Control believed.
  import { onDestroy, untrack } from "svelte";
  import MapView, { type Layer } from "../components/MapView.svelte";
  import RadioLog from "../components/RadioLog.svelte";
  import { replayFrame } from "../api";
  import { game } from "../game.svelte";
  import { clock, duration } from "../format";
  import { has, t, tm } from "../i18n";
  import { strengthText } from "../intel";
  import type {
    Debrief,
    Detail,
    Grade,
    MarkerKind,
    Outcome,
    PlayerPicture,
    RadioEntry,
    ReplayFrame,
    ReportKind,
  } from "../types";
  import PhaseBar from "./PhaseBar.svelte";
  import VerdictBadge from "../menu/VerdictBadge.svelte";

  let {
    debrief,
    picture,
    entries,
  }: { debrief: Debrief; picture: PlayerPicture; entries: RadioEntry[] } = $props();

  let layer = $state<Layer>("both");
  const layers: Layer[] = ["picture", "truth", "both"];

  const symbols: Record<Grade, string> = { good: "✓", partial: "~", bad: "✗" };

  // --- Replay ---
  const SPEEDS = [1, 4, 16];
  const SAMPLE_TICKS = 100; // stress sample every 10 s
  let at = $state(untrack(() => debrief.ended_at));
  let frame = $state<ReplayFrame | null>(null);
  let playing = $state(false);
  let speed = $state(4);
  let loading = $state(false);
  /** Tick asked for while a request was running: fetched next. */
  let wanted: number | null = null;

  async function fetchFrame(tick: number) {
    if (loading) {
      wanted = tick;
      return;
    }
    loading = true;
    try {
      frame = await replayFrame(tick);
    } catch (e) {
      // A late answer after leaving the debrief (new mission, menu) is no error.
      if (!gone) game.error = typeof e === "string" ? e : JSON.stringify(e);
    } finally {
      loading = false;
    }
    if (wanted !== null) {
      const next = wanted;
      wanted = null;
      void fetchFrame(next);
    }
  }

  $effect(() => {
    void fetchFrame(at);
  });

  const timer = setInterval(() => {
    if (!playing) return;
    at = Math.min(debrief.ended_at, at + speed);
    if (at >= debrief.ended_at) playing = false;
  }, 100);
  let gone = false;
  onDestroy(() => {
    gone = true;
    wanted = null;
    clearInterval(timer);
  });

  function togglePlay() {
    if (!playing && at >= debrief.ended_at) at = 0;
    playing = !playing;
  }

  const unscrambled = $derived(
    new Map<number, ReportKind>(debrief.history.unscrambled.map((u) => [u.entry, u.kind])),
  );
  const shownEntries = $derived(frame ? entries.slice(0, frame.log_len) : entries);
  const markerSymbol: Record<MarkerKind, string> = {
    contact: "◆",
    compromised: "⚠",
    alarm: "!",
    codeword: "◎",
    garbled: "▒",
    lost: "×",
    taking_cover: "▼",
    secured: "★",
    not_found: "?",
    subdued: "⊗",
    subdue_loud: "‼",
  };
  /** The important markers only; garbled and lost calls are counted, not marked. */
  const markers = $derived(debrief.history.markers.filter((m) => m.kind !== "garbled" && m.kind !== "lost"));
  const pct = (tick: number) => (100 * tick) / Math.max(1, debrief.ended_at);

  function stressPath(samples: number[]): string {
    return samples.map((v, i) => `${(i * SAMPLE_TICKS * 100) / Math.max(1, debrief.ended_at)},${100 - v}`).join(" ");
  }

  // --- Story (M6): what came of it. Text only, chosen by outcome and grades. ---
  function story(part: string): string | null {
    const key = `story.${picture.briefing.text_key}.${part}`;
    return picture.briefing.text_key && has(key) ? t(key, picture.briefing.text_params) : null;
  }
  const epilogue = $derived(
    (debrief.outcome.type === "failed" ? story(`epilogue.failed.${debrief.outcome.reason}`) : null) ??
      story(`epilogue.${debrief.outcome.type}`),
  );
  /** One line for each thing that went wrong, if the mission has words for it. */
  const consequences = $derived(
    debrief.gradings
      .filter((g) => g.grade === "bad" || (g.criterion === "rules" && g.grade !== "good"))
      .map((g) => story(`consequence.${g.criterion}`))
      .filter((line): line is string => line !== null),
  );
  const next = $derived(game.missions.find((m) => m.id === game.nextMission) ?? null);
  function missionTitle(key: string | null, name: string): string {
    const k = `mission.${key}.title`;
    return key && has(k) ? t(k) : name;
  }

  function variantText(v: string): string {
    if (game.isOperation) return t("variant.operation", { building: v });
    const key = `variant.${v}`;
    return has(key) ? t(key) : v;
  }

  function outcomeText(o: Outcome): string {
    return o.type === "failed" ? tm(`outcome.failed.${o.reason}`) : tm(`outcome.${o.type}`);
  }

  function detailText(d: Detail): string {
    switch (d.type) {
      case "outcome":
        return outcomeText(d.outcome);
      case "compromised":
        return t("detail.compromised", { n: d.squads });
      case "civilians":
        return d.endangered ? t("detail.civilians_endangered") : t("detail.civilians_safe");
      case "violations":
        return t("detail.violations", { n: d.count });
      case "time_left":
        return debrief.time_limit === 0 ? t("detail.no_limit") : t("detail.time_left", { time: duration(d.left) });
      case "dawn":
        return t("detail.dawn");
      case "casualties":
        return t("detail.casualties", { n: d.strength });
    }
  }
</script>

<div class="screen">
  <header>
    <PhaseBar
      nextLabel={game.isOperation
        ? t("base.return")
        : next
          ? t("nav.next_mission", { name: missionTitle(next.text_key, next.name) })
          : t("nav.restart_new")}
      onnext={() => (game.isOperation ? game.toMenu() : next ? game.open(next.id) : game.restart(false))}
    >
      {#snippet extra()}
        {#if !game.isOperation}
          <button onclick={() => game.toMenu()}>{t("nav.main_menu")}</button>
        {/if}
        {#if game.isOperation}
          <!-- Operations are played once. -->
        {:else if next}
          <button onclick={() => game.restart(false)}>{t("nav.again")}</button>
        {:else}
          <button onclick={() => game.restart(true)}>{t("nav.restart_same")}</button>
        {/if}
        <span class="layers" role="group">
          {#each layers as l (l)}
            <button aria-pressed={layer === l} onclick={() => (layer = l)}>{t(`map.layer_${l}`)}</button>
          {/each}
        </span>
      {/snippet}
    </PhaseBar>
  </header>
  <aside>
    <div class="verdict"><VerdictBadge verdict={debrief.verdict} /></div>
    <h1 class={debrief.outcome.type}>{outcomeText(debrief.outcome)}</h1>
    {#if epilogue}
      <p class="epilogue">{epilogue}</p>
    {/if}
    {#each consequences as line, i (i)}
      <p class="epilogue consequence">{line}</p>
    {/each}
    <p class="mono dim">
      {t("debrief.ended", { time: clock(debrief.ended_at) })} ·
      {debrief.alarm_at !== null ? t("debrief.alarm", { time: clock(debrief.alarm_at) }) : t("debrief.no_alarm")}
    </p>

    {#if debrief.variant}
      <p class="dim">{t("debrief.night", { variant: variantText(debrief.variant), seed: game.seed })}</p>
    {/if}
    <p class="dim">
      {t("debrief.radio", { garbled: debrief.history.garbled_calls, lost: debrief.history.lost_calls })}
    </p>

    <h2>{t("debrief.grades")}</h2>
    <table data-tutorial="grades">
      <tbody>
        {#each debrief.gradings as g (g.criterion)}
          <tr class={g.grade}>
            <td class="sym mono">{symbols[g.grade]}</td>
            <td>{t(`criterion.${g.criterion}`)}</td>
            <td class="dim">{detailText(g.detail)}</td>
          </tr>
        {/each}
      </tbody>
    </table>

    {#if debrief.history.stress.length > 0}
      <h2>{t("debrief.stress")}</h2>
      <svg class="stress" viewBox="0 0 100 100" preserveAspectRatio="none" aria-label={t("debrief.stress")}>
        <line class="band" x1="0" x2="100" y1="60" y2="60" />
        <line class="band" x1="0" x2="100" y1="30" y2="30" />
        {#each debrief.history.stress as curve, k (curve.callsign)}
          <polyline class="curve c{k}" points={stressPath(curve.samples)} />
        {/each}
        <line class="cursor" x1={pct(at)} x2={pct(at)} y1="0" y2="100" />
      </svg>
      <p class="legend dim">
        {#each debrief.history.stress as curve, k (curve.callsign)}
          <span class="c{k}">━ {curve.callsign}</span>
        {/each}
      </p>
    {/if}

    {#if debrief.intel.length > 0}
      <h2>{t("debrief.intel")}</h2>
      <ul>
        {#each debrief.intel as check (check.id)}
          <li class={check.correct ? "good" : "bad"}>
            {check.correct ? "✓" : "✗"}
            {check.correct ? t("debrief.tip_right", { id: check.id }) : t("debrief.tip_wrong", { id: check.id })}
          </li>
        {/each}
      </ul>
    {/if}

    <h2>{t("debrief.enemies")}</h2>
    <ul>
      {#each debrief.enemies as e, i (i)}
        <li>
          {e.contacts.length > 0
            ? t("debrief.enemy_seen", { strength: strengthText(e.strength), labels: e.contacts.join(", ") })
            : t("debrief.enemy_unseen", { strength: strengthText(e.strength) })}{e.detained
            ? ` · ${t("debrief.enemy_detained")}`
            : ""}{e.escaped > 0 ? ` · ${t("debrief.enemy_escaped", { n: e.escaped })}` : ""}{e.left === 0
            ? ` · ${t("debrief.enemy_destroyed")}`
            : e.broken
              ? ` · ${t("debrief.enemy_broken", { n: e.left })}`
              : e.left < e.strength
                ? ` · ${t("debrief.enemy_losses", { n: e.left })}`
                : ""}
        </li>
      {/each}
    </ul>

    {#if picture.briefing.battle}
      <h2>{t("units.title")}</h2>
      <ul>
        {#each debrief.units as u (u.callsign)}
          <li>{u.callsign} · {t("debrief.unit_strength", { n: u.strength })}</li>
        {/each}
      </ul>
    {/if}

    {#if debrief.takedowns.length > 0}
      <h2>{t("debrief.takedowns")}</h2>
      <ul>
        {#each debrief.takedowns as td, i (i)}
          <li class={td.result.type === "silent" && td.result.escaped === 0 ? "good" : "bad"}>
            {#if td.result.type === "silent"}
              {t("debrief.takedown_silent", {
                time: clock(td.at),
                squad: td.squad,
                contact: td.contact,
                reported: td.result.reported,
                detained: td.result.detained,
              })}{td.result.escaped > 0 ? ` · ${t("debrief.takedown_escaped", { n: td.result.escaped })}` : ""}
            {:else}
              {t("debrief.takedown_loud", { time: clock(td.at), squad: td.squad, contact: td.contact })}
            {/if}
            {#if td.violation}
              · {t("debrief.takedown_violation")}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    <h2>{t("debrief.buildings")}</h2>
    <ul>
      {#each debrief.buildings as b (b.name)}
        <li>
          {t("debrief.building", { name: b.name, civilians: b.civilians, guards: b.guards })}{b.objective
            ? ` · ${tm("debrief.objective_here")}`
            : ""}
        </li>
      {/each}
    </ul>
  </aside>
  <main data-tutorial="map">
    <MapView
      briefing={picture.briefing}
      picture={frame?.picture ?? picture}
      {debrief}
      truth={frame?.truth ?? null}
      {layer}
      time={frame?.tick ?? debrief.ended_at}
      extent={game.menu?.post_sites.map((s) => s.pos) ?? []}
    />
  </main>
  <aside class="radio"><RadioLog briefing={picture.briefing} entries={shownEntries} {unscrambled} /></aside>
  <footer class="replay" data-tutorial="replay">
    <h2>{t("replay.title")}</h2>
    <button class="play mono" onclick={togglePlay}>{playing ? t("replay.pause") : t("replay.play")}</button>
    <span class="speeds" role="group">
      {#each SPEEDS as s (s)}
        <button class="mono" aria-pressed={speed === s} onclick={() => (speed = s)}>{t("replay.speed", { n: s })}</button>
      {/each}
    </span>
    <div class="timeline">
      <input type="range" min="0" max={debrief.ended_at} step="10" bind:value={at} aria-label={t("replay.title")} />
      <div class="marks">
        {#each markers as m, k (k)}
          <button
            class="mark {m.kind}"
            style="left: {pct(m.tick)}%"
            title="{clock(m.tick)} · {t(`marker.${m.kind}`)}{m.unit ? ` · ${m.unit}` : ''}"
            onclick={() => {
              playing = false;
              at = m.tick;
            }}>{markerSymbol[m.kind]}</button
          >
        {/each}
      </div>
    </div>
    <span class="mono at">{t("replay.at", { time: clock(at), end: clock(debrief.ended_at) })}</span>
  </footer>
</div>

<style>
  .verdict {
    margin-bottom: 10px;
  }
  .epilogue {
    margin: 0 0 10px;
    padding-left: 10px;
    border-left: 2px solid var(--line);
    font-size: 13px;
    line-height: 1.6;
    white-space: pre-line;
  }
  .consequence {
    border-left-color: var(--enemy);
  }
  .screen {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(320px, 26%) 1fr minmax(300px, 22%);
    grid-template-rows: auto 1fr auto;
    grid-template-areas:
      "top top top"
      "side map radio"
      "replay replay replay";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
    background: var(--surface);
  }
  aside {
    grid-area: side;
    background: var(--surface);
    padding: 16px 20px;
    overflow-y: auto;
  }
  .radio {
    grid-area: radio;
    padding: 0;
    min-height: 0;
  }
  main {
    grid-area: map;
    min-width: 0;
    min-height: 0;
  }
  h1 {
    margin: 0 0 8px;
    font-size: 18px;
  }
  h1.success {
    color: var(--civilian);
  }
  h1.aborted {
    color: var(--unknown);
  }
  h1.failed {
    color: var(--enemy);
  }
  h2 {
    margin-top: 18px;
  }
  table {
    border-collapse: collapse;
    font-size: 13px;
    width: 100%;
  }
  td {
    padding: 3px 6px 3px 0;
    vertical-align: top;
  }
  .sym {
    font-weight: 700;
    width: 2ch;
  }
  .good .sym,
  li.good {
    color: var(--civilian);
  }
  .partial .sym {
    color: var(--unknown);
  }
  .bad .sym,
  li.bad {
    color: var(--enemy);
  }
  ul {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
    line-height: 1.6;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
  .layers {
    display: flex;
    gap: 4px;
  }
  .replay {
    grid-area: replay;
    background: var(--surface);
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 16px 14px;
  }
  .replay h2 {
    margin: 0;
  }
  .speeds {
    display: flex;
    gap: 4px;
  }
  .play,
  .speeds button {
    padding: 2px 10px;
  }
  .timeline {
    position: relative;
    flex: 1;
    padding-bottom: 14px;
  }
  .timeline input {
    width: 100%;
  }
  .marks {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -4px;
    height: 16px;
  }
  .mark {
    position: absolute;
    transform: translateX(-50%);
    padding: 0 2px;
    border: none;
    background: none;
    font-size: 11px;
    line-height: 16px;
    color: var(--text-dim);
  }
  .mark.contact,
  .mark.compromised,
  .mark.alarm {
    color: var(--enemy);
  }
  .mark.codeword {
    color: var(--own);
  }
  .mark.secured {
    color: var(--civilian);
  }
  .mark.subdued {
    color: var(--civilian);
  }
  .mark.subdue_loud {
    color: var(--enemy);
  }
  .mark.taking_cover,
  .mark.not_found {
    color: var(--unknown);
  }
  .at {
    min-width: 16ch;
    color: var(--text-dim);
  }
  .stress {
    width: 100%;
    height: 70px;
    background: var(--bg);
    border: 1px solid var(--line);
  }
  .stress polyline {
    fill: none;
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
  }
  .stress .band {
    stroke: var(--line);
    stroke-dasharray: 2 2;
    vector-effect: non-scaling-stroke;
  }
  .stress .cursor {
    stroke: var(--text-dim);
    vector-effect: non-scaling-stroke;
  }
  .c0 {
    stroke: var(--own);
    color: var(--own);
  }
  .c1 {
    stroke: var(--unknown);
    color: var(--unknown);
  }
  .legend {
    display: flex;
    gap: 12px;
    margin: 4px 0 0;
  }
</style>
