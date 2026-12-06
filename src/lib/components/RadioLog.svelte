<script lang="ts">
  import { clock, clockTenths } from "../format";
  import { t, tm } from "../i18n";
  import { reliabilityText, strengthText } from "../intel";
  import { gridRef } from "../format";
  import { heardText, isAlert, orderText, reportText } from "../text";
  import type { Briefing, ContactEntry, RadioEntry, ReportKind } from "../types";

  let {
    briefing,
    entries,
    unscrambled = new Map(),
  }: {
    briefing: Briefing;
    entries: RadioEntry[];
    /** Debrief only: garbled reports in clear, by log index. */
    unscrambled?: Map<number, ReportKind>;
  } = $props();

  /** Call number to the order text, for withdrawn calls. */
  const calls = $derived(
    new Map(entries.flatMap((e) => (e.type === "order" ? [[e.call, orderText(e.command)] as const] : []))),
  );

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
          {tm("mission.tip", { id: tip.id, building: tip.building })} ({reliabilityText(tip.reliability)})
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
      <li
        class="{entry.type} {entry.type === 'report' ? entry.tone : ''}"
        class:alert={entry.type === "report" && isAlert(entry.kind)}
        class:garbled={entry.type === "report" && entry.gaps.length > 0}
      >
        {#if entry.type === "order"}
          <span class="time">{clockTenths(entry.tick)}</span>
          <span class="from">{t("radio.control")}</span>
          <span class="text">{orderText(entry.command)}</span>
        {:else if entry.type === "withdrawn"}
          <span class="time">{clockTenths(entry.tick)}</span>
          <span class="from">{t("radio.control")}</span>
          <span class="text">✕ {calls.get(entry.call) ?? ""} {t("order.withdraw")}</span>
        {:else}
          <!-- Logged when Control heard it. If the unit sent it earlier, say so. -->
          {@const clear = unscrambled.get(i)}
          <span class="time">{clockTenths(entry.received)}</span>
          <span class="from own">{entry.from}</span>
          <span class="text">
            {heardText(entry)}
            {#if entry.received !== entry.tick}
              <span class="seen">{t("report.seen_at", { time: clockTenths(entry.tick) })}</span>
            {/if}
            {#if clear}
              <span class="was">{t("replay.was", { text: reportText(clear) })}</span>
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
  .withdrawn .text {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  /* Tone is heard in the words; the type only leans a little. */
  .shaken .text {
    font-style: italic;
  }
  .garbled .text {
    letter-spacing: 0.02em;
  }
  .was {
    display: block;
    color: var(--civilian);
  }
</style>
