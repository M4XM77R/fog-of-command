<script lang="ts">
  import { clockTenths, gridRef } from "../format";
  import { t } from "../i18n";
  import type { Command, RadioEntry, ReportKind } from "../types";

  let { callsign, entries }: { callsign: string; entries: RadioEntry[] } = $props();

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
    }
  }

  // Keep the newest message in view.
  $effect(() => {
    void entries.length;
    list?.lastElementChild?.scrollIntoView({ block: "end" });
  });
</script>

<section>
  <h2>{t("radio.title")}</h2>
  {#if entries.length === 0}
    <p class="empty">{t("radio.empty")}</p>
  {/if}
  <ol bind:this={list} class="mono">
    {#each entries as entry, i (i)}
      <li class={entry.type}>
        <span class="time">{clockTenths(entry.tick)}</span>
        {#if entry.type === "order"}
          <span class="from">{t("radio.control")}</span>
          <span class="text">{orderText(entry.command)}</span>
        {:else}
          <span class="from own">{callsign}</span>
          <span class="text">{reportText(entry.kind)}</span>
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
</style>
