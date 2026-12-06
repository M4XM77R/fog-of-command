<script lang="ts">
  // Decoration only: a dark map table with a slow sweep and a few faint contacts.
  // Nothing here is game data.
  const contacts = [
    { x: 640, y: 300, c: "own", d: 0 },
    { x: 700, y: 360, c: "own", d: 1.2 },
    { x: 820, y: 250, c: "enemy", d: 2.6 },
    { x: 900, y: 420, c: "unknown", d: 4.1 },
    { x: 560, y: 470, c: "civilian", d: 5.3 },
    { x: 760, y: 520, c: "unknown", d: 6.8 },
  ];
  const contours = [
    "M420,640 C520,520 640,560 720,470 S900,380 1000,420",
    "M380,600 C500,470 630,500 700,420 S880,320 1010,350",
    "M460,700 C560,600 700,630 780,540 S960,470 1040,500",
    "M560,160 C640,200 700,160 780,190 S900,260 980,230",
  ];
</script>

<svg class="backdrop" viewBox="0 0 1200 800" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
  <defs>
    <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse">
      <path d="M40,0 L0,0 0,40" class="grid" />
    </pattern>
    <radialGradient id="sweep" cx="0" cy="0" r="380" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#4da3ff" stop-opacity="0.22" />
      <stop offset="1" stop-color="#4da3ff" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="vignette" cx="0.6" cy="0.5" r="0.75">
      <stop offset="0.4" stop-color="#0e1311" stop-opacity="0" />
      <stop offset="1" stop-color="#0e1311" stop-opacity="0.95" />
    </radialGradient>
  </defs>
  <rect width="1200" height="800" fill="url(#grid)" />
  {#each contours as d (d)}
    <path {d} class="contour" />
  {/each}
  <g transform="translate(760 400)">
    <circle r="120" class="ring" />
    <circle r="240" class="ring" />
    <circle r="360" class="ring" />
    <g class="sweep">
      <path d="M0,0 L380,0 A380,380 0 0,0 329,-190 Z" fill="url(#sweep)" />
      <line x1="0" y1="0" x2="380" y2="0" class="beam" />
    </g>
  </g>
  {#each contacts as p (p.x)}
    <circle cx={p.x} cy={p.y} r="5" class="blip {p.c}" style="animation-delay: {p.d}s" />
  {/each}
  <rect width="1200" height="800" fill="url(#vignette)" />
</svg>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .grid {
    fill: none;
    stroke: #18201c;
    stroke-width: 1;
  }
  .contour {
    fill: none;
    stroke: #2a3530;
    stroke-width: 1.2;
  }
  .ring {
    fill: none;
    stroke: #1e2a25;
    stroke-dasharray: 4 6;
  }
  .sweep {
    animation: spin 8s linear infinite;
    transform-origin: 0 0;
  }
  .beam {
    stroke: #4da3ff;
    stroke-opacity: 0.35;
  }
  .blip {
    opacity: 0;
    animation: blip 8s ease-out infinite;
  }
  .own {
    fill: var(--own);
  }
  .enemy {
    fill: var(--enemy);
  }
  .unknown {
    fill: var(--unknown);
  }
  .civilian {
    fill: var(--civilian);
  }
  @keyframes spin {
    to {
      transform: rotate(-360deg);
    }
  }
  @keyframes blip {
    0% {
      opacity: 0.9;
    }
    60% {
      opacity: 0.15;
    }
    100% {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sweep,
    .blip {
      animation: none;
      opacity: 0.4;
    }
  }
</style>
