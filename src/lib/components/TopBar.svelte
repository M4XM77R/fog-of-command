<script lang="ts">
  import { game, SPEEDS } from "../game.svelte";
  import { clock, duration } from "../format";
  import { t } from "../i18n";
  import type { Briefing } from "../types";

  let { briefing }: { briefing: Briefing } = $props();
</script>

<div class="bar">
  <span class="mission">{t("top.mission", { name: briefing.mission })}</span>
  <span class="clock mono">{clock(game.time)}</span>
  {#if briefing.time_limit > 0}
    <span class="dawn mono" class:late={briefing.time_limit - game.time < 6000}>
      {t("top.dawn", { time: duration(briefing.time_limit - game.time) })}
    </span>
  {/if}
  <button
    class="state mono"
    class:paused={game.paused}
    onclick={() => game.togglePause()}
    aria-pressed={game.paused}
  >
    {game.paused ? `❚❚ ${t("top.paused")}` : `▶ ${t("top.running")}`}
  </button>
  <span class="speeds" role="group">
    {#each SPEEDS as s (s)}
      <button class="mono" aria-pressed={game.speed === s} onclick={() => game.setSpeed(s)}>
        {t("top.speed", { n: s })}
      </button>
    {/each}
  </span>
  <span class="spacer"></span>
  <span class="dim">{t("top.hint", { n: briefing.units.length })}</span>
  <span class="dim mono">{t("top.seed", { seed: game.seed })}</span>
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 16px;
  }
  .clock {
    font-size: 22px;
    letter-spacing: 0.05em;
  }
  .dawn {
    color: var(--text-dim);
  }
  .dawn.late {
    color: var(--unknown);
  }
  .state,
  .speeds button {
    padding: 2px 10px;
  }
  .speeds {
    display: flex;
    gap: 4px;
  }
  .state.paused {
    color: var(--unknown);
    border-color: var(--unknown);
  }
  .spacer {
    flex: 1;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
