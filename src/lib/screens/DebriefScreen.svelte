<script lang="ts">
  // Phase 6: the truth next to the player's own picture, and the assessment.
  import MapView, { type Layer } from "../components/MapView.svelte";
  import RadioLog from "../components/RadioLog.svelte";
  import { game } from "../game.svelte";
  import { clock, duration } from "../format";
  import { t } from "../i18n";
  import { strengthText } from "../intel";
  import type { Debrief, Detail, Grade, Outcome, PlayerPicture, RadioEntry } from "../types";
  import PhaseBar from "./PhaseBar.svelte";

  let {
    debrief,
    picture,
    entries,
  }: { debrief: Debrief; picture: PlayerPicture; entries: RadioEntry[] } = $props();

  let layer = $state<Layer>("both");
  const layers: Layer[] = ["picture", "truth", "both"];

  const symbols: Record<Grade, string> = { good: "✓", partial: "~", bad: "✗" };

  function outcomeText(o: Outcome): string {
    return o.type === "failed" ? t(`outcome.failed.${o.reason}`) : t(`outcome.${o.type}`);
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
        return t("detail.time_left", { time: duration(d.left) });
      case "dawn":
        return t("detail.dawn");
    }
  }
</script>

<div class="screen">
  <header>
    <PhaseBar nextLabel={t("nav.restart")} onnext={() => game.restart()}>
      {#snippet extra()}
        <span class="layers" role="group">
          {#each layers as l (l)}
            <button aria-pressed={layer === l} onclick={() => (layer = l)}>{t(`map.layer_${l}`)}</button>
          {/each}
        </span>
      {/snippet}
    </PhaseBar>
  </header>
  <aside>
    <h1 class={debrief.outcome.type}>{outcomeText(debrief.outcome)}</h1>
    <p class="mono dim">
      {t("debrief.ended", { time: clock(debrief.ended_at) })} ·
      {debrief.alarm_at !== null ? t("debrief.alarm", { time: clock(debrief.alarm_at) }) : t("debrief.no_alarm")}
    </p>

    <h2>{t("debrief.grades")}</h2>
    <table>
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
            : t("debrief.enemy_unseen", { strength: strengthText(e.strength) })}
        </li>
      {/each}
    </ul>

    <h2>{t("debrief.buildings")}</h2>
    <ul>
      {#each debrief.buildings as b (b.name)}
        <li>
          {t("debrief.building", { name: b.name, civilians: b.civilians, guards: b.guards })}{b.objective
            ? ` · ${t("debrief.objective_here")}`
            : ""}
        </li>
      {/each}
    </ul>
  </aside>
  <main>
    <MapView briefing={picture.briefing} {picture} {debrief} {layer} time={debrief.ended_at} extent={game.menu?.post_sites.map((s) => s.pos) ?? []} />
  </main>
  <aside class="radio"><RadioLog briefing={picture.briefing} {entries} /></aside>
</div>

<style>
  .screen {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(320px, 26%) 1fr minmax(300px, 22%);
    grid-template-rows: auto 1fr;
    grid-template-areas:
      "top top top"
      "side map radio";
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
</style>
