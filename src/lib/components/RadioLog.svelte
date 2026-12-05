<script lang="ts">
  import { clock, clockTenths } from "../format";
  import { t } from "../i18n";
  import { reliabilityText, strengthText } from "../intel";
  import { gridRef } from "../format";
  import { isAlert, orderText, reportText } from "../text";
  import type { Briefing, ContactEntry, RadioEntry } from "../types";

  let { briefing, entries }: { briefing: Briefing; entries: RadioEntry[] } = $props();

  let list: HTMLOListElement | undefined = $state();

  function intelText(c: ContactEntry): string {
    return t("report.contact", {
      id: c.id,
      strength: strengthText(c.strength),
      pos: gridRef(c.pos),
      reliability: reliabilityText(c.reliability),
    });
  }

  // Keep the newest message in view.
  $effect(() => {
    void entries.length;
    list?.lastElementChild?.scrollIntoView({ block: "end" });
  });
</script>

<section>
  <h2>{t("radio.title")}</h2>
  <ol bind:this={list} class="mono">
    {#each briefing.objective_tips as tip (tip.id)}
      <li class="intel">
        <span class="time">{t("radio.briefing")}</span>
        <span class="from">{t("radio.informant")}</span>
        <span class="text">
          {t("mission.tip", { id: tip.id, building: tip.building })} ({reliabilityText(tip.reliability)})
          <span class="seen">{t("report.seen_at", { time: clock(tip.observed) })}</span>
        </span>
      </li>
    {/each}
    {#each briefing.intel as c (c.id)}
      <li class="intel">
        <span class="time">{t("radio.briefing")}</span>
        <span class="from">{t("radio.informant")}</span>
        <span class="text">
          {intelText(c)}
          <span class="seen">{t("report.seen_at", { time: clock(c.observed) })}</span>
        </span>
      </li>
    {/each}
    {#each entries as entry, i (i)}
      <li class={entry.type} class:alert={entry.type === "report" && isAlert(entry.kind)}>
        {#if entry.type === "order"}
          <span class="time">{clockTenths(entry.tick)}</span>
          <span class="from">{t("radio.control")}</span>
          <span class="text">{orderText(entry.command)}</span>
        {:else}
          <!-- Logged when Control heard it. If the unit sent it earlier, say so. -->
          <span class="time">{clockTenths(entry.received)}</span>
          <span class="from own">{entry.from}</span>
          <span class="text">
            {reportText(entry.kind)}
            {#if entry.received !== entry.tick}
              <span class="seen">{t("report.seen_at", { time: clockTenths(entry.tick) })}</span>
            {/if}
          </span>
        {/if}
      </li>
    {/each}
  </ol>
  {#if entries.length === 0}
    <p class="empty">{t("radio.empty")}</p>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: 12px;
  }
  .empty {
    color: var(--text-dim);
    font-size: 12px;
  }
  ol {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    user-select: text;
  }
  li {
    display: grid;
    grid-template-columns: auto auto 1fr;
    gap: 8px;
    padding: 3px 0;
    border-bottom: 1px solid var(--line);
  }
  .time {
    color: var(--text-dim);
  }
  .from {
    min-width: 7ch;
  }
  .own {
    color: var(--own);
  }
  .order .text {
    color: var(--text-dim);
  }
  .alert .text {
    color: var(--unknown);
  }
  .intel .from {
    color: var(--unknown);
  }
  .seen {
    color: var(--text-dim);
  }
</style>
