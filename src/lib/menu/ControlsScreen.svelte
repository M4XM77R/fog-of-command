<script lang="ts">
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import Controls from "./Controls.svelte";

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") game.back();
  }
</script>

<svelte:window {onkeydown} />

<div class="page">
  <header>
    <button onclick={() => game.back()}>{t("nav.menu_back")}</button>
    <h1 class="mono">{t("controls.title")}</h1>
  </header>
  <section>
    <Controls />
    <p class="note">{t("controls.note")}</p>
  </section>
</div>

<style>
  .page {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  header {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 10px 16px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  h1 {
    margin: 0;
    font-size: 14px;
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }
  section {
    padding: 28px 36px;
  }
  .note {
    margin-top: 20px;
    color: var(--text-dim);
    max-width: 640px;
    line-height: 1.6;
  }
</style>
