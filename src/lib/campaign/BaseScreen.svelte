<script lang="ts">
  // The campaign's base (M8): facilities and units on the left, the region in the
  // middle, the picked outpost with the deployment on the right. No rules here:
  // prices, unlocks and checks all come from the backend.
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { blip, wake } from "../sound";
  import type { CampaignError, CampaignView, LogEntry, OutpostView, RecruitView } from "../types";
  import RegionMap from "./RegionMap.svelte";

  let { campaign }: { campaign: CampaignView } = $props();

  let selectedId = $state<number | null>(null);
  /** Callsigns picked for the next operation. */
  let picked = $state<string[]>([]);
  let confirmNew = $state(false);

  const outpost = $derived(campaign.outposts.find((o) => o.id === selectedId) ?? null);
  const sortie = $derived(
    picked
      .map((c) => campaign.roster.find((u) => u.callsign === c))
      .reduce((sum, u) => sum + (u ? (campaign.recruits.find((r) => r.class === u.class)?.sortie_cost ?? 0) : 0), 0),
  );

  // Start with the first two units picked and the nearest open outpost selected.
  $effect.pre(() => {
    if (selectedId === null) {
      selectedId = campaign.outposts.find((o) => o.status === "hostile")?.id ?? null;
    }
    if (picked.length === 0 && campaign.roster.length > 0) {
      picked = campaign.roster.slice(0, campaign.slots).map((u) => u.callsign);
    }
  });

  function select(id: number) {
    wake();
    blip();
    selectedId = id;
  }

  function toggle(callsign: string) {
    blip();
    picked = picked.includes(callsign)
      ? picked.filter((c) => c !== callsign)
      : picked.length < campaign.slots
        ? [...picked, callsign]
        : picked;
  }

  async function build(f: CampaignView["facilities"][number]["facility"]) {
    wake();
    if (await game.build(f)) blip();
  }

  async function recruit(r: RecruitView) {
    wake();
    if (await game.recruit(r.class)) blip();
  }

  function launch() {
    if (!outpost) return;
    wake();
    blip();
    void game.launch(outpost.id, [...picked]);
  }

  async function startOver() {
    confirmNew = false;
    selectedId = null;
    picked = [];
    await game.newCampaign();
  }

  function errorText(e: CampaignError): string {
    switch (e.type) {
      case "requires":
        return t("campaign_error.requires", { facility: t(`facility.${e.facility}`), level: e.level });
      case "not_enough_credits":
        return t("campaign_error.not_enough_credits", { needed: e.needed, have: e.have });
      case "locked":
        return t("campaign_error.locked", { needed: e.needed });
      case "too_many_units":
        return t("campaign_error.too_many_units", { slots: e.slots });
      case "unknown_unit":
      case "needs_coast":
        return t(`campaign_error.${e.type}`, { callsign: e.callsign });
      default:
        return t(`campaign_error.${e.type}`);
    }
  }

  function logText(e: LogEntry): string {
    switch (e.type) {
      case "founded":
        return t("log.founded", { day: e.day, region: e.region });
      case "built":
        return t("log.built", { day: e.day, facility: t(`facility.${e.facility}`), level: e.level, cost: e.cost });
      case "recruited":
        return t("log.recruited", { day: e.day, callsign: e.callsign, class: t(`class.${e.class}`), cost: e.cost });
      case "operation":
        return t(`log.operation.${e.result}`, {
          day: e.day,
          codename: e.codename,
          outpost: e.outpost,
          credits: e.credits,
        });
      case "won":
        return t("log.won", { day: e.day });
    }
  }

  function threat(o: OutpostView): string {
    return o.threat_low === o.threat_high
      ? t("base.threat_exact", { n: o.threat_low })
      : t("base.threat_range", { low: o.threat_low, high: o.threat_high });
  }

  function stats(r: RecruitView): string {
    const s = r.stats;
    const bonus = s.subdue_bonus_pct;
    return t("base.stats", {
      speed: (s.speed_mm_per_s / 1000).toFixed(1),
      sight: s.spot_range_m,
      noise: s.signature_pct,
      bonus: bonus > 0 ? `+${bonus}` : bonus < 0 ? `${bonus}` : "±0",
    });
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (confirmNew) confirmNew = false;
      else game.show("title");
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="base">
  <header>
    <button onclick={() => game.show("title")}>{t("nav.menu_back")}</button>
    <h1 class="mono">{t("base.title")}</h1>
    <span class="region">{campaign.region}</span>
    <span class="mono dim">{t("base.day", { n: campaign.day })}</span>
    <span class="mono dim">{t("base.captured", { n: campaign.captured, total: campaign.outposts.length })}</span>
    <span class="credits mono">{t("base.credits", { n: campaign.credits })}</span>
    {#if confirmNew}
      <span class="confirm">
        {t("base.new_question")}
        <button class="danger" onclick={startOver}>{t("base.new_yes")}</button>
        <button onclick={() => (confirmNew = false)}>{t("base.new_no")}</button>
      </span>
    {:else}
      <button class="quiet" onclick={() => (confirmNew = true)}>{t("base.new")}</button>
    {/if}
  </header>

  <aside class="left">
    <h2>{t("base.facilities")}</h2>
    <ul class="list">
      {#each campaign.facilities as f (f.facility)}
        <li class="item" class:built={f.level > 0}>
          <div class="row">
            <strong>{t(`facility.${f.facility}`)}</strong>
            <span class="mono dim small">
              {f.level > 0 ? t("base.level", { level: f.level, max: f.max_level }) : t("base.not_built")}
            </span>
          </div>
          <p class="desc">{t(`facility_desc.${f.facility}`)}</p>
          {#if f.next_cost !== null}
            <button
              class="buy"
              disabled={f.next_cost > campaign.credits}
              onclick={() => build(f.facility)}
            >
              {f.level === 0
                ? t("base.build", { cost: f.next_cost })
                : t("base.upgrade", { level: f.level + 1, cost: f.next_cost })}
            </button>
          {:else}
            <span class="mono small ok">{t("base.max")}</span>
          {/if}
        </li>
      {/each}
    </ul>

    <h2>{t("base.units")}</h2>
    <ul class="list">
      {#each campaign.recruits as r (r.class)}
        <li class="item" class:locked={!r.unlocked}>
          <div class="row">
            <strong>{t(`class.${r.class}`)}</strong>
            <span class="mono dim small">{t("base.sortie", { cost: r.sortie_cost })}</span>
          </div>
          <p class="desc">{t(`class_desc.${r.class}`)}</p>
          <p class="mono small dim">{stats(r)}</p>
          {#if r.unlocked}
            <button class="buy" disabled={r.cost > campaign.credits} onclick={() => recruit(r)}>
              {t("base.recruit", { cost: r.cost })}
            </button>
          {:else}
            <span class="mono small dim">
              {t("base.requires", { facility: t(`facility.${r.requires}`), level: r.requires_level })}
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  </aside>

  <main>
    <RegionMap {campaign} selected={selectedId} onselect={select} />
    <p class="legend mono small dim">{t("base.legend")}</p>
  </main>

  <aside class="right">
    {#if game.campaignError}
      <p class="error mono">{errorText(game.campaignError)}</p>
    {/if}
    {#if campaign.won}
      <section class="won">
        <p>{t("base.won", { region: campaign.region, days: campaign.day - 1 })}</p>
        <p class="dim small">{t("base.won_hint")}</p>
      </section>
    {/if}

    {#if outpost}
      <section>
        <p class="kind mono">{t(`outpost_kind.${outpost.kind}`)} · {t(`base.status.${outpost.status}`, { n: campaign.stronghold_after })}</p>
        <h2 class="name">{outpost.name}</h2>
        <p>{t(`objective.${outpost.objective}`)}</p>
        <dl class="mono">
          <dt>{t("base.threat")}</dt>
          <dd>{threat(outpost)}</dd>
          <dt>{t("base.terrain")}</dt>
          <dd>{t(`terrain.${outpost.terrain}`)}{outpost.coastal ? `, ${t("base.coastal")}` : ""}</dd>
          <dt>{t("base.reward")}</dt>
          <dd>{t("base.reward_value", { n: outpost.reward })}</dd>
          {#if outpost.attempts > 0}
            <dt>{t("base.attempts")}</dt>
            <dd>{outpost.attempts}</dd>
          {/if}
        </dl>
      </section>

      {#if outpost.status === "hostile"}
        <section>
          <h2>{t("base.deploy", { n: picked.length, slots: campaign.slots })}</h2>
          <p class="dim small">{t("base.deploy_hint", { slots: campaign.slots })}</p>
          <ul class="roster">
            {#each campaign.roster as u (u.callsign)}
              {@const on = picked.includes(u.callsign)}
              {@const blocked = u.class === "boat" && !outpost.coastal}
              <li>
                <button
                  class="unit"
                  aria-pressed={on}
                  disabled={blocked || (!on && picked.length >= campaign.slots)}
                  onclick={() => toggle(u.callsign)}
                >
                  <span class="tick mono">{on ? "▣" : "□"}</span>
                  <span class="own">{u.callsign}</span>
                  <span class="dim small">{t(`class.${u.class}`)}</span>
                </button>
              </li>
            {/each}
          </ul>
          <p class="mono small dim">{t("base.launch_cost", { cost: sortie })}</p>
          <button class="go" disabled={picked.length === 0 || sortie > campaign.credits} onclick={launch}>
            {t("base.launch")}
          </button>
        </section>
      {/if}
    {:else}
      <p class="dim">{t("base.pick")}</p>
    {/if}

    <section class="log">
      <h2>{t("base.log")}</h2>
      <ul>
        {#each campaign.log.slice(0, 12) as e, i (i)}
          <li class="small">{logText(e)}</li>
        {/each}
      </ul>
    </section>
  </aside>
</div>

<style>
  .base {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(270px, 22%) 1fr minmax(300px, 26%);
    grid-template-rows: auto 1fr;
    grid-template-areas:
      "top top top"
      "left map right";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 10px 16px;
    background: var(--surface);
  }
  h1 {
    margin: 0;
    font-size: 14px;
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }
  .region {
    font-weight: 600;
  }
  .credits {
    margin-left: auto;
    color: var(--unknown);
    font-size: 16px;
  }
  .confirm {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .quiet {
    color: var(--text-dim);
  }
  .danger {
    border-color: var(--enemy);
    color: var(--enemy);
  }
  aside {
    background: var(--surface);
    padding: 12px;
    overflow-y: auto;
  }
  .left {
    grid-area: left;
  }
  .right {
    grid-area: right;
  }
  main {
    grid-area: map;
    position: relative;
    background: var(--bg);
    min-height: 0;
    padding: 12px;
  }
  .legend {
    position: absolute;
    left: 16px;
    bottom: 6px;
    margin: 0;
  }
  .list,
  .roster,
  .log ul {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
  }
  .item {
    padding: 8px 10px;
    margin-bottom: 6px;
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
  }
  .item.built {
    border-left: 2px solid var(--own);
  }
  .item.locked {
    opacity: 0.6;
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .desc {
    margin: 4px 0;
    color: var(--text-dim);
    font-size: 12px;
    line-height: 1.4;
  }
  .buy {
    margin-top: 4px;
    padding: 4px 10px;
    font-size: 12px;
  }
  .small {
    font-size: 11px;
  }
  .dim {
    color: var(--text-dim);
  }
  .ok {
    color: var(--civilian);
  }
  .own {
    color: var(--own);
    font-weight: 600;
  }
  section {
    margin-bottom: 18px;
  }
  .kind {
    margin: 0;
    font-size: 11px;
    letter-spacing: 0.15em;
    text-transform: uppercase;
    color: var(--enemy);
  }
  .name {
    margin: 4px 0 8px;
    font-size: 22px;
    color: var(--text);
    text-transform: none;
    letter-spacing: 0;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 14px;
    font-size: 12px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
  }
  .unit {
    display: flex;
    align-items: baseline;
    gap: 8px;
    width: 100%;
    margin-bottom: 4px;
    text-align: left;
  }
  .unit[aria-pressed="true"] {
    border-color: var(--own);
  }
  .go {
    margin-top: 8px;
    width: 100%;
    padding: 10px;
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
    font-size: 15px;
  }
  .error {
    color: var(--enemy);
    font-size: 12px;
  }
  .won {
    padding: 10px;
    border: 1px solid var(--civilian);
    color: var(--civilian);
  }
  .log li {
    margin-bottom: 6px;
    color: var(--text-dim);
    line-height: 1.4;
  }
</style>
