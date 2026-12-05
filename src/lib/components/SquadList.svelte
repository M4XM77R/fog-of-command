<script lang="ts">
  import { age } from "../format";
  import { t } from "../i18n";
  import type { PlayerPicture, Tick } from "../types";
  import StatusBadge from "./StatusBadge.svelte";

  let {
    picture,
    time,
    selected = $bindable(),
  }: { picture: PlayerPicture; time: Tick; selected: boolean } = $props();

  const fix = $derived(picture.last_position);
</script>

<section>
  <h2>{t("squads.title")}</h2>
  <button class="squad" aria-pressed={selected} onclick={() => (selected = true)}>
    <span class="head">
      <span class="key mono">1</span>
      <span class="callsign">{picture.briefing.callsign}</span>
    </span>
    <StatusBadge status={picture.status} />
    <span class="line">
      {fix ? t("squads.last_fix", { age: age(time - fix.tick) }) : t("squads.no_fix")}
    </span>
    <span class="line">
      {picture.reached.length > 0
        ? t("squads.reached", { list: picture.reached.join(", ") })
        : t("squads.reached_none")}
    </span>
  </button>
</section>

<style>
  section {
    padding: 12px;
  }
  .squad {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    text-align: left;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .key {
    border: 1px solid var(--line);
    border-radius: 2px;
    padding: 0 5px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .callsign {
    color: var(--own);
    font-weight: 600;
  }
  .line {
    font-size: 12px;
    color: var(--text-dim);
  }
</style>
