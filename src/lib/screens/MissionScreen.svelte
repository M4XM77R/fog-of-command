<script lang="ts">
  // Phase 1: what the job is, by when, under which rules.
  import MapView from "../components/MapView.svelte";
  import { game } from "../game.svelte";
  import { clock } from "../format";
  import { has, t, tm } from "../i18n";
  import { reliabilityText } from "../intel";
  import type { Briefing } from "../types";
  import PhaseBar from "./PhaseBar.svelte";

  let { briefing }: { briefing: Briefing } = $props();

  /** Mission texts from the language file, by the mission's text key. */
  function text(part: string): string | null {
    const key = `mission.${briefing.text_key}.${part}`;
    return briefing.text_key && has(key) ? t(key, briefing.text_params) : null;
  }
  /** Story texts (M6): `story.<key>.<part>`. */
  function story(part: string): string | null {
    const key = `story.${briefing.text_key}.${part}`;
    return briefing.text_key && has(key) ? t(key, briefing.text_params) : null;
  }
  const rules = $derived(
    [1, 2, 3, 4, 5].map((n) => text(`roe${n}`)).filter((r): r is string => r !== null),
  );
</script>

<div class="screen">
  <header><PhaseBar next="recon" /></header>
  <aside data-tutorial="sidebar">
    <h1>{text("title") ?? briefing.mission}</h1>
    {#if story("dossier")}
      <p class="dossier">{story("dossier")}</p>
    {/if}
    <p>{text("summary") ?? t("mission.generic.summary")}</p>
    {#if text("objective")}
      <h2>{t("mission.objective")}</h2>
      <p>{text("objective")}</p>
    {/if}
    <h2>{t("mission.time")}</h2>
    <p class="mono">
      {briefing.time_limit > 0
        ? t("mission.time_value", { min: Math.round(briefing.time_limit / 600) })
        : t("mission.no_limit")}
    </p>
    <h2>{t("mission.units")}</h2>
    <ul>
      {#each briefing.units as u (u.callsign)}
        <li>
          <span class="own">{u.callsign}</span> · {u.class ? t(`class.${u.class}`) : t(`kind.${u.kind}`)}{u.experience
            ? ` · ${t(`experience.${u.experience}`)}`
            : ""}
          {#if text(`leader.${u.callsign}`)}
            <br /><span class="leader">{text(`leader.${u.callsign}`)}</span>
          {/if}
        </li>
      {/each}
    </ul>
    {#if rules.length > 0}
      <h2>{t("mission.roe")}</h2>
      <ol>
        {#each rules as r, i (i)}
          <li>{r}</li>
        {/each}
      </ol>
    {/if}
    {#if briefing.objective_tips.length > 0}
      <h2>{t("mission.intel")}</h2>
      {#each briefing.objective_tips as tip (tip.id)}
        <p class="tip mono">
          {tm("mission.tip", { id: tip.id, building: tip.building })}
          ({reliabilityText(tip.reliability)}, {t("report.seen_at", { time: clock(tip.observed) })})
        </p>
      {/each}
    {/if}
  </aside>
  <main data-tutorial="map"><MapView {briefing} postSites={game.menu?.post_sites ?? []} /></main>
</div>

<style>
  .screen {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(320px, 30%) 1fr;
    grid-template-rows: auto 1fr;
    grid-template-areas:
      "top top"
      "side map";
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
  main {
    grid-area: map;
    min-width: 0;
    min-height: 0;
  }
  h1 {
    margin: 0 0 12px;
    font-size: 20px;
  }
  h2 {
    margin-top: 18px;
  }
  p,
  li {
    font-size: 13px;
    line-height: 1.5;
  }
  ul,
  ol {
    margin: 0;
    padding-left: 20px;
  }
  .own {
    color: var(--own);
    font-weight: 600;
  }
  .dossier {
    padding-left: 10px;
    border-left: 2px solid var(--line);
    color: var(--text-dim);
    white-space: pre-line;
  }
  .leader {
    color: var(--text-dim);
    font-size: 12px;
  }
  .tip {
    color: var(--unknown);
    font-size: 12px;
  }
</style>
