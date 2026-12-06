<script lang="ts">
  // Phase 2: spend recon points on informant tips, a post and drone time.
  // Points are checked by the backend; this screen only adds them up to show them.
  import MapView from "../components/MapView.svelte";
  import { game } from "../game.svelte";
  import { metres } from "../format";
  import { t } from "../i18n";
  import type { Briefing, Plan, ReconMenu } from "../types";
  import PhaseBar from "./PhaseBar.svelte";

  let { briefing, menu }: { briefing: Briefing; menu: ReconMenu } = $props();
  // The draft lives in `game`; edited there directly, since a prop must not be changed by its child.
  const plan = $derived(game.plan as Plan);

  const spent = $derived(
    menu.tips.filter((o) => plan.recon.tips.includes(o.index)).reduce((sum, o) => sum + o.cost, 0) +
      (plan.recon.post !== null ? menu.budget.post_cost : 0) +
      plan.recon.drone_points,
  );
  const left = $derived(menu.budget.points - spent);
  const minPerPoint = $derived(menu.budget.drone_s_per_point / 60);

  function toggleTip(index: number, on: boolean) {
    plan.recon.tips = on ? [...plan.recon.tips, index] : plan.recon.tips.filter((i) => i !== index);
  }
</script>

<div class="screen">
  <header><PhaseBar back="mission" next="planning" /></header>
  <aside data-tutorial="sidebar">
    <h2 class="points mono" class:over={left < 0}>
      {t("recon.points", { left, total: menu.budget.points })}
    </h2>

    {#if briefing.objective_tips.length > 0 || menu.tips.length > 0}
      <h3>{t("recon.tips")}</h3>
      {#each briefing.objective_tips as tip (tip.id)}
        <p class="row dim">{t("recon.tip", { id: tip.id })} · {t("recon.free")}</p>
      {/each}
      {#each menu.tips as offer (offer.index)}
        <label class="row">
          <input
            type="checkbox"
            checked={plan.recon.tips.includes(offer.index)}
            disabled={!plan.recon.tips.includes(offer.index) && left < offer.cost}
            onchange={(e) => toggleTip(offer.index, e.currentTarget.checked)}
          />
          {t("recon.tip", { id: offer.id })}
          <span class="cost mono">{t("recon.cost", { n: offer.cost })}</span>
        </label>
      {/each}
    {/if}

    {#if menu.post_callsign}
      <h3>{t("recon.post", { callsign: menu.post_callsign })}</h3>
      <label class="row">
        <input type="radio" name="post" checked={plan.recon.post === null} onchange={() => (plan.recon.post = null)} />
        {t("recon.post_none")}
      </label>
      {#each menu.post_sites as site, i (site.name)}
        <label class="row">
          <input
            type="radio"
            name="post"
            checked={plan.recon.post === i}
            disabled={plan.recon.post === null && left < menu.budget.post_cost}
            onchange={() => (plan.recon.post = i)}
          />
          {site.name}
          <span class="cost mono">{t("recon.cost", { n: menu.budget.post_cost })}</span>
        </label>
      {/each}
      <p class="hint">{t("recon.post_hint", { m: metres(menu.post_range) })}</p>
    {/if}

    {#if menu.drone_callsign}
      <h3>{t("recon.drone", { callsign: menu.drone_callsign })}</h3>
      <div class="row">
        <button disabled={plan.recon.drone_points === 0} onclick={() => (plan.recon.drone_points -= 1)}>−</button>
        <span class="mono">{t("recon.drone_time", { min: plan.recon.drone_points * minPerPoint })}</span>
        <button disabled={left < 1} onclick={() => (plan.recon.drone_points += 1)}>+</button>
      </div>
      <p class="hint">{t("recon.drone_hint", { min: minPerPoint, m: metres(menu.drone_range) })}</p>
    {/if}

    <p class="hint lock">{t("recon.lock")}</p>
  </aside>
  <main data-tutorial="map">
    <MapView {briefing} postSites={menu.post_sites} postRange={menu.post_range} chosenSite={plan.recon.post} />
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
  .points {
    font-size: 14px;
    color: var(--own);
  }
  .points.over {
    color: var(--enemy);
  }
  h3 {
    margin: 18px 0 6px;
    font-size: 13px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 4px 0;
    font-size: 13px;
  }
  .cost {
    margin-left: auto;
    color: var(--text-dim);
    font-size: 12px;
  }
  .dim,
  .hint {
    color: var(--text-dim);
    font-size: 12px;
  }
  .lock {
    margin-top: 24px;
    color: var(--unknown);
  }
</style>
