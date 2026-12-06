<script lang="ts">
  // The instructor's card during the training, and a frame around the part of the
  // screen the current step is about. Display only: the backend decides the steps.
  import { onDestroy } from "svelte";
  import { game } from "../game.svelte";
  import { has, t } from "../i18n";
  import type { TutorialView } from "../types";

  let { tutorial }: { tutorial: TutorialView } = $props();

  const step = $derived(tutorial.step);
  const text = $derived.by(() => {
    if (!step) return "";
    const key = `tutorial.${tutorial.key}.${step.text}`;
    return has(key) ? t(key) : key;
  });
  const talking = $derived(step?.until.type === "continue");

  /** The highlighted element's box, followed every frame (layouts move). */
  let frame = $state<DOMRect | null>(null);
  let raf = 0;
  function follow() {
    const target = step?.highlight ? document.querySelector(`[data-tutorial="${step.highlight}"]`) : null;
    const box = target?.getBoundingClientRect() ?? null;
    if (
      box?.x !== frame?.x ||
      box?.y !== frame?.y ||
      box?.width !== frame?.width ||
      box?.height !== frame?.height
    ) {
      frame = box;
    }
    raf = requestAnimationFrame(follow);
  }
  raf = requestAnimationFrame(follow);
  onDestroy(() => cancelAnimationFrame(raf));

  let confirmSkip = $state(false);

  /** Keeps the card off the newest radio messages (bottom right) and off the
   * part it points at. */
  const place = $derived(
    game.phase === "running" ? "over-map-left" : game.phase === "debrief" ? "over-map-debrief" : "",
  );
</script>

{#if step}
  {#if frame}
    {@const left = Math.max(2, frame.x - 4)}
    {@const top = Math.max(2, frame.y - 4)}
    {@const right = Math.min(window.innerWidth - 2, frame.right + 4)}
    {@const bottom = Math.min(window.innerHeight - 2, frame.bottom + 4)}
    <div class="frame" style="left: {left}px; top: {top}px; width: {right - left}px; height: {bottom - top}px"></div>
  {/if}
  <aside class="card {place}" aria-live="polite">
    <header class="mono">
      <span class="who">{t("tutorial.speaker")}</span>
      <span class="where">
        {t("tutorial.progress", { chapter: step.chapter, chapters: tutorial.chapters, n: tutorial.index + 1, total: tutorial.total })}
      </span>
    </header>
    <p class="text">{text}</p>
    {#if tutorial.holds}
      <p class="hold mono">{t("tutorial.holds")}</p>
    {/if}
    <footer>
      {#if talking}
        <button class="go" onclick={() => game.continueTutorial()}>{t("tutorial.continue")}</button>
      {:else}
        <span class="todo mono">{t("tutorial.your_move")}</span>
      {/if}
      <span class="spacer"></span>
      {#if confirmSkip}
        <button class="skip" onclick={() => game.skipTutorial()}>{t("tutorial.skip_confirm")}</button>
        <button class="skip" onclick={() => (confirmSkip = false)}>{t("tutorial.skip_cancel")}</button>
      {:else}
        <button class="skip" onclick={() => (confirmSkip = true)}>{t("tutorial.skip")}</button>
      {/if}
    </footer>
  </aside>
{/if}

<style>
  .frame {
    position: fixed;
    z-index: 40;
    border: 2px solid var(--unknown);
    border-radius: 4px;
    pointer-events: none;
    box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.25);
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      border-color: color-mix(in srgb, var(--unknown) 40%, transparent);
    }
  }
  .card {
    position: fixed;
    z-index: 50;
    right: 20px;
    bottom: 84px;
    width: min(420px, 40vw);
    padding: 14px 16px 12px;
    background: #121a16;
    border: 1px solid var(--unknown);
    border-left-width: 4px;
    box-shadow: 0 8px 30px rgba(0, 0, 0, 0.6);
  }
  .card.over-map-left {
    right: auto;
    bottom: auto;
    top: 56px;
    left: max(236px, calc(18% + 16px));
  }
  .card.over-map-debrief {
    right: auto;
    left: max(336px, calc(26% + 16px));
  }
  header {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-size: 11px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .who {
    color: var(--unknown);
    font-weight: 700;
  }
  .where {
    color: var(--text-dim);
  }
  .text {
    margin: 10px 0;
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-line;
    user-select: text;
  }
  .hold {
    margin: 0 0 8px;
    font-size: 11px;
    color: var(--text-dim);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .go {
    border-color: var(--unknown);
    color: var(--unknown);
    font-weight: 600;
  }
  .todo {
    font-size: 12px;
    color: var(--unknown);
  }
  .skip {
    font-size: 12px;
    padding: 4px 10px;
    color: var(--text-dim);
  }
</style>
