<script lang="ts">
  // Simple form of the order builder from DESIGN.md: recipient + action + place.
  // Conditions and code words come later (M4).
  import { issueCommand } from "../api";
  import { t } from "../i18n";
  import type { Command, PlayerPicture, Pos, Waypoint } from "../types";

  let {
    picture,
    squadSelected,
    mapPoint = $bindable(),
  }: { picture: PlayerPicture; squadSelected: boolean; mapPoint: Pos | null } = $props();

  type Action = "halt" | "resume" | "advance";
  const actions: Action[] = ["halt", "resume", "advance"];

  let action = $state<Action>("advance");
  /** `wp:<index>` for a briefed waypoint, `map` for the point marked on the map. */
  let place = $state("");
  /** Number for the next map point name ("Point 1", "Point 2", ...). */
  let pointNumber = $state(1);
  let sending = $state(false);

  // A newly marked map point becomes the selected place.
  $effect(() => {
    if (mapPoint) place = "map";
    else if (place === "map") place = "";
  });

  const target = $derived.by((): Waypoint | null => {
    if (place === "map" && mapPoint) {
      return { name: t("cmd.point", { n: pointNumber }), pos: mapPoint };
    }
    if (place.startsWith("wp:")) {
      return picture.briefing.route[Number(place.slice(3))] ?? null;
    }
    return null;
  });

  const command = $derived.by((): Command | null => {
    if (action === "halt") return { type: "halt" };
    if (action === "resume") return { type: "resume" };
    return target ? { type: "set_route", data: [target] } : null;
  });

  async function send() {
    if (!command || !squadSelected) return;
    sending = true;
    try {
      await issueCommand(command);
      if (command.type === "set_route" && place === "map") {
        pointNumber += 1;
        mapPoint = null;
      }
    } finally {
      sending = false;
    }
  }
</script>

<div class="bar">
  <h2>{t("cmd.title")}</h2>

  <label>
    <span>{t("cmd.recipient")}</span>
    <select disabled>
      <option>{picture.briefing.callsign}</option>
    </select>
  </label>

  <div class="group" role="group" aria-label={t("cmd.action")}>
    <span>{t("cmd.action")}</span>
    {#each actions as a (a)}
      <button aria-pressed={action === a} onclick={() => (action = a)}>{t(`cmd.${a}`)}</button>
    {/each}
  </div>

  <label class:off={action !== "advance"}>
    <span>{t("cmd.place")}</span>
    <select bind:value={place} disabled={action !== "advance"}>
      <option value="" disabled>{t("cmd.pick_place")}</option>
      {#each picture.briefing.route as w, i (i)}
        <option value={`wp:${i}`}>{w.name}</option>
      {/each}
      {#if mapPoint}
        <option value="map">{t("cmd.map_point", { name: t("cmd.point", { n: pointNumber }) })}</option>
      {/if}
    </select>
  </label>

  <button class="send" disabled={!command || !squadSelected || sending} onclick={send}>
    {t("cmd.send")}
  </button>
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 10px 16px;
  }
  h2 {
    margin: 0;
  }
  label,
  .group {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  label > span,
  .group > span {
    font-size: 12px;
    color: var(--text-dim);
  }
  .off {
    opacity: 0.4;
  }
  select {
    min-width: 14ch;
  }
  .send {
    margin-left: auto;
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
    padding: 6px 24px;
  }
</style>
