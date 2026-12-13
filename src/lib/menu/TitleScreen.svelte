<script lang="ts">
  // Main menu: the name, a quiet operations room in the background, and the way in.
  import { onDestroy, onMount } from "svelte";
  import { game } from "../game.svelte";
  import { t, type TextKey } from "../i18n";
  import { ambience, blip, wake } from "../sound";
  import { quit } from "../api";
  import { updates } from "../update.svelte";
  import Backdrop from "./Backdrop.svelte";

  type Item = { key: TextKey; hint?: TextKey; act: () => void };

  const items = $derived.by((): Item[] => [
    {
      key: "menu.training",
      hint: game.progress?.training_done ? undefined : "menu.training_hint",
      act: () => void game.open("training"),
    },
    {
      key: "menu.campaign",
      hint: game.campaign ? undefined : "menu.campaign_hint",
      act: () => void game.openBase(),
    },
    { key: "menu.operations", act: () => game.show("operations") },
    { key: "menu.intro", act: () => game.show("intro") },
    { key: "menu.settings", act: () => game.show("settings") },
    { key: "menu.controls", act: () => game.show("controls") },
    { key: "menu.quit", act: () => void quit() },
  ]);

  // First start: the cursor waits on the training. Later: on operations.
  let cursor = $state(game.progress?.training_done ? 1 : 0);

  function choose(i: number) {
    wake();
    blip();
    items[i].act();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" || event.key === "s") {
      cursor = (cursor + 1) % items.length;
      blip();
    } else if (event.key === "ArrowUp" || event.key === "w") {
      cursor = (cursor + items.length - 1) % items.length;
      blip();
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      choose(cursor);
    }
  }

  // Now and then a distant call on the net.
  let timer: ReturnType<typeof setTimeout> | undefined;
  function schedule() {
    timer = setTimeout(
      () => {
        ambience();
        schedule();
      },
      2500 + Math.random() * 5000,
    );
  }
  onMount(schedule);
  onMount(() => void updates.check());
  onDestroy(() => clearTimeout(timer));
</script>

<svelte:window {onkeydown} />

<div class="title">
  <Backdrop />
  <div class="content">
    <p class="eyebrow mono">{t("menu.eyebrow")}</p>
    <h1 class="mono">{t("app.title")}</h1>
    <p class="tagline">{t("menu.tagline")}</p>
    <ul class="items" role="menu">
      {#each items as item, i (item.key)}
        <li role="none">
          <button
            role="menuitem"
            class="mono"
            class:current={cursor === i}
            onpointerenter={() => (cursor = i)}
            onclick={() => choose(i)}
          >
            <span class="caret">{cursor === i ? "▸" : " "}</span>
            {t(item.key)}
            {#if item.hint}<span class="hint">{t(item.hint)}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </div>
  {#if updates.available}
    <div class="update mono">
      <span>{t("update.available", { version: updates.available.version })}</span>
      <button disabled={updates.installing} onclick={() => void updates.install()}>
        {updates.installing ? t("update.installing") : t("update.install")}
      </button>
      {#if updates.failed}<span class="failed">{t("update.failed")}</span>{/if}
    </div>
  {/if}
  <p class="foot mono">{t("menu.foot")}</p>
</div>

<style>
  .update {
    position: absolute;
    right: 24px;
    top: 20px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border: 1px solid var(--unknown);
    background: var(--surface);
    color: var(--unknown);
    font-size: 13px;
  }
  .update .failed {
    color: var(--enemy);
  }
  .title {
    position: relative;
    height: 100%;
    overflow: hidden;
  }
  .content {
    position: absolute;
    left: 9%;
    top: 50%;
    transform: translateY(-50%);
    max-width: 560px;
  }
  .eyebrow {
    margin: 0 0 6px;
    color: var(--own);
    font-size: 12px;
    letter-spacing: 0.3em;
    text-transform: uppercase;
  }
  h1 {
    margin: 0;
    font-size: 52px;
    letter-spacing: 0.12em;
    font-weight: 700;
    text-transform: uppercase;
    text-shadow: 0 0 24px color-mix(in srgb, var(--own) 35%, transparent);
  }
  .tagline {
    margin: 8px 0 40px;
    color: var(--text-dim);
    font-size: 15px;
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .items button {
    display: block;
    width: 100%;
    text-align: left;
    background: none;
    border: none;
    border-left: 2px solid transparent;
    padding: 9px 12px;
    font-size: 17px;
    letter-spacing: 0.06em;
    color: var(--text-dim);
  }
  .items button.current {
    color: var(--text);
    border-left-color: var(--own);
    background: linear-gradient(90deg, color-mix(in srgb, var(--own) 16%, transparent), transparent);
  }
  .caret {
    display: inline-block;
    width: 1.2em;
    color: var(--own);
  }
  .hint {
    margin-left: 12px;
    font-size: 11px;
    color: var(--unknown);
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .foot {
    position: absolute;
    left: 9%;
    bottom: 24px;
    margin: 0;
    font-size: 11px;
    color: var(--text-dim);
  }
</style>
