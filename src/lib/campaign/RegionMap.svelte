<script lang="ts">
  // The campaign region: terrain squares, the base and the outposts. Click an outpost to pick it.
  import type { CampaignView, OutpostView, Terrain } from "../types";

  let {
    campaign,
    selected,
    onselect,
  }: { campaign: CampaignView; selected: number | null; onselect: (id: number) => void } = $props();

  const CELL = 40;
  const FILL: Record<Terrain, string> = {
    sea: "#0f222b",
    coast: "#2c3a2f",
    plains: "#222d27",
    forest: "#183021",
    hills: "#34352a",
    mountains: "#45433b",
  };

  const cells = $derived(
    campaign.terrain.map((terrain, i) => ({
      x: (i % campaign.width) * CELL,
      y: Math.floor(i / campaign.width) * CELL,
      terrain,
    })),
  );

  function centre(o: { x: number; y: number }) {
    return { x: o.x * CELL + CELL / 2, y: o.y * CELL + CELL / 2 };
  }

  const base = $derived(centre(campaign.base));

  function colour(o: OutpostView): string {
    if (o.status === "captured") return "var(--civilian)";
    if (o.status === "locked") return "var(--text-dim)";
    return "var(--enemy)";
  }

  function symbol(o: OutpostView): string {
    if (o.status === "captured") return "✔";
    if (o.status === "locked") return "⌧";
    return o.kind === "stronghold" ? "◈" : "◆";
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
    {#if c.terrain === "forest"}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark">⋀</text>
    {:else if c.terrain === "mountains"}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark">▲</text>
    {:else if c.terrain === "sea" && (i * 7) % 5 === 0}
      <text x={c.x + CELL / 2} y={c.y + CELL / 2 + 4} class="mark sea">~</text>
    {/if}
  {/each}

  {#each campaign.outposts as o (o.id)}
    {@const p = centre(o.cell)}
    <line x1={base.x} y1={base.y} x2={p.x} y2={p.y} class="link" class:open={o.status === "hostile"} />
  {/each}

  <g class="base">
    <rect x={base.x - 11} y={base.y - 11} width="22" height="22" />
    <text x={base.x} y={base.y + 5}>■</text>
    <text x={base.x} y={base.y + 28} class="label own">Lantern</text>
  </g>

  {#each campaign.outposts as o (o.id)}
    {@const p = centre(o.cell)}
    <g
      class="outpost"
      class:selected={selected === o.id}
      role="button"
      tabindex="0"
      aria-label={o.name}
      onclick={() => onselect(o.id)}
      onkeydown={(e) => (e.key === "Enter" || e.key === " ") && onselect(o.id)}
    >
      <circle cx={p.x} cy={p.y} r="17" class="hit" />
      {#if selected === o.id}
        <circle cx={p.x} cy={p.y} r="16" class="ring" />
      {/if}
      <text x={p.x} y={p.y + 6} class="symbol" fill={colour(o)}>{symbol(o)}</text>
      <text x={p.x} y={p.y + 28} class="label" fill={colour(o)}>{o.name}</text>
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
  }
  .mark.sea {
    fill: rgba(77, 163, 255, 0.18);
  }
  .link {
    stroke: rgba(216, 226, 220, 0.06);
    stroke-dasharray: 3 5;
  }
  .link.open {
    stroke: rgba(255, 92, 92, 0.16);
  }
  .base rect {
    fill: rgba(77, 163, 255, 0.15);
    stroke: var(--own);
  }
  .base text {
    fill: var(--own);
    font-size: 14px;
  }
  .label {
    font-size: 11px;
    paint-order: stroke;
    stroke: var(--bg);
    stroke-width: 3px;
  }
  .label.own {
    fill: var(--own);
  }
  .outpost {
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
  .outpost:hover .hit,
  .outpost:focus-visible .hit {
    fill: rgba(242, 193, 78, 0.12);
  }
</style>
