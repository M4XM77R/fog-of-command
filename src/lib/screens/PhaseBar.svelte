<script lang="ts">
  // Header of the phases before the mission: where the player is, back and next.
  import type { Snippet } from "svelte";
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import type { Phase } from "../types";

  let {
    back = null,
    next = null,
    nextLabel,
    onnext,
    extra,
  }: {
    back?: Phase | null;
    next?: Phase | null;
    nextLabel?: string;
    /** Instead of going to `next`. */
    onnext?: () => void;
    extra?: Snippet;
  } = $props();

  const phases: Phase[] = ["mission", "recon", "planning", "briefing", "running", "debrief"];
</script>

<div class="bar">
  <span class="mission">{game.briefing?.mission}</span>
  <ol class="steps">
    {#each phases as p (p)}
      <li class:current={game.phase === p}>{t(`phase.${p}`)}</li>
    {/each}
  </ol>
  <span class="spacer"></span>
  {@render extra?.()}
  {#if game.error}
    <span class="error mono">{game.error}</span>
  {/if}
  {#if back}
    <button onclick={() => game.goto(back)}>{t("nav.back")}</button>
  {/if}
  {#if next || onnext}
    <button class="next" onclick={() => (onnext ? onnext() : next && game.goto(next))}>
      {nextLabel ?? t("nav.next")}
    </button>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 16px;
  }
  .mission {
    font-weight: 600;
  }
  .steps {
    display: flex;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    color: var(--text-dim);
  }
  .steps .current {
    color: var(--own);
    font-weight: 600;
  }
  .spacer {
    flex: 1;
  }
  .error {
    color: var(--enemy);
    font-size: 12px;
  }
  .next {
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
    padding: 6px 24px;
  }
</style>
