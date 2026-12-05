<script lang="ts">
  // Shows only the player's picture: briefed and ordered routes, and the squad
  // at its last *reported* position. The true position never reaches the UI.
  import { age, metres } from "../format";
  import { t } from "../i18n";
  import type { PlayerPicture, Pos, Tick } from "../types";

  let {
    picture,
    time,
    mapPoint = $bindable(),
  }: { picture: PlayerPicture; time: Tick; mapPoint: Pos | null } = $props();

  const MARGIN_M = 20;
  const GRID_M = 10;

  let svg: SVGSVGElement | undefined = $state();

  const fix = $derived(picture.last_position);
  const squadPos = $derived(fix?.pos ?? picture.briefing.start);

  // Map extent in metres, from everything the player knows.
  const bounds = $derived.by(() => {
    const points = [
      picture.briefing.start,
      squadPos,
      ...picture.briefing.route.map((w) => w.pos),
      ...picture.ordered_route.map((w) => w.pos),
    ];
    const xs = points.map((p) => metres(p.x));
    const ys = points.map((p) => metres(p.y));
    return {
      minX: Math.min(...xs) - MARGIN_M,
      maxX: Math.max(...xs) + MARGIN_M,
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
