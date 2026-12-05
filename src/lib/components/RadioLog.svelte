<script lang="ts">
  import { clock, clockTenths, gridRef } from "../format";
  import { t } from "../i18n";
  import { reliabilityText, strengthText } from "../intel";
  import type { Command, ContactEntry, RadioEntry, ReportKind } from "../types";

  let {
    callsign,
    intel,
    entries,
  }: { callsign: string; intel: ContactEntry[]; entries: RadioEntry[] } = $props();

  let list: HTMLOListElement | undefined = $state();

  function orderText(command: Command): string {
    switch (command.type) {
      case "halt":
        return t("order.halt", { to: callsign });
      case "resume":
        return t("order.resume", { to: callsign });
      case "set_route":
        return t("order.set_route", {
          to: callsign,
          points: command.data.map((w) => w.name).join(", "),
        });
    }
  }

  function reportText(kind: ReportKind): string {
    switch (kind.type) {
      case "acknowledged":
        return t(`ack.${kind.data}`);
      case "waypoint_reached":
        return t("report.waypoint_reached", {
          waypoint: kind.data.waypoint,
          pos: gridRef(kind.data.pos),
        });
      case "position":
        return t("report.position", { pos: gridRef(kind.data) });
      case "route_complete":
        return t("report.route_complete");
      case "contact":
        return t("report.contact", {
          id: `C${kind.data.contact}`,
          strength: strengthText(kind.data.strength),
          pos: gridRef(kind.data.pos),
          reliability: reliabilityText(kind.data.reliability),
        });
      case "contact_lost":
        return t("report.contact_lost", { id: `C${kind.data.contact}` });
    }
  }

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
  {#if entries.length === 0 && intel.length === 0}
    <p class="empty">{t("radio.empty")}</p>
  {/if}
  <ol bind:this={list} class="mono">
    {#each intel as c (c.id)}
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
      <li class={entry.type}>
        {#if entry.type === "order"}
          <span class="time">{clockTenths(entry.tick)}</span>
          <span class="from">{t("radio.control")}</span>
          <span class="text">{orderText(entry.command)}</span>
        {:else}
          <!-- Logged when Control heard it. If the squad sent it earlier, say so. -->
          <span class="time">{clockTenths(entry.received)}</span>
          <span class="from own">{callsign}</span>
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
  .intel .from {
    color: var(--unknown);
  }
  .seen {
    color: var(--text-dim);
  }
</style>
