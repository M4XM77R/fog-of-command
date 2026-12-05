<script lang="ts">
  import { game } from "../game.svelte";
  import { clock } from "../format";
  import { t } from "../i18n";
  import type { PlayerPicture } from "../types";

  let { picture }: { picture: PlayerPicture } = $props();
</script>

<div class="bar">
  <span class="mission">{t("top.mission", { name: picture.briefing.mission })}</span>
  <span class="clock mono">{clock(game.time)}</span>
  <button
    class="state mono"
    class:paused={game.paused}
    onclick={() => game.togglePause()}
    aria-pressed={game.paused}
  >
    {game.paused ? `❚❚ ${t("top.paused")}` : `▶ ${t("top.running")}`}
  </button>
  <span class="spacer"></span>
  <span class="dim">{t("top.hint")}</span>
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
  .state {
    padding: 2px 10px;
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
