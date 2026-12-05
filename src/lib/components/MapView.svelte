<script lang="ts">
  // Shows only the player's picture: briefed and ordered routes, the squad at its
  // last *reported* position and enemy contacts as reported, with their age.
  // The truth never reaches the UI.
  import { age, fade, metres } from "../format";
  import { t } from "../i18n";
  import type { PlayerPicture, Pos, Tick } from "../types";
  import ContactInfo from "./ContactInfo.svelte";

  let {
    picture,
    time,
    mapPoint = $bindable(),
  }: { picture: PlayerPicture; time: Tick; mapPoint: Pos | null } = $props();

  const MARGIN_M = 20;
  const GRID_M = 10;
  /** Extra room on the right, as a share of the map size. */
  const LABEL_ROOM = 0.06;

  let svg: SVGSVGElement | undefined = $state();
  let selectedId = $state<string | null>(null);
  const selected = $derived(picture.contacts.find((c) => c.id === selectedId) ?? null);

  const fix = $derived(picture.last_position);
  const squadPos = $derived(fix?.pos ?? picture.briefing.start);

  // Map extent in metres, from everything the player knows.
  const bounds = $derived.by(() => {
    const points = [
      picture.briefing.start,
      squadPos,
      ...picture.briefing.route.map((w) => w.pos),
      ...picture.ordered_route.map((w) => w.pos),
      ...picture.contacts.map((c) => c.pos),
    ];
    const xs = points.map((p) => metres(p.x));
    const ys = points.map((p) => metres(p.y));
    const minX = Math.min(...xs) - MARGIN_M;
    const maxX = Math.max(...xs) + MARGIN_M;
    // Labels sit right of their symbol: leave room for them.
    const labelRoom = (Math.max(...ys) - Math.min(...ys) + maxX - minX) * LABEL_ROOM;
    return {
      minX,
      maxX: maxX + labelRoom,
      minY: Math.min(...ys) - MARGIN_M,
      maxY: Math.max(...ys) + MARGIN_M,
    };
  });
  const span = $derived(Math.max(bounds.maxX - bounds.minX, bounds.maxY - bounds.minY));
  /** Text and symbol size in metres, so they scale with the map. */
  const u = $derived(span / 60);
  // SVG y grows downwards, the map's y (north) upwards.
  const viewBox = $derived(
    `${bounds.minX} ${-bounds.maxY} ${bounds.maxX - bounds.minX} ${bounds.maxY - bounds.minY}`,
  );

  // Grid covers more than the view so letterboxed areas are not empty.
  const grid = $derived.by(() => {
    const from = (v: number) => Math.floor((v - span) / GRID_M) * GRID_M;
    const to = (v: number) => Math.ceil((v + span) / GRID_M) * GRID_M;
    const xs: number[] = [];
    const ys: number[] = [];
    for (let x = from(bounds.minX); x <= to(bounds.maxX); x += GRID_M) xs.push(x);
    for (let y = from(bounds.minY); y <= to(bounds.maxY); y += GRID_M) ys.push(y);
    return { xs, ys, x0: from(bounds.minX), x1: to(bounds.maxX), y0: from(bounds.minY), y1: to(bounds.maxY) };
  });

  const sx = (p: Pos) => metres(p.x);
  const sy = (p: Pos) => -metres(p.y);
  const polyline = (ps: Pos[]) => ps.map((p) => `${sx(p)},${sy(p)}`).join(" ");

  function onclick(event: MouseEvent) {
    const ctm = svg?.getScreenCTM();
    if (!svg || !ctm) return;
    const p = new DOMPoint(event.clientX, event.clientY).matrixTransform(ctm.inverse());
    mapPoint = { x: Math.round(p.x) * 1000, y: Math.round(-p.y) * 1000 };
  }
</script>

<section>
  <!-- Map clicks are a mouse shortcut. Keyboard users pick waypoints in the order bar. -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <svg
    bind:this={svg}
    {viewBox}
    preserveAspectRatio="xMidYMid meet"
    role="application"
    aria-label={t("map.title")}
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

    <polyline class="briefed" points={polyline([picture.briefing.start, ...picture.briefing.route.map((w) => w.pos)])} />
    <polyline class="ordered" points={polyline([squadPos, ...picture.remaining_route.map((w) => w.pos)])} />

    <g class="start" transform="translate({sx(picture.briefing.start)} {sy(picture.briefing.start)})">
      <path d="M0 {-u} L{u} {u * 0.8} L{-u} {u * 0.8} Z" />
      <text x={u * 1.4} y={u * 0.4} font-size={u * 1.1}>{t("map.start")}</text>
    </g>

    {#each [...picture.briefing.route, ...picture.ordered_route] as w, i (i)}
      <g class="waypoint" class:reached={picture.reached.includes(w.name)} transform="translate({sx(w.pos)} {sy(w.pos)})">
        <circle r={u * 0.6} />
        <text x={u} y={-u} font-size={u * 1.2}>{w.name}</text>
      </g>
    {/each}

    {#each picture.contacts as c (c.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <g
        class="contact {c.reliability}"
        class:lost={c.lost !== null}
        class:informant={c.source.type === "informant"}
        class:selected={c.id === selectedId}
        opacity={fade(time - c.observed)}
        transform="translate({sx(c.pos)} {sy(c.pos)})"
        role="button"
        tabindex="-1"
        aria-label={c.id}
        onclick={(event) => {
          event.stopPropagation();
          selectedId = c.id;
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
          {t("map.contact_label", { id: c.id, age: age(time - c.observed) })}
        </text>
      </g>
    {/each}

    {#if mapPoint}
      <g class="mark" transform="translate({sx(mapPoint)} {sy(mapPoint)})">
        <line x1={-u} x2={u} y1="0" y2="0" />
        <line x1="0" x2="0" y1={-u} y2={u} />
      </g>
    {/if}

    <g class="squad" class:unknown={!fix} transform="translate({sx(squadPos)} {sy(squadPos)})">
      <rect x={-u * 1.4} y={-u} width={u * 2.8} height={u * 2} />
      <text class="label" x={u * 2} y={u * 2.4} font-size={u * 1.1}>
        {fix
          ? t("map.fix_age", { callsign: picture.briefing.callsign, age: age(time - fix.tick) })
          : t("map.unknown", { callsign: picture.briefing.callsign })}
      </text>
    </g>
  </svg>
  <p class="hint">{t("map.click_hint")}</p>
  {#if selected}
    <ContactInfo contact={selected} {time} onclose={() => (selectedId = null)} />
  {/if}
</section>

<style>
  section {
    position: relative;
    height: 100%;
    background: var(--bg);
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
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
  .briefed {
    fill: none;
    stroke: var(--text-dim);
    stroke-width: 1;
    stroke-dasharray: 2 4;
  }
  .ordered {
    fill: none;
    stroke: var(--own);
    stroke-width: 1.5;
    stroke-dasharray: 6 4;
  }
  .start path {
    fill: none;
    stroke: var(--text-dim);
    stroke-width: 1.5;
  }
  .start text {
    fill: var(--text-dim);
  }
  .waypoint circle {
    fill: var(--bg);
    stroke: var(--text);
    stroke-width: 1.5;
  }
  .waypoint.reached circle {
    fill: var(--own);
    stroke: var(--own);
  }
  .mark line {
    stroke: var(--unknown);
    stroke-width: 2;
  }
  .squad rect {
    fill: color-mix(in srgb, var(--own) 30%, transparent);
    stroke: var(--own);
    stroke-width: 2;
  }
  .squad.unknown rect {
    fill: none;
    stroke-dasharray: 3 3;
  }
  .squad .label {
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
  .hint {
    position: absolute;
    left: 12px;
    bottom: 4px;
    margin: 0;
    font-size: 11px;
    color: var(--text-dim);
    pointer-events: none;
  }
</style>
