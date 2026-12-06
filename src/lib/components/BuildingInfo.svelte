<script lang="ts">
  // What is known about a building: the latest report and any informant tip.
  import { clock } from "../format";
  import { t, tm } from "../i18n";
  import { reliabilityText } from "../intel";
  import { buildingText } from "../text";
  import type { BuildingEntry, ObjectiveTip } from "../types";

  let {
    building,
    tips,
    onclose,
  }: { building: BuildingEntry; tips: ObjectiveTip[]; onclose: () => void } = $props();

  const report = $derived(building.report);
</script>

<div class="panel" role="dialog" aria-label={t("building.title", { name: building.name })}>
  <h2>{t("building.title", { name: building.name })}</h2>
  {#if report}
    <dl class="mono">
      <dt>{t("building.occupants")}</dt>
      <dd>{buildingText(report.persons, report.armed)}</dd>
      <dt>{t("contact.source")}</dt>
      <dd>{report.source.type === "unit" ? t("source.unit", { callsign: report.source.callsign }) : t("source.informant")}</dd>
      <dt>{t("contact.reliability")}</dt>
      <dd>{reliabilityText(report.reliability)}</dd>
      <dt>{t("contact.seen")}</dt>
      <dd>{clock(report.observed)}</dd>
      <dt>{t("contact.received")}</dt>
      <dd>{clock(report.received)}</dd>
    </dl>
  {:else}
    <p class="dim">{t("building.no_report")}</p>
  {/if}
  {#each tips as tip (tip.id)}
    <p class="tip mono">
      {tm("mission.tip", { id: tip.id, building: tip.building })}
      ({reliabilityText(tip.reliability)}, {t("report.seen_at", { time: clock(tip.observed) })})
    </p>
  {/each}
  <button onclick={onclose}>{t("contact.close")}</button>
</div>

<style>
  .panel {
    position: absolute;
    top: 12px;
    right: 12px;
    width: 320px;
    padding: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 3px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0 0 10px;
    font-size: 12px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
  }
  .dim {
    color: var(--text-dim);
    font-size: 12px;
  }
  .tip {
    color: var(--unknown);
    font-size: 12px;
  }
</style>
