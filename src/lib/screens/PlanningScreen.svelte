<script lang="ts">
  // Phase 3: routes, code words and the fallback for each squad.
  import MapView from "../components/MapView.svelte";
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { wordText } from "../text";
  import { PLANNABLE_CODEWORDS } from "../types";
  import type { Action, Briefing, Codeword, Plan, Pos, SquadPlan, Waypoint } from "../types";
  import PhaseBar from "./PhaseBar.svelte";

  let { briefing }: { briefing: Briefing } = $props();
  // The draft lives in `game`; edited there directly, since a prop must not be changed by its child.
  const plan = $derived(game.plan as Plan);

  type Target = "route" | "fallback" | Codeword;
  type Kind = "none" | "halt" | "resume" | "advance" | "secure" | "report";

  /** A click this close to a building or the pickup point snaps to it (mm). */
  const SNAP = 12_000;

  let squad = $state(0);
  let target = $state<Target>("route");

  const squads = $derived(briefing.units.filter((u) => u.kind === "squad"));
  const callsign = $derived(squads[squad]?.callsign ?? "");
  const sp = $derived<SquadPlan | undefined>(plan.squads[squad]);
  const order = $derived(
    target === "route" || target === "fallback" ? undefined : sp?.on_codeword.find((o) => o.codeword === target),
  );
  // A plan never holds a takedown (contacts only exist once the mission runs).
  const kind = $derived<Kind>(
    !order || order.action.type === "subdue"
      ? "none"
      : order.action.type === "set_route"
        ? "advance"
        : order.action.type,
  );
  /** The point list being edited, if any. */
  const points = $derived<Waypoint[] | null>(
    !sp
      ? null
      : target === "route"
        ? sp.route
        : target === "fallback"
          ? sp.fallback
          : order?.action.type === "set_route"
            ? order.action.data
            : null,
  );

  function usedNames(s: SquadPlan): Set<string> {
    const names = [...s.route, ...s.fallback].map((w) => w.name);
    for (const o of s.on_codeword) if (o.action.type === "set_route") names.push(...o.action.data.map((w) => w.name));
    return new Set(names);
  }

  function pointAt(pos: Pos, s: SquadPlan): Waypoint {
    const places: Waypoint[] = [...briefing.buildings];
    if (briefing.exfil) places.push({ name: briefing.exfil.name, pos: briefing.exfil.centre });
    const near = places.find((p) => Math.hypot(p.pos.x - pos.x, p.pos.y - pos.y) <= SNAP);
    if (near) return { ...near };
    const used = usedNames(s);
    const initial = callsign.charAt(0);
    let n = 1;
    while (used.has(`${initial}${n}`)) n += 1;
    return { name: `${initial}${n}`, pos };
  }

  function setPoints(list: Waypoint[]) {
    if (!sp) return;
    if (target === "route") sp.route = list;
    else if (target === "fallback") sp.fallback = list;
    else setAction({ type: "set_route", data: list });
  }

  function onpick(pos: Pos, shift: boolean) {
    if (!sp || points === null) return;
    const w = pointAt(pos, sp);
    setPoints(shift ? [...points, w] : [w]);
  }

  function setAction(action: Action | null) {
    if (!sp || target === "route" || target === "fallback") return;
    const word = target;
    const others = sp.on_codeword.filter((o) => o.codeword !== word);
    sp.on_codeword = action ? [...others, { codeword: word, action }] : others;
  }

  function setKind(k: Kind) {
    switch (k) {
      case "none":
        return setAction(null);
      case "halt":
        return setAction({ type: "halt" });
      case "resume":
        return setAction({ type: "resume" });
      case "advance":
        return setAction({ type: "set_route", data: [] });
      case "secure":
        return setAction({ type: "secure", data: briefing.buildings[0]?.name ?? "" });
    }
  }

  function onKeydown(event: KeyboardEvent) {
    const n = Number(event.key);
    if (n >= 1 && n <= squads.length) squad = n - 1;
  }

  const kinds: Kind[] = ["none", "halt", "resume", "advance", "secure"];
  const kindText = (k: Kind) => (k === "none" ? t("plan.nothing") : t(`cmd.${k}`));
</script>

<svelte:window onkeydown={onKeydown} />

<div class="screen">
  <header><PhaseBar next="briefing" /></header>
  <aside data-tutorial="sidebar">
    <h2>{t("plan.squads")}</h2>
    <div class="tabs">
      {#each squads as s, i (s.callsign)}
        <button aria-pressed={squad === i} onclick={() => (squad = i)}>
          <span class="key mono">{i + 1}</span>
          {s.callsign}
        </button>
      {/each}
    </div>

    <h2>{t("plan.edit")}</h2>
    <div class="targets">
      <button aria-pressed={target === "route"} onclick={() => (target = "route")}>{t("plan.route")}</button>
      <button aria-pressed={target === "fallback"} onclick={() => (target = "fallback")}>{t("plan.fallback")}</button>
      {#each PLANNABLE_CODEWORDS as w (w)}
        {@const has = sp?.on_codeword.some((o) => o.codeword === w)}
        <button class="word" class:set={has} aria-pressed={target === w} onclick={() => (target = w)}>
          {t("plan.on_word", { word: wordText(w) })}{has ? " ●" : ""}
        </button>
      {/each}
    </div>

    {#if target !== "route" && target !== "fallback"}
      <label class="row">
        <span>{t("plan.action")}</span>
        <select value={kind} onchange={(e) => setKind(e.currentTarget.value as Kind)}>
          {#each kinds as k (k)}
            <option value={k}>{kindText(k)}</option>
          {/each}
        </select>
      </label>
      {#if order?.action.type === "secure"}
        <label class="row">
          <span>{t("plan.building")}</span>
          <select
            value={order.action.data}
            onchange={(e) => setAction({ type: "secure", data: e.currentTarget.value })}
          >
            {#each briefing.buildings as b (b.name)}
              <option value={b.name}>{b.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    {/if}

    {#if points !== null}
      <ol class="points mono">
        {#each points as w, i (i)}
          <li>
            {w.name}
            <span class="dim">({Math.round(w.pos.x / 1000)}, {Math.round(w.pos.y / 1000)})</span>
          </li>
        {/each}
      </ol>
      {#if points.length === 0}
        <p class="dim">
          {target === "fallback"
            ? t("plan.fallback_empty", { exfil: briefing.exfil?.name ?? "-" })
            : t("plan.empty")}
        </p>
      {/if}
      <div class="row">
        <button disabled={points.length === 0} onclick={() => setPoints(points.slice(0, -1))}>{t("plan.undo")}</button>
        <button disabled={points.length === 0} onclick={() => setPoints([])}>{t("plan.clear")}</button>
      </div>
      <p class="hint">{t("plan.click_hint")}</p>
    {/if}
  </aside>
  <main data-tutorial="map">
    <MapView
      {briefing}
      {plan}
      selected={callsign}
      onpick={points !== null ? onpick : undefined}
      pickBuildings
      extent={game.menu?.post_sites.map((s) => s.pos) ?? []}
    />
  </main>
</div>

<style>
  .screen {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(320px, 26%) 1fr;
    grid-template-rows: auto 1fr;
    grid-template-areas:
      "top top"
      "side map";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
    background: var(--surface);
  }
  aside {
    grid-area: side;
    background: var(--surface);
    padding: 16px 20px;
    overflow-y: auto;
  }
  main {
    grid-area: map;
    min-width: 0;
    min-height: 0;
  }
  h2 {
    margin-top: 16px;
  }
  .tabs,
  .targets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .key {
    border: 1px solid var(--line);
    border-radius: 2px;
    padding: 0 4px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .word.set {
    color: var(--unknown);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 10px 0;
    font-size: 13px;
  }
  .row > span {
    color: var(--text-dim);
    font-size: 12px;
  }
  .points {
    margin: 10px 0 0;
    padding-left: 22px;
    font-size: 12px;
  }
  .dim,
  .hint {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
