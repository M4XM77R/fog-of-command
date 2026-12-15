<script lang="ts">
  // Draws what the player knows: the briefed map, the plan or the reported picture.
  // The truth only appears in the debrief, from the `Debrief` the backend sends then.
  import { age, fade, metres } from "../format";
  import { t, tm } from "../i18n";
  import { buildingText } from "../text";
  import type {
    BuildingEntry,
    Briefing,
    Debrief,
    Plan,
    PlayerPicture,
    Pos,
    ReplayFrame,
    SubdueAim,
    Tick,
    UnitKind,
    Waypoint,
  } from "../types";
  import BuildingInfo from "./BuildingInfo.svelte";
  import ContactInfo from "./ContactInfo.svelte";

  export type Layer = "picture" | "truth" | "both";

  let {
    briefing,
    time = 0,
    picture = null,
    plan = null,
    debrief = null,
    truth = null,
    layer = "picture",
    postSites = [],
    postRange = 0,
    chosenSite = null,
    selected = null,
    mapPoints = [],
    onpick,
    pickBuildings = false,
    extent = [],
    aim = null,
  }: {
    briefing: Briefing;
    time?: Tick;
    picture?: PlayerPicture | null;
    plan?: Plan | null;
    debrief?: Debrief | null;
    /** Replay: the truth at the shown moment (instead of the end). */
    truth?: ReplayFrame["truth"] | null;
    layer?: Layer;
    postSites?: Waypoint[];
    postRange?: number;
    chosenSite?: number | null;
    /** Callsign of the unit to highlight. */
    selected?: string | null;
    /** Points the player marked for an order. */
    mapPoints?: Pos[];
    /** Map clicks. Without it the map is only for looking. */
    onpick?: (pos: Pos, shift: boolean) => void;
    /** Clicks on buildings go to `onpick` (planning) instead of showing details. */
    pickBuildings?: boolean;
    /** More points the map must show, so it keeps its size between phases. */
    extent?: Pos[];
    /** A takedown being ordered: ring of the range around the squad. */
    aim?: SubdueAim | null;
  } = $props();

  const MARGIN_M = 30;

  let svg: SVGSVGElement | undefined = $state();
  let selectedContact = $state<string | null>(null);
  let selectedBuilding = $state<string | null>(null);

  const showPicture = $derived(layer !== "truth");
  const showTruth = $derived(debrief !== null && layer !== "picture");
  /** Enemies and units as they really were: at the replay moment, else at the end. */
  const truthEnemies = $derived(
    truth
      ? truth.enemies.map((e) => ({
          start: e.pos,
          pos: e.pos,
          strength: e.strength,
          searching: e.searching,
          detained: e.detained,
        }))
      : (debrief?.enemies ?? []).map((e) => ({ ...e, searching: false })),
  );
  const truthUnits = $derived(truth?.units ?? debrief?.units ?? []);
  const contacts = $derived(picture?.contacts ?? briefing.intel);
  const buildings = $derived<BuildingEntry[]>(
    picture?.buildings ?? briefing.buildings.map((b) => ({ name: b.name, pos: b.pos, report: null })),
  );
  const contact = $derived(contacts.find((c) => c.id === selectedContact) ?? null);
  // Places that already carry a name label on the map; a waypoint there needs no second one.
  const labelled = $derived(
    new Set([...briefing.buildings.map((b) => b.name), ...(briefing.exfil ? [briefing.exfil.name] : [])]),
  );
  const building = $derived(buildings.find((b) => b.name === selectedBuilding) ?? null);

  // Map extent in metres, from the fixed map only, so it never jumps.
  const bounds = $derived.by(() => {
    const pts: [number, number, number][] = [
      ...briefing.units.map((u) => [u.start.x, u.start.y, 0] as [number, number, number]),
      ...briefing.buildings.map((b) => [b.pos.x, b.pos.y, 0] as [number, number, number]),
      ...briefing.no_go_zones.map((z) => [z.centre.x, z.centre.y, z.radius] as [number, number, number]),
      ...briefing.dead_zones.map((z) => [z.centre.x, z.centre.y, z.radius] as [number, number, number]),
      ...briefing.phase_lines.flatMap((l) => [
        [l.from.x, l.from.y, 0] as [number, number, number],
        [l.to.x, l.to.y, 0] as [number, number, number],
      ]),
      ...briefing.intel.map((c) => [c.pos.x, c.pos.y, 0] as [number, number, number]),
      ...postSites.map((s) => [s.pos.x, s.pos.y, 0] as [number, number, number]),
      ...extent.map((p) => [p.x, p.y, 0] as [number, number, number]),
    ];
    if (briefing.exfil) pts.push([briefing.exfil.centre.x, briefing.exfil.centre.y, briefing.exfil.radius]);
    if (briefing.battle) {
      const b = briefing.battle.sector;
      pts.push([b.centre.x, b.centre.y, b.radius + briefing.battle.fire_range]);
    }
    // Small test missions: include the planned and ordered routes too.
    for (const s of plan?.squads ?? []) for (const w of s.route) pts.push([w.pos.x, w.pos.y, 0]);
    for (const u of picture?.units ?? []) for (const w of u.ordered_route) pts.push([w.pos.x, w.pos.y, 0]);
    const xs0 = pts.map(([x, , r]) => metres(x - r));
    const xs1 = pts.map(([x, , r]) => metres(x + r));
    const ys0 = pts.map(([, y, r]) => metres(y - r));
    const ys1 = pts.map(([, y, r]) => metres(y + r));
    return {
      minX: Math.min(...xs0) - MARGIN_M,
      maxX: Math.max(...xs1) + MARGIN_M,
      minY: Math.min(...ys0) - MARGIN_M,
      maxY: Math.max(...ys1) + MARGIN_M,
    };
  });
  const span = $derived(Math.max(bounds.maxX - bounds.minX, bounds.maxY - bounds.minY));
  /** Text and symbol size in metres, so they scale with the map. */
  const u = $derived(span / 70);
  const gridStep = $derived(span > 400 ? 50 : 10);
  // SVG y grows downwards, the map's y (north) upwards.
  const viewBox = $derived(
    `${bounds.minX} ${-bounds.maxY} ${bounds.maxX - bounds.minX} ${bounds.maxY - bounds.minY}`,
  );

  // Grid covers more than the view so letterboxed areas are not empty.
  const grid = $derived.by(() => {
    const from = (v: number) => Math.floor((v - span) / gridStep) * gridStep;
    const to = (v: number) => Math.ceil((v + span) / gridStep) * gridStep;
    const xs: number[] = [];
    const ys: number[] = [];
    for (let x = from(bounds.minX); x <= to(bounds.maxX); x += gridStep) xs.push(x);
    for (let y = from(bounds.minY); y <= to(bounds.maxY); y += gridStep) ys.push(y);
    return { xs, ys, x0: from(bounds.minX), x1: to(bounds.maxX), y0: from(bounds.minY), y1: to(bounds.maxY) };
  });

  const sx = (p: Pos) => metres(p.x);
  const sy = (p: Pos) => -metres(p.y);
  const polyline = (ps: Pos[]) => ps.map((p) => `${sx(p)},${sy(p)}`).join(" ");
  const last = (start: Pos, ws: Waypoint[]) => (ws.length > 0 ? ws[ws.length - 1].pos : start);

  /** Planned routes per squad (planning and briefing). */
  const planned = $derived(
    plan && !picture
      ? briefing.units
          .filter((b) => b.kind === "squad")
          .map((b, i) => {
            const s = plan.squads[i];
            const end = last(b.start, s?.route ?? []);
            return {
              callsign: b.callsign,
              route: [b.start, ...(s?.route ?? []).map((w) => w.pos)],
              waypoints: s?.route ?? [],
              fallback: [end, ...(s?.fallback.length ? s.fallback.map((w) => w.pos) : briefing.exfil ? [briefing.exfil.centre] : [])],
              words: (s?.on_codeword ?? [])
                .filter((o) => o.action.type === "set_route")
                .map((o) => (o.action.type === "set_route" ? [end, ...o.action.data.map((w) => w.pos)] : [])),
            };
          })
      : [],
  );

  /** Units where the player believes they are. */
  const units = $derived(
    briefing.units.map((b) => {
      const p = picture?.units.find((x) => x.callsign === b.callsign) ?? null;
      const fix = p?.last_position ?? null;
      // Dead reckoning from the backend: where Control believes the unit is now.
      const est = p?.estimate ?? null;
      return { brief: b, picture: p, fix, pos: est?.pos ?? fix?.pos ?? b.start, radius: est?.radius ?? 0 };
    }),
  );

  /** Range ring and line to the target while a subdue order is built. */
  const reach = $derived.by(() => {
    const range = briefing.subdue?.range ?? 0;
    const from = units.find((x) => x.brief.callsign === aim?.unit);
    if (!aim || !from || range <= 0) return null;
    const c = contacts.find((x) => x.id === aim.contact) ?? null;
    const d = c ? Math.hypot(c.pos.x - from.pos.x, c.pos.y - from.pos.y) : null;
    return { pos: from.pos, range, target: c?.pos ?? null, d, inside: d !== null && d <= range };
  });

  const kindShape = (kind: UnitKind, s: number) =>
    kind === "squad"
      ? `M${-s * 1.4} ${-s} H${s * 1.4} V${s} H${-s * 1.4} Z`
      : kind === "drone"
        ? `M0 ${-s * 1.3} L${s * 1.3} 0 L0 ${s * 1.3} L${-s * 1.3} 0 Z`
        : `M0 ${-s * 1.3} L${s * 1.3} ${s} L${-s * 1.3} ${s} Z`;

  function onclick(event: MouseEvent) {
    const ctm = svg?.getScreenCTM();
    if (!svg || !ctm || !onpick) return;
    const p = new DOMPoint(event.clientX, event.clientY).matrixTransform(ctm.inverse());
    onpick({ x: Math.round(p.x) * 1000, y: Math.round(-p.y) * 1000 }, event.shiftKey);
  }
</script>

<section>
  <!-- Map clicks are a mouse shortcut. Keyboard users pick places in the lists. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <svg
    bind:this={svg}
    {viewBox}
    preserveAspectRatio="xMidYMid meet"
    role="application"
    aria-label={t("map.title")}
    class:pickable={!!onpick}
    {onclick}
  >
    <g class="grid">
      {#each grid.xs as x (x)}
        <line x1={x} x2={x} y1={-grid.y1} y2={-grid.y0} />
      {/each}
      {#each grid.ys as y (y)}
        <line x1={grid.x0} x2={grid.x1} y1={-y} y2={-y} />
      {/each}
    </g>

    {#each briefing.no_go_zones as z (z.name)}
      <g class="nogo">
        <circle cx={sx(z.centre)} cy={sy(z.centre)} r={metres(z.radius)} />
        <text x={sx(z.centre)} y={sy(z.centre)} font-size={u * 1.1} text-anchor="middle">{z.name}</text>
      </g>
    {/each}

    {#each briefing.dead_zones as z (z.name)}
      <g class="dead">
        <circle cx={sx(z.centre)} cy={sy(z.centre)} r={metres(z.radius)} />
        <text x={sx(z.centre)} y={sy(z.centre)} font-size={u * 0.9} text-anchor="middle">{t("map.dead_zone", { name: z.name })}</text>
      </g>
    {/each}

    {#each briefing.phase_lines as l (l.name)}
      <g class="pl">
        <line x1={sx(l.from)} y1={sy(l.from)} x2={sx(l.to)} y2={sy(l.to)} />
        <text x={sx(l.from) + u} y={sy(l.from) - u * 0.5} font-size={u}>{t("map.phase_line", { name: l.name })}</text>
      </g>
    {/each}

    {#if briefing.battle}
      {@const b = briefing.battle.sector}
      <g class="sector {briefing.battle.goal}">
        <circle cx={sx(b.centre)} cy={sy(b.centre)} r={metres(b.radius)} />
        <text x={sx(b.centre)} y={sy(b.centre) - metres(b.radius) - u * 0.6} font-size={u * 1.2} text-anchor="middle"
          >{t("map.sector", { name: b.name })}</text
        >
      </g>
    {/if}

    {#if briefing.exfil}
      {@const e = briefing.exfil}
      <g class="exfil">
        <circle cx={sx(e.centre)} cy={sy(e.centre)} r={metres(e.radius)} />
        <text x={sx(e.centre) + metres(e.radius) + u * 0.5} y={sy(e.centre)} font-size={u * 1.1}>{e.name}</text>
      </g>
    {/if}

    {#each postSites as site, i (site.name)}
      <g class="site" class:chosen={chosenSite === i} transform="translate({sx(site.pos)} {sy(site.pos)})">
        {#if chosenSite === i && postRange > 0}
          <circle class="range" r={metres(postRange)} />
        {/if}
        <path d={kindShape("post", u * 0.8)} />
        <text x={u * 1.5} y={u * 0.4} font-size={u * 1.1}>{site.name}</text>
      </g>
    {/each}

    {#each buildings as b (b.name)}
      {@const tips = briefing.objective_tips.filter((tip) => tip.building === b.name)}
      {@const truth = showTruth ? debrief?.buildings.find((x) => x.name === b.name) : undefined}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <g
        class="building"
        class:selected={selectedBuilding === b.name}
        transform="translate({sx(b.pos)} {sy(b.pos)})"
        role="button"
        tabindex="-1"
        aria-label={b.name}
        onclick={(event) => {
          if (onpick && (event.shiftKey || pickBuildings)) return;
          event.stopPropagation();
          selectedBuilding = b.name;
          selectedContact = null;
        }}
      >
        <rect x={-u * 1.6} y={-u * 1.2} width={u * 3.2} height={u * 2.4} />
        <text class="name" x={u * 2.2} y={-u * 0.2} font-size={u * 1.1}>{b.name}</text>
        {#if showPicture && b.report}
          <text class="info" x={u * 2.2} y={u * 1.1} font-size={u * 0.9}>{buildingText(b.report.persons, b.report.armed)}</text>
        {/if}
        {#each tips as tip, k (tip.id)}
          <text class="tip" x={-u * 1.6} y={-u * (1.7 + k * 1.1)} font-size={u * 0.9}>{tm("map.tip", { id: tip.id })}</text>
        {/each}
        {#if truth}
          <text class="truth" x={-u * 1.6} y={u * 2.6} font-size={u * 0.9}>
            {t("debrief.occupants", { civilians: truth.civilians, guards: truth.guards })}{truth.objective ? ` · ${tm("debrief.objective_here")}` : ""}
          </text>
        {/if}
      </g>
    {/each}

    {#each planned as p (p.callsign)}
      <g class="plan" class:selected={selected === p.callsign}>
        <polyline class="route" points={polyline(p.route)} />
        <polyline class="fallback" points={polyline(p.fallback)} />
        {#each p.words as w, k (k)}
          <polyline class="word" points={polyline(w)} />
        {/each}
        {#each p.waypoints as w, k (k)}
          <g class="waypoint" transform="translate({sx(w.pos)} {sy(w.pos)})">
            <circle r={u * 0.5} />
            {#if !labelled.has(w.name)}
              <text x={u * 0.8} y={-u * 0.8} font-size={u}>{w.name}</text>
            {/if}
          </g>
        {/each}
      </g>
    {/each}

    {#if showPicture && picture}
      {#each units as unit (unit.brief.callsign)}
        {#if unit.picture && unit.picture.kind !== "post"}
          <g class="plan" class:selected={selected === unit.brief.callsign}>
            <polyline class="route" points={polyline([unit.pos, ...unit.picture.remaining_route.map((w) => w.pos)])} />
            {#each unit.picture.ordered_route as w, k (k)}
              <g class="waypoint" class:reached={unit.picture.reached.includes(w.name)} transform="translate({sx(w.pos)} {sy(w.pos)})">
                <circle r={u * 0.5} />
                {#if !labelled.has(w.name)}
              <text x={u * 0.8} y={-u * 0.8} font-size={u}>{w.name}</text>
            {/if}
              </g>
            {/each}
          </g>
        {/if}
      {/each}
    {/if}

    {#if showPicture}
      {#each contacts as c (c.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <g
          class="contact {c.reliability}"
          class:lost={c.lost !== null}
          class:detained={c.detained !== null || c.broken !== null || c.destroyed !== null}
          class:informant={c.source.type === "informant"}
          class:selected={c.id === selectedContact}
          opacity={fade(time - c.observed)}
          transform="translate({sx(c.pos)} {sy(c.pos)})"
          role="button"
          tabindex="-1"
          aria-label={c.id}
          onclick={(event) => {
            if (event.shiftKey && onpick) return;
            event.stopPropagation();
            selectedContact = c.id;
            selectedBuilding = null;
          }}
        >
          {#if c.uncertainty > 0}
            <circle class="area" r={metres(c.uncertainty)} />
          {/if}
          {#if c.reliability === "unclear"}
            <circle class="mark" r={u * 1.1} />
            <text class="q" y={u * 0.5} font-size={u * 1.5} text-anchor="middle">?</text>
          {:else}
            <path class="mark" d="M0 {-u * 1.3} L{u * 1.3} 0 L0 {u * 1.3} L{-u * 1.3} 0 Z" />
          {/if}
          <text class="label" x={u * 1.8} y={u * 0.4} font-size={u * 1.1}>
            {c.destroyed !== null
              ? t("map.destroyed", { id: c.id })
              : c.broken !== null
                ? t("map.broken", { id: c.id })
                : c.detained !== null
              ? t("map.detained", { id: c.id })
              : t("map.contact_label", { id: c.id, age: age(time - c.observed) })}
          </text>
        </g>
      {/each}
    {/if}

    {#if showTruth && debrief}
      {#each truthEnemies as e, k (k)}
        <g class="truth-enemy" class:searching={e.searching} class:detained={e.detained}>
          {#if e.start.x !== e.pos.x || e.start.y !== e.pos.y}
            <line x1={sx(e.start)} y1={sy(e.start)} x2={sx(e.pos)} y2={sy(e.pos)} />
          {/if}
          <g transform="translate({sx(e.pos)} {sy(e.pos)})">
            <path d="M{-u} {-u} L{u} {u} M{u} {-u} L{-u} {u}" />
            <text x={u * 1.4} y={u * 1.6} font-size={u}>
              {t("map.truth_enemy", { n: e.strength })}{e.searching ? ` · ${t("map.searching")}` : ""}{e.detained
                ? ` · ${t("debrief.enemy_detained")}`
                : ""}
            </text>
          </g>
        </g>
      {/each}
      {#each truthUnits as unit (unit.callsign)}
        <g class="truth-unit" transform="translate({sx(unit.pos)} {sy(unit.pos)})">
          <circle r={u * 1.2} />
          <text x={-u * 1.4} y={-u * 1.6} font-size={u} text-anchor="end">{unit.callsign}</text>
        </g>
      {/each}
    {/if}

    {#each mapPoints as p, k (k)}
      <g class="mark" transform="translate({sx(p)} {sy(p)})">
        <line x1={-u} x2={u} y1="0" y2="0" />
        <line x1="0" x2="0" y1={-u} y2={u} />
      </g>
    {/each}

    {#if showPicture && reach}
      <g class="reach" class:inside={reach.inside}>
        <circle cx={sx(reach.pos)} cy={sy(reach.pos)} r={metres(reach.range)} />
        {#if reach.target && reach.d !== null}
          <line x1={sx(reach.pos)} y1={sy(reach.pos)} x2={sx(reach.target)} y2={sy(reach.target)} />
          <text
            x={(sx(reach.pos) + sx(reach.target)) / 2}
            y={(sy(reach.pos) + sy(reach.target)) / 2 - u * 0.6}
            font-size={u * 1.1}
            text-anchor="middle">{t("map.subdue_distance", { d: Math.round(reach.d / 1000) })}</text
          >
        {/if}
      </g>
    {/if}

    {#if showPicture}
      {#each units as unit (unit.brief.callsign)}
        {@const airborne = unit.picture?.status !== "grounded"}
        <g
          class="unit {unit.brief.kind}"
          class:unknown={picture !== null && !unit.fix}
          class:selected={selected === unit.brief.callsign}
          class:compromised={unit.picture?.compromised}
          opacity={unit.brief.kind === "drone" && !airborne ? 0.5 : 1}
          style="transform: translate({sx(unit.pos)}px, {sy(unit.pos)}px)"
        >
          {#if unit.radius > 0}
            <circle class="spread" r={metres(unit.radius)} />
          {/if}
          <path d={kindShape(unit.brief.kind, u * 0.7)} />
          <text class="label" x={u * 1.4} y={u * 0.4} font-size={u * 1.1}>
            {#if !picture || unit.brief.kind === "post"}
              {unit.brief.callsign}
            {:else if unit.fix}
              {t("map.fix_age", { callsign: unit.brief.callsign, age: age(time - unit.fix.tick) })}
            {:else}
              {t("map.unknown", { callsign: unit.brief.callsign })}
            {/if}
          </text>
        </g>
      {/each}
    {/if}
  </svg>
  {#if contact}
    <ContactInfo {contact} {time} onclose={() => (selectedContact = null)} />
  {:else if building}
    <BuildingInfo
      {building}
      tips={briefing.objective_tips.filter((tip) => tip.building === building.name)}
      onclose={() => (selectedBuilding = null)}
    />
  {/if}
</section>

<style>
  .reach circle {
    fill: rgba(242, 193, 78, 0.06);
    stroke: var(--unknown);
    stroke-dasharray: 2 2;
    stroke-width: 0.6;
  }
  .reach line {
    stroke: var(--unknown);
    stroke-width: 0.5;
    stroke-dasharray: 3 2;
  }
  .reach text {
    fill: var(--unknown);
    font-family: var(--font-mono);
  }
  .reach.inside circle,
  .reach.inside line {
    stroke: var(--civilian);
  }
  .reach.inside text {
    fill: var(--civilian);
  }
  section {
    position: relative;
    height: 100%;
    background: var(--bg);
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  svg.pickable {
    cursor: crosshair;
  }
  line,
  polyline,
  circle,
  rect,
  path {
    vector-effect: non-scaling-stroke;
  }
  text {
    font-family: var(--font-mono);
    fill: var(--text);
  }
  .grid line {
    stroke: var(--line);
    stroke-width: 1;
  }
  .nogo circle {
    fill: color-mix(in srgb, var(--enemy) 7%, transparent);
    stroke: var(--enemy);
    stroke-width: 1;
    stroke-dasharray: 6 4;
  }
  .nogo text {
    fill: var(--enemy);
    opacity: 0.8;
  }
  .pl line {
    stroke: var(--text-dim);
    stroke-width: 1;
    stroke-dasharray: 10 6;
  }
  .pl text {
    fill: var(--text-dim);
  }
  .dead circle {
    fill: color-mix(in srgb, var(--unknown) 7%, transparent);
    stroke: var(--unknown);
    stroke-width: 1;
    stroke-dasharray: 2 4;
  }
  .dead text {
    fill: var(--unknown);
    opacity: 0.8;
  }
  .truth-enemy.searching path {
    stroke-width: 2;
  }
  .truth-enemy.detained {
    opacity: 0.5;
  }
  .sector circle {
    fill: color-mix(in srgb, var(--enemy) 7%, transparent);
    stroke: var(--enemy);
    stroke-width: 1.5;
  }
  .sector.hold circle {
    fill: color-mix(in srgb, var(--own) 8%, transparent);
    stroke: var(--own);
  }
  .sector text {
    fill: var(--text-dim);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .exfil circle {
    fill: color-mix(in srgb, var(--civilian) 8%, transparent);
    stroke: var(--civilian);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
  }
  .exfil text {
    fill: var(--civilian);
  }
  .site path {
    fill: none;
    stroke: var(--text-dim);
    stroke-width: 1.5;
  }
  .site text {
    fill: var(--text-dim);
  }
  .site.chosen path {
    stroke: var(--own);
  }
  .site.chosen text {
    fill: var(--own);
  }
  .site .range {
    fill: color-mix(in srgb, var(--own) 6%, transparent);
    stroke: var(--own);
    stroke-width: 1;
    stroke-dasharray: 2 4;
  }
  .building {
    cursor: pointer;
  }
  .building rect {
    fill: var(--surface);
    stroke: var(--text);
    stroke-width: 1.5;
  }
  .building.selected rect {
    stroke: var(--own);
  }
  .building .info {
    fill: var(--text-dim);
  }
  .building .tip {
    fill: var(--unknown);
    font-style: italic;
  }
  .building .truth {
    fill: var(--civilian);
  }
  .plan .route {
    fill: none;
    stroke: var(--own);
    stroke-width: 1.5;
    stroke-dasharray: 6 4;
    opacity: 0.6;
  }
  .plan.selected .route {
    stroke-width: 2.5;
    opacity: 1;
  }
  .plan .fallback {
    fill: none;
    stroke: var(--civilian);
    stroke-width: 1;
    stroke-dasharray: 2 4;
    opacity: 0.5;
  }
  .plan.selected .fallback {
    opacity: 1;
  }
  .plan .word {
    fill: none;
    stroke: var(--unknown);
    stroke-width: 1;
    stroke-dasharray: 1 3;
    opacity: 0.6;
  }
  .plan.selected .word {
    opacity: 1;
  }
  .waypoint circle {
    fill: var(--bg);
    stroke: var(--text);
    stroke-width: 1.5;
  }
  .waypoint text {
    fill: var(--text-dim);
  }
  .waypoint.reached circle {
    fill: var(--own);
    stroke: var(--own);
  }
  .mark line {
    stroke: var(--unknown);
    stroke-width: 2;
  }
  .unit {
    /* Glide between updates (one every 100 ms) instead of stepping. */
    transition: transform 0.1s linear;
  }
  .unit .spread {
    fill: color-mix(in srgb, var(--own) 8%, transparent);
    stroke: color-mix(in srgb, var(--own) 45%, transparent);
    stroke-width: 1;
    stroke-dasharray: 3 3;
  }
  .unit path {
    fill: color-mix(in srgb, var(--own) 30%, transparent);
    stroke: var(--own);
    stroke-width: 2;
  }
  .unit.unknown path {
    fill: none;
    stroke-dasharray: 3 3;
  }
  .unit.selected path {
    stroke: var(--text);
    stroke-width: 2.5;
  }
  .unit.compromised path {
    stroke: var(--unknown);
  }
  .unit .label {
    fill: var(--own);
  }
  .contact {
    cursor: pointer;
    --c: var(--enemy);
  }
  .contact.unclear {
    --c: var(--unknown);
  }
  .contact .area {
    fill: color-mix(in srgb, var(--c) 6%, transparent);
    stroke: var(--c);
    stroke-width: 1;
    stroke-dasharray: 2 3;
  }
  .contact .mark {
    fill: var(--bg);
    stroke: var(--c);
    stroke-width: 2;
  }
  .contact.confirmed .mark {
    fill: var(--c);
  }
  .contact.lost .mark {
    stroke-dasharray: 3 2;
  }
  .contact.detained .mark {
    fill: none;
    stroke-dasharray: 1 3;
  }
  .contact.detained .area {
    display: none;
  }
  .contact.selected .mark {
    stroke: var(--text);
  }
  .contact .q {
    fill: var(--c);
    font-weight: 700;
  }
  .contact .label {
    fill: var(--c);
  }
  .contact.informant .label {
    font-style: italic;
  }
  .truth-enemy path,
  .truth-enemy line {
    stroke: var(--enemy);
    stroke-width: 2.5;
  }
  .truth-enemy line {
    stroke-width: 1;
    stroke-dasharray: 1 3;
  }
  .truth-enemy text {
    fill: var(--enemy);
    font-weight: 700;
  }
  .truth-unit circle {
    fill: none;
    stroke: var(--own);
    stroke-width: 2;
    stroke-dasharray: 1 2;
  }
  .truth-unit text {
    fill: var(--own);
  }
</style>
