<script lang="ts">
  // The front map (M9): terrain, who holds which ground, the front line, the base,
  // outposts, battle groups and the raiders someone can see. With a group picked,
  // the cells it can march to and the targets it can attack are marked. Everything
  // marked comes from the backend; this only draws it and reports clicks.
  import type { CampaignView, Cell, GroupView, OutpostView, Side, Terrain } from "../types";

  let {
    campaign,
    group,
    outpost,
    onoutpost,
    ongroup,
    onmove,
    ontarget,
  }: {
    campaign: CampaignView;
    group: GroupView | null;
    outpost: number | null;
    onoutpost: (id: number) => void;
    ongroup: (id: number) => void;
    onmove: (cell: Cell) => void;
    ontarget: (cell: Cell) => void;
  } = $props();

  const CELL = 40;
  const FILL: Record<Terrain, string> = {
    sea: "#0f222b",
    coast: "#2c3a2f",
    plains: "#222d27",
    forest: "#183021",
    hills: "#34352a",
    mountains: "#45433b",
  };
  const TINT: Record<Side, string> = {
    player: "rgba(77, 163, 255, 0.13)",
    enemy: "rgba(255, 92, 92, 0.2)",
    neutral: "transparent",
  };

  const cells = $derived(
    campaign.terrain.map((terrain, i) => ({
      x: (i % campaign.width) * CELL,
      y: Math.floor(i / campaign.width) * CELL,
      terrain,
      owner: campaign.owner[i] ?? "neutral",
    })),
  );

  function side(x: number, y: number): Side | null {
    if (x < 0 || y < 0 || x >= campaign.width || y >= campaign.height) return null;
    return campaign.owner[y * campaign.width + x] ?? null;
  }

  type Border = "front" | "ours" | "theirs";

  /** Which line runs between two cells: the front where our ground meets
   *  theirs, our own or their edge towards contested land. Sea is nobody's. */
  function border(a: Side | null, b: Side | null): Border | null {
    if (a === null || b === null || a === b) return null;
    if (a !== "neutral" && b !== "neutral") return "front";
    return a === "player" || b === "player" ? "ours" : "theirs";
  }

  function land(x: number, y: number): boolean {
    const terrain = campaign.terrain[y * campaign.width + x];
    return terrain !== undefined && terrain !== "sea";
  }

  const lines = $derived.by(() => {
    const out: { x1: number; y1: number; x2: number; y2: number; kind: Border }[] = [];
    for (let y = 0; y < campaign.height; y++) {
      for (let x = 0; x < campaign.width; x++) {
        if (!land(x, y)) continue;
        const here = side(x, y);
        const right = x + 1 < campaign.width && land(x + 1, y) ? border(here, side(x + 1, y)) : null;
        if (right) out.push({ x1: (x + 1) * CELL, y1: y * CELL, x2: (x + 1) * CELL, y2: (y + 1) * CELL, kind: right });
        const down = y + 1 < campaign.height && land(x, y + 1) ? border(here, side(x, y + 1)) : null;
        if (down) out.push({ x1: x * CELL, y1: (y + 1) * CELL, x2: (x + 1) * CELL, y2: (y + 1) * CELL, kind: down });
      }
    }
    // The front on top.
    return out.sort((a, b) => Number(a.kind === "front") - Number(b.kind === "front"));
  });

  function centre(o: Cell) {
    return { x: o.x * CELL + CELL / 2, y: o.y * CELL + CELL / 2 };
  }

  const base = $derived(centre(campaign.base));

  /** Groups on the same cell (at the base) sit side by side. */
  const placed = $derived.by(() => {
    const count = new Map<string, number>();
    return campaign.groups.map((g) => {
      const key = `${g.cell.x},${g.cell.y}`;
      const n = count.get(key) ?? 0;
      count.set(key, n + 1);
      const c = centre(g.cell);
      return { g, x: c.x - 10 + n * 12, y: c.y - 12 + (n % 2) * 4 };
    });
  });

  function colour(o: OutpostView): string {
    if (o.status === "captured") return "var(--own)";
    if (o.status === "locked") return "var(--text-dim)";
    return "var(--enemy)";
  }

  function symbol(o: OutpostView): string {
    if (o.status === "captured") return "✔";
    if (o.status === "locked") return "⌧";
    return o.kind === "stronghold" ? "◈" : "◆";
  }

  function keys(act: () => void) {
    return (e: KeyboardEvent) => {
      if (e.key === "Enter" || e.key === " ") act();
    };
  }
</script>

<svg
  viewBox={`0 0 ${campaign.width * CELL} ${campaign.height * CELL}`}
  preserveAspectRatio="xMidYMid meet"
  role="img"
  aria-label={campaign.region}
>
  {#each cells as c, i (i)}
    <rect x={c.x} y={c.y} width={CELL} height={CELL} fill={FILL[c.terrain]} />
    <rect x={c.x} y={c.y} width={CELL} height={CELL} fill={TINT[c.owner]} />
    {#if c.terrain === "forest"}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark">⋀</text>
    {:else if c.terrain === "mountains"}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark">▲</text>
    {:else if c.terrain === "hills"}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark">⌒</text>
    {:else if c.terrain === "sea" && (i * 7) % 5 === 0}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark sea">~</text>
    {/if}
  {/each}

  {#each lines as l, i (i)}
    <line x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} class={l.kind} />
  {/each}

  {#if group}
    {#each group.reach as r (`${r.x},${r.y}`)}
      <rect
        x={r.x * CELL + 3}
        y={r.y * CELL + 3}
        width={CELL - 6}
        height={CELL - 6}
        class="reach"
        role="button"
        tabindex="0"
        aria-label={`march ${r.x} ${r.y}`}
        onclick={() => onmove(r)}
        onkeydown={keys(() => onmove(r))}
      />
    {/each}
  {/if}

  <g class="base">
    <rect x={base.x - 13} y={base.y - 13} width="26" height="26" />
    <text x={base.x + 14} y={base.y + 26} class="label own">Lantern</text>
  </g>

  {#each campaign.outposts as o (o.id)}
    {@const p = centre(o.cell)}
    <g
      class="pick"
      role="button"
      tabindex="0"
      aria-label={o.name}
      onclick={() => onoutpost(o.id)}
      onkeydown={keys(() => onoutpost(o.id))}
    >
      <circle cx={p.x} cy={p.y} r="17" class="hit" />
      {#if outpost === o.id}
        <circle cx={p.x} cy={p.y} r="16" class="ring" />
      {/if}
      <text x={p.x} y={p.y + 6} class="symbol" fill={colour(o)}>{symbol(o)}</text>
      <text x={p.x} y={p.y + 28} class="label" fill={colour(o)}>{o.name}</text>
    </g>
  {/each}

  {#each campaign.raiders as r (`${r.cell.x},${r.cell.y}`)}
    {@const p = centre(r.cell)}
    <g class="raider">
      <text x={p.x} y={p.y + 6} class="symbol">✕</text>
      {#if r.strength !== null}
        <text x={p.x + 12} y={p.y - 8} class="tiny">{r.strength}</text>
      {/if}
    </g>
  {/each}

  {#if group}
    {#each group.targets as t (`${t.cell.x},${t.cell.y}`)}
      <rect
        x={t.cell.x * CELL + 2}
        y={t.cell.y * CELL + 2}
        width={CELL - 4}
        height={CELL - 4}
        class="target"
        role="button"
        tabindex="0"
        aria-label={`attack ${t.cell.x} ${t.cell.y}`}
        onclick={() => ontarget(t.cell)}
        onkeydown={keys(() => ontarget(t.cell))}
      />
    {/each}
  {/if}

  {#each placed as { g, x, y } (g.id)}
    <g
      class="group pick"
      class:selected={group?.id === g.id}
      class:spent={g.moved && g.fought}
      role="button"
      tabindex="0"
      aria-label={`group ${g.id}`}
      onclick={() => ongroup(g.id)}
      onkeydown={keys(() => ongroup(g.id))}
    >
      <rect {x} {y} width="20" height="16" rx="2" />
      <text x={x + 10} y={y + 12}>{g.id}</text>
    </g>
  {/each}
</svg>

<style>
  svg {
    width: 100%;
    height: 100%;
    display: block;
    background: var(--bg);
  }
  text {
    text-anchor: middle;
    font-family: var(--font-mono);
  }
  .mark {
    font-size: 12px;
    fill: rgba(216, 226, 220, 0.12);
    pointer-events: none;
  }
  .mark.sea {
    fill: rgba(77, 163, 255, 0.18);
  }
  .front {
    stroke: var(--unknown);
    stroke-width: 2.5;
    stroke-linecap: round;
    opacity: 0.8;
    pointer-events: none;
  }
  .ours {
    stroke: var(--own);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
    opacity: 0.7;
    pointer-events: none;
  }
  .theirs {
    stroke: var(--enemy);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
    opacity: 0.6;
    pointer-events: none;
  }
  .reach {
    fill: rgba(77, 163, 255, 0.1);
    stroke: var(--own);
    stroke-dasharray: 3 3;
    cursor: pointer;
    outline: none;
  }
  .reach:hover,
  .reach:focus-visible {
    fill: rgba(77, 163, 255, 0.28);
  }
  .target {
    fill: rgba(255, 92, 92, 0.08);
    stroke: var(--enemy);
    stroke-width: 2;
    cursor: crosshair;
    outline: none;
  }
  .target:hover,
  .target:focus-visible {
    fill: rgba(255, 92, 92, 0.25);
  }
  .base rect {
    fill: rgba(77, 163, 255, 0.15);
    stroke: var(--own);
    stroke-width: 2;
  }
  .label {
    font-size: 11px;
    paint-order: stroke;
    stroke: var(--bg);
    stroke-width: 3px;
    pointer-events: none;
  }
  .label.own {
    fill: var(--own);
  }
  .pick {
    cursor: pointer;
    outline: none;
  }
  .hit {
    fill: transparent;
  }
  .symbol {
    font-size: 18px;
  }
  .ring {
    fill: none;
    stroke: var(--unknown);
    stroke-width: 2;
  }
  .pick:hover .hit,
  .pick:focus-visible .hit {
    fill: rgba(242, 193, 78, 0.12);
  }
  .raider {
    pointer-events: none;
  }
  .raider .symbol {
    fill: var(--enemy);
    font-size: 20px;
  }
  .tiny {
    font-size: 10px;
    fill: var(--enemy);
  }
  .group rect {
    fill: #0d2238;
    stroke: var(--own);
    stroke-width: 1.5;
  }
  .group text {
    fill: var(--own);
    font-size: 11px;
    font-weight: 700;
  }
  .group.selected rect {
    fill: var(--own);
    stroke: var(--unknown);
    stroke-width: 2;
  }
  .group.selected text {
    fill: var(--bg);
  }
  .group.spent {
    opacity: 0.55;
  }
</style>
