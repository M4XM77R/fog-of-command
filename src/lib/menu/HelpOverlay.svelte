<script lang="ts">
  // F1 or ?: the keys, and what the current screen is for.
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import Controls from "./Controls.svelte";
</script>

<div class="veil" role="presentation" onclick={() => (game.helpOpen = false)}>
  <div class="help">
    <h2 class="mono">{t("help.title")}</h2>
    <p class="phase">{t(`hint.${game.phase}`)}</p>
    <Controls />
    <p class="close mono">{t("help.close")}</p>
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(5, 8, 7, 0.72);
  }
  .help {
    max-width: 560px;
    padding: 22px 26px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  h2 {
    margin: 0 0 10px;
    font-size: 13px;
    letter-spacing: 0.25em;
  }
  .phase {
    margin: 0 0 14px;
    line-height: 1.55;
    color: var(--own);
  }
  .close {
    margin: 14px 0 0;
    font-size: 11px;
    color: var(--text-dim);
  }
</style>
