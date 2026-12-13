<script lang="ts">
  // Esc during a mission: resume, controls, settings, restart, abort, main menu.
  // While open, mission time stands still (restored on close).
  import { onDestroy, onMount } from "svelte";
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { blip } from "../sound";
  import Controls from "./Controls.svelte";

  let wasPaused = false;
  let confirmLeave = $state(false);
  let showControls = $state(false);
  const running = $derived(game.phase === "running");

  onMount(() => {
    wasPaused = game.paused;
    if (game.phase === "running" && !game.paused) void game.setPaused(true);
  });
  onDestroy(() => {
    if (game.phase === "running" && !wasPaused && game.screen === "mission") void game.setPaused(false);
  });

  function close() {
    blip();
    game.menuOpen = false;
  }

  async function abort() {
    blip();
    await game.send({ type: "codeword", word: "abort" });
    game.menuOpen = false;
  }
</script>

<div class="veil" role="presentation" onclick={close}>
  <div class="menu" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <h2 class="mono">{t("pause.title")}</h2>
    {#if showControls}
      <Controls />
      <button onclick={() => (showControls = false)}>{t("nav.back")}</button>
    {:else if confirmLeave}
      <p>{game.isOperation ? t("pause.leave_operation") : t("pause.leave_question")}</p>
      <div class="row">
        <button class="danger" onclick={() => game.toMenu()}>{t("pause.leave_yes")}</button>
        <button onclick={() => (confirmLeave = false)}>{t("pause.leave_no")}</button>
      </div>
    {:else}
      <button class="main" onclick={close}>{t("pause.resume")}</button>
      <button onclick={() => (showControls = true)}>{t("pause.controls")}</button>
      <button onclick={() => (game.menuOpen = false, game.show("settings"))}>{t("pause.settings")}</button>
      {#if running}
        <button onclick={abort} title={t("pause.abort_note")}>{t("pause.abort")}</button>
      {/if}
      {#if !game.isOperation}
        <button onclick={() => game.restart(true)}>{t("pause.restart")}</button>
      {/if}
      <button onclick={() => (confirmLeave = true)}>{t("pause.leave")}</button>
    {/if}
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(5, 8, 7, 0.72);
  }
  .menu {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 320px;
    padding: 22px 24px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  h2 {
    margin: 0 0 8px;
    font-size: 13px;
    letter-spacing: 0.25em;
  }
  button {
    text-align: left;
    padding: 9px 14px;
  }
  .main {
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
  }
  .danger {
    border-color: var(--enemy);
    color: var(--enemy);
  }
  .row {
    display: flex;
    gap: 8px;
  }
  p {
    max-width: 320px;
    line-height: 1.5;
  }
</style>
