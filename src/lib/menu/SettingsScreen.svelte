<script lang="ts">
  // Settings, stored by the backend in the save file.
  import { game, SPEEDS } from "../game.svelte";
  import { t } from "../i18n";
  import { blip, wake } from "../sound";

  const s = $derived(game.settings);

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") game.back();
  }

  function test() {
    wake();
    blip();
  }
</script>

<svelte:window {onkeydown} />

<div class="page">
  <header>
    <button onclick={() => game.back()}>{t("nav.menu_back")}</button>
    <h1 class="mono">{t("settings.title")}</h1>
  </header>
  {#if s}
    <section>
      <label class="row">
        <span>{t("settings.sound")}</span>
        <input type="checkbox" checked={s.sound} onchange={(e) => game.changeSettings({ sound: e.currentTarget.checked })} />
      </label>
      <label class="row">
        <span>{t("settings.volume")}</span>
        <input
          type="range"
          min="0"
          max="100"
          step="5"
          value={s.volume}
          disabled={!s.sound}
          onchange={(e) => (game.changeSettings({ volume: Number(e.currentTarget.value) }), test())}
        />
        <span class="mono value">{s.volume} %</span>
      </label>
      <label class="row">
        <span>{t("settings.hints")}</span>
        <input type="checkbox" checked={s.hints} onchange={(e) => game.changeSettings({ hints: e.currentTarget.checked })} />
        <span class="note">{t("settings.hints_note")}</span>
      </label>
      <div class="row">
        <span>{t("settings.start_speed")}</span>
        <span class="speeds" role="group">
          {#each SPEEDS as n (n)}
            <button class="mono" aria-pressed={s.start_speed === n} onclick={() => game.changeSettings({ start_speed: n })}>
              {t("top.speed", { n })}
            </button>
          {/each}
        </span>
      </div>
      <label class="row">
        <span>{t("settings.fullscreen")}</span>
        <input
          type="checkbox"
          checked={s.fullscreen}
          onchange={(e) => game.changeSettings({ fullscreen: e.currentTarget.checked })}
        />
      </label>
      {#if game.error}<p class="error mono">{game.error}</p>{/if}
    </section>
  {/if}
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
    max-width: 720px;
  }
  .row {
    display: grid;
    grid-template-columns: 220px auto 1fr;
    align-items: center;
    gap: 14px;
    padding: 14px 0;
    border-bottom: 1px solid var(--line);
    font-size: 15px;
  }
  input[type="checkbox"] {
    width: 18px;
    height: 18px;
    accent-color: var(--own);
  }
  input[type="range"] {
    width: 220px;
    accent-color: var(--own);
  }
  .value,
  .note {
    color: var(--text-dim);
    font-size: 12px;
  }
  .speeds {
    display: flex;
    gap: 6px;
  }
  .error {
    color: var(--enemy);
    font-size: 12px;
  }
</style>
