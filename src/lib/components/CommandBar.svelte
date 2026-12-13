<script lang="ts">
  // The order builder from DESIGN.md: recipient + action + place + condition,
  // plus the code words for all units.
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { orderText, wordText } from "../text";
  import { PLANNABLE_CODEWORDS } from "../types";
  import type { Action, Codeword, Command, PlayerPicture, Pos, SubdueAim, Waypoint } from "../types";

  let {
    picture,
    selected = $bindable(),
    mapPoints = $bindable(),
    aim = $bindable(null),
  }: { picture: PlayerPicture; selected: string | null; mapPoints: Pos[]; aim?: SubdueAim | null } = $props();

  type Kind = "halt" | "resume" | "advance" | "secure" | "subdue" | "report";

  let kind = $state<Kind>("advance");
  /** `p:<name>` for a known place, `map` for the points marked on the map. */
  let place = $state("");
  let building = $state("");
  /** Contact number to subdue, `null` until picked. */
  let target = $state<number | null>(null);
  /** `""`: now, else the code word to wait for. */
  let when = $state<Codeword | "">("");
  /** Number for the next map point name ("P1", "P2", ...). */
  let pointNumber = $state(1);
  let sending = $state(false);
  let abortArmed = $state(false);

  const unit = $derived(picture.units.find((u) => u.callsign === selected) ?? null);
  const kinds = $derived<Kind[]>(
    unit?.kind === "squad"
      ? picture.briefing.subdue
        ? ["halt", "resume", "advance", "secure", "subdue", "report"]
        : ["halt", "resume", "advance", "secure", "report"]
      : ["halt", "resume", "advance", "report"],
  );

  /** Contacts a squad could be sent after: own sightings not yet reported subdued. */
  const targets = $derived(
    picture.contacts
      .filter((c) => c.source.type === "unit" && c.detained === null)
      .map((c) => ({ id: c.id, number: Number(c.id.slice(1)) })),
  );
  $effect(() => {
    if (target !== null && !targets.some((c) => c.number === target)) target = null;
  });

  /** Control's own calls still waiting for the channel, with their text. */
  const outbox = $derived(
    picture.channel.outbox.map((call) => {
      const entry = game.radioLog.find((e) => e.type === "order" && e.call === call);
      return { call, text: entry?.type === "order" ? orderText(entry.command) : `#${call}` };
    }),
  );

  // Places the player knows: their own waypoints, buildings and the pickup point.
  const places = $derived.by((): Waypoint[] => {
    const seen = new Set<string>();
    const out: Waypoint[] = [];
    const add = (w: Waypoint) => {
      if (!seen.has(w.name)) {
        seen.add(w.name);
        out.push(w);
      }
    };
    for (const u of picture.units) for (const w of [...u.ordered_route, ...u.fallback]) add(w);
    for (const b of picture.briefing.buildings) add(b);
    const e = picture.briefing.exfil;
    if (e) add({ name: e.name, pos: e.centre });
    return out;
  });

  // Newly marked map points become the selected place.
  $effect(() => {
    if (mapPoints.length > 0) place = "map";
    else if (place === "map") place = "";
  });
  $effect(() => {
    if (!kinds.includes(kind)) kind = "advance";
  });

  const route = $derived.by((): Waypoint[] | null => {
    if (place === "map" && mapPoints.length > 0) {
      return mapPoints.map((pos, i) => ({ name: t("cmd.point", { n: pointNumber + i }), pos }));
    }
    const w = places.find((p) => `p:${p.name}` === place);
    return w ? [w] : null;
  });

  const action = $derived.by((): Action | null => {
    switch (kind) {
      case "halt":
        return { type: "halt" };
      case "resume":
        return { type: "resume" };
      case "advance":
        return route ? { type: "set_route", data: route } : null;
      case "secure":
        return building ? { type: "secure", data: building } : null;
      case "subdue":
        return target !== null ? { type: "subdue", data: target } : null;
      case "report":
        return { type: "report" };
    }
  });

  // Show the takedown range on the map while a subdue order is being built.
  $effect(() => {
    aim = kind === "subdue" && unit ? { unit: unit.callsign, contact: target !== null ? `C${target}` : null } : null;
  });
  const rangeM = $derived(Math.round((picture.briefing.subdue?.range ?? 0) / 1000));
  /** How far the picked contact is from where Control believes the squad is, in m. */
  const distanceM = $derived.by(() => {
    const c = picture.contacts.find((x) => x.id === `C${target}`);
    if (!unit || !c) return null;
    const p = unit.estimate.pos;
    return Math.round(Math.hypot(c.pos.x - p.x, c.pos.y - p.y) / 1000);
  });

  const command = $derived<Command | null>(
    unit && action ? { type: "order", to: unit.callsign, action, on: when === "" ? null : when } : null,
  );

  async function send() {
    if (!command) return;
    sending = true;
    try {
      await game.send(command);
      if (command.type === "order" && command.action.type === "set_route" && place === "map") {
        pointNumber += mapPoints.length;
        mapPoints = [];
      }
    } finally {
      sending = false;
    }
  }

  let disarm: ReturnType<typeof setTimeout> | undefined;
  async function sendWord(word: Codeword) {
    if (word === "abort" && !abortArmed) {
      abortArmed = true;
      clearTimeout(disarm);
      disarm = setTimeout(() => (abortArmed = false), 3000);
      return;
    }
    abortArmed = false;
    await game.send({ type: "codeword", word });
  }
</script>

<div class="bar">
  <div class="order">
    <h2>{t("cmd.title")}</h2>
    <label>
      <span>{t("cmd.recipient")}</span>
      <select bind:value={selected}>
        {#each picture.units.filter((u) => u.kind !== "post") as u (u.callsign)}
          <option value={u.callsign}>{u.callsign}</option>
        {/each}
      </select>
    </label>

    <div class="group" role="group" aria-label={t("cmd.action")}>
      {#each kinds as k (k)}
        <button aria-pressed={kind === k} onclick={() => (kind = k)}>{t(`cmd.${k}`)}</button>
      {/each}
    </div>

    {#if kind === "advance"}
      <label>
        <span>{t("cmd.place")}</span>
        <select bind:value={place}>
          <option value="" disabled>{t("cmd.pick_place")}</option>
          {#each places as w (w.name)}
            <option value={`p:${w.name}`}>{w.name}</option>
          {/each}
          {#if mapPoints.length > 0}
            <option value="map">
              {t("cmd.map_route", {
                points: mapPoints.map((_, i) => t("cmd.point", { n: pointNumber + i })).join(" → "),
              })}
            </option>
          {/if}
        </select>
      </label>
    {:else if kind === "secure"}
      <label>
        <span>{t("plan.building")}</span>
        <select bind:value={building}>
          <option value="" disabled>{t("cmd.pick_place")}</option>
          {#each picture.briefing.buildings as b (b.name)}
            <option value={b.name}>{b.name}</option>
          {/each}
        </select>
      </label>
    {:else if kind === "subdue"}
      <label>
        <span>{t("cmd.contact")}</span>
        <select bind:value={target}>
          <option value={null} disabled>
            {targets.length > 0 ? t("cmd.pick_contact") : t("cmd.no_contacts")}
          </option>
          {#each targets as c (c.id)}
            <option value={c.number}>{c.id}</option>
          {/each}
        </select>
      </label>
      <span class="hint mono" class:far={distanceM !== null && distanceM > rangeM}>
        {distanceM !== null
          ? t("cmd.subdue_distance", { id: `C${target}`, d: distanceM, range: rangeM })
          : t("cmd.subdue_range", { range: rangeM })}
      </span>
    {/if}

    <label>
      <span>{t("cmd.when")}</span>
      <select bind:value={when}>
        <option value="">{t("cmd.now")}</option>
        {#each PLANNABLE_CODEWORDS as w (w)}
          <option value={w}>{t("plan.on_word", { word: wordText(w) })}</option>
        {/each}
      </select>
    </label>

    <button class="send" disabled={!command || sending} onclick={send}>{t("cmd.send")}</button>
  </div>

  {#if outbox.length > 0}
    <div class="outbox">
      <h2>{t("cmd.outbox")}</h2>
      {#each outbox as o (o.call)}
        <span class="call mono">
          … {o.text}
          <button onclick={() => game.send({ type: "withdraw", call: o.call })} title={t("cmd.withdraw")}>✕</button>
        </span>
      {/each}
    </div>
  {/if}

  <div class="words" role="group" aria-label={t("cmd.words")}>
    <h2>{t("cmd.words")}</h2>
    {#each PLANNABLE_CODEWORDS as w (w)}
      <button class="mono" onclick={() => sendWord(w)}>{wordText(w)}</button>
    {/each}
    <button class="abort mono" class:armed={abortArmed} onclick={() => sendWord("abort")}>
      {abortArmed ? t("cmd.abort_confirm") : wordText("abort")}
    </button>
  </div>
</div>

<style>
  .hint {
    align-self: center;
    max-width: 260px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .hint.far {
    color: var(--unknown);
  }
  .bar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 16px;
  }
  .order,
  .outbox,
  .words {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }
  .words {
    gap: 8px;
  }
  .outbox {
    gap: 8px;
    font-size: 12px;
    color: var(--unknown);
  }
  .call button {
    padding: 0 6px;
    margin-left: 4px;
  }
  h2 {
    margin: 0;
    min-width: 11ch;
  }
  label,
  .group {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .group {
    gap: 4px;
  }
  label > span {
    font-size: 12px;
    color: var(--text-dim);
  }
  select {
    min-width: 12ch;
  }
  .send {
    margin-left: auto;
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
    padding: 6px 24px;
  }
  .abort {
    margin-left: auto;
    border-color: var(--enemy);
    color: var(--enemy);
  }
  .abort.armed {
    background: color-mix(in srgb, var(--enemy) 25%, var(--bg));
    color: var(--text);
  }
</style>
