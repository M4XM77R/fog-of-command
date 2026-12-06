<script lang="ts">
  import { game, SPEEDS } from "../game.svelte";
  import { clock, duration } from "../format";
  import { t } from "../i18n";
  import type { Briefing } from "../types";

  let { briefing }: { briefing: Briefing } = $props();

  const channel = $derived(game.picture?.channel ?? null);
  const speaker = $derived.by(() => {
    const air = channel?.on_air;
    if (!air) return null;
    const [who, ends] = air;
    const left = Math.max(1, Math.ceil((ends - game.time) / 10));
    const text =
      who.type === "control"
        ? t("top.channel_control")
        : who.type === "unit"
          ? t("top.channel_unit", { callsign: who.data })
          : t("top.channel_static");
    return { kind: who.type, text, left };
  });
</script>

<div class="bar">
  <button class="menu mono" onclick={() => (game.menuOpen = true)} title={t("nav.menu_key")}>☰</button>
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
  {#if briefing.radio_net}
    <!-- The channel: who talks, how long still, and how many of Control's calls wait. -->
    <span class="channel mono" data-tutorial="channel" class:busy={speaker !== null} class:static={speaker?.kind === "static"}>
      <span class="dim">{t("top.channel")}</span>
      {#if speaker}
        {speaker.text} <span class="dim">{t("top.channel_left", { s: speaker.left })}</span>
      {:else}
        {t("top.channel_free")}
      {/if}
      {#if channel && channel.outbox.length > 0}
        <span class="waiting">· {t("top.waiting", { n: channel.outbox.length })}</span>
      {/if}
    </span>
  {/if}
  <span class="spacer"></span>
  <button class="mute" aria-pressed={game.muted} onclick={() => game.toggleMute()}>
    {game.muted ? `🔇 ${t("top.unmute")}` : `🔊 ${t("top.mute")}`}
  </button>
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
  .channel {
    display: flex;
    gap: 6px;
    align-items: baseline;
    min-width: 26ch;
    padding: 2px 8px;
    border: 1px solid var(--line);
    border-radius: 2px;
  }
  .channel.busy {
    border-color: var(--own);
  }
  .channel.static {
    border-color: var(--unknown);
    color: var(--unknown);
  }
  .waiting {
    color: var(--unknown);
  }
  .menu,
  .mute {
    padding: 2px 10px;
    font-size: 12px;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
