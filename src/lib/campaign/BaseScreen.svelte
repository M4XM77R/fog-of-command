<script lang="ts">
  // The campaign (M8, front map since M9): facilities and units on the left, the
  // front map in the middle, battle groups and the picked outpost on the right.
  // No rules here: prices, reach, odds and checks all come from the backend.
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { blip, wake } from "../sound";
  import type {
    CampaignError,
    CampaignView,
    Cell,
    Difficulty,
    LogEntry,
    OutpostView,
    RecruitView,
    RosterUnit,
    TargetView,
  } from "../types";
  import RegionMap from "./RegionMap.svelte";

  let { campaign }: { campaign: CampaignView | null } = $props();

  const DIFFICULTIES: Difficulty[] = ["easy", "normal", "hard"];

  let groupId = $state<number | null>(null);
  let outpostId = $state<number | null>(null);
  /** Idle callsigns picked for a new group. */
  let picked = $state<string[]>([]);
  let confirmNew = $state(false);

  const group = $derived(campaign?.groups.find((g) => g.id === groupId) ?? null);
  const outpost = $derived(campaign?.outposts.find((o) => o.id === outpostId) ?? null);
  const atBase = $derived(campaign?.groups.filter((g) => g.at_base).length ?? 0);

  // Forget picks that no longer exist (a unit joined a group, a group was disbanded).
  $effect.pre(() => {
    if (!campaign) return;
    const idle = campaign.idle;
    if (picked.some((c) => !idle.includes(c))) picked = picked.filter((c) => idle.includes(c));
    if (groupId !== null && !campaign.groups.some((g) => g.id === groupId)) groupId = null;
  });

  function same(a: Cell, b: Cell): boolean {
    return a.x === b.x && a.y === b.y;
  }

  function selectGroup(id: number) {
    wake();
    blip();
    groupId = groupId === id ? null : id;
  }

  function selectOutpost(id: number) {
    wake();
    blip();
    outpostId = id;
    // An outpost the picked group can attack: keep the group, show both.
  }

  async function march(cell: Cell) {
    if (!group) return;
    wake();
    if (await game.moveGroup(group.id, cell)) blip();
  }

  function pickTarget(cell: Cell) {
    const o = campaign?.outposts.find((x) => same(x.cell, cell));
    if (o) outpostId = o.id;
    blip();
  }

  async function auto(target: TargetView) {
    if (!group) return;
    wake();
    if (await game.attack(group.id, target.cell)) blip();
  }

  function infiltrate(target: TargetView) {
    if (!group || target.outpost === null) return;
    wake();
    blip();
    void game.launch(group.id, target.outpost);
  }

  function command(target: TargetView) {
    if (!group) return;
    wake();
    blip();
    void game.battle(group.id, target.cell);
  }

  /** The button that leads the battle: assault an outpost, engage or hold against a band. */
  function battleKey(target: TargetView): "assault" | "engage" | "hold" {
    return target.outpost !== null ? "assault" : target.hold ? "hold" : "engage";
  }

  function toggle(callsign: string) {
    if (!campaign) return;
    blip();
    picked = picked.includes(callsign)
      ? picked.filter((c) => c !== callsign)
      : picked.length < campaign.slots
        ? [...picked, callsign]
        : picked;
  }

  async function form() {
    wake();
    if (await game.formGroup([...picked])) {
      blip();
      picked = [];
      groupId = game.campaign?.groups.at(-1)?.id ?? null;
    }
  }

  async function disband() {
    if (!group) return;
    wake();
    if (await game.disbandGroup(group.id)) blip();
  }

  async function endDay() {
    wake();
    if (await game.endDay()) blip();
  }

  async function build(f: CampaignView["facilities"][number]["facility"]) {
    wake();
    if (await game.build(f)) blip();
  }

  async function recruit(r: RecruitView) {
    wake();
    if (await game.recruit(r.class)) blip();
  }

  async function start(difficulty: Difficulty) {
    confirmNew = false;
    groupId = null;
    outpostId = null;
    picked = [];
    wake();
    await game.newCampaign(difficulty);
  }

  function targetName(target: TargetView): string {
    const o = campaign?.outposts.find((x) => x.id === target.outpost);
    return o ? o.name : t("front.raiders");
  }

  function odds(target: TargetView): string {
    return target.chance_low === target.chance_high
      ? t("front.odds_exact", { n: target.chance_low })
      : t("front.odds_range", { low: target.chance_low, high: target.chance_high });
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
      case "too_many_groups":
        return t("campaign_error.too_many_groups", { max: e.max });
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
      case "battle":
        return t(`log.battle.${e.kind}.${e.won ? "won" : "lost"}`, {
          day: e.day,
          group: e.group,
          place: e.place ?? "",
        });
      case "base_attacked":
        return t(`log.base_attacked.${e.held ? "held" : "hit"}`, { day: e.day, hp: e.hp });
      case "retaken":
        return t("log.retaken", { day: e.day, outpost: e.outpost });
      case "held":
        return t("log.held", { day: e.day, outpost: e.outpost });
      case "dawn":
        return t("log.dawn", { day: e.day, income: e.income });
      case "lost":
        return t("log.lost", { day: e.day });
      case "unit_lost":
        return t("log.unit_lost", { day: e.day, callsign: e.callsign });
      case "called_off":
        return t("log.called_off", { day: e.day, group: e.group, place: e.place ?? t("log.the_band") });
    }
  }

  /** A unit's strength, shown only when it took losses. */
  function wounded(u: RosterUnit | undefined): string {
    return u && u.strength < 100 ? t("front.strength", { n: u.strength }) : "";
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
      else if (groupId !== null) groupId = null;
      else game.show("title");
    }
  }
</script>

<svelte:window {onkeydown} />

{#if !campaign || confirmNew}
  <div class="start">
    <section>
      <p class="kind mono">{t("menu.eyebrow")}</p>
      <h1 class="name">{t("front.start_title")}</h1>
      <p class="dim">{t("front.start_text")}</p>
      {#if confirmNew}
        <p class="error">{t("base.new_question")}</p>
      {/if}
      <ul class="choices">
        {#each DIFFICULTIES as d (d)}
          <li>
            <button class="choice" onclick={() => start(d)}>
              <strong>{t(`difficulty.${d}`)}</strong>
              <span class="dim small">{t(`difficulty_desc.${d}`)}</span>
            </button>
          </li>
        {/each}
      </ul>
      <button class="quiet" onclick={() => (confirmNew ? (confirmNew = false) : game.show("title"))}>
        {confirmNew ? t("base.new_no") : t("nav.menu_back")}
      </button>
    </section>
  </div>
{:else}
<div class="base">
  <header>
    <button onclick={() => game.show("title")}>{t("nav.menu_back")}</button>
    <h1 class="mono">{t("base.title")}</h1>
    <span class="region">{campaign.region}</span>
    <span class="mono dim">{t("base.day", { n: campaign.day })} · {t(`difficulty.${campaign.difficulty}`)}</span>
    <span class="mono dim">{t("base.captured", { n: campaign.captured, total: campaign.outposts.length })}</span>
    <span class="mono hp" title={t("front.defences_hint")}>
      {t("front.defences")}
      {"◆".repeat(campaign.base_hp)}<span class="dim">{"◇".repeat(campaign.base_hp_max - campaign.base_hp)}</span>
    </span>
    <span class="credits mono">
      {t("base.credits", { n: campaign.credits })}
      <span class="dim small">{t("front.income", { n: campaign.income })}</span>
    </span>
    <button class="go small-go" disabled={campaign.won || campaign.lost} onclick={endDay}>{t("front.end_day")}</button>
    <button class="quiet" onclick={() => (confirmNew = true)}>{t("base.new")}</button>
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
    <RegionMap
      {campaign}
      {group}
      outpost={outpostId}
      onoutpost={selectOutpost}
      ongroup={selectGroup}
      onmove={march}
      ontarget={pickTarget}
    />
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
    {:else if campaign.lost}
      <section class="lost">
        <p>{t("front.lost", { region: campaign.region, days: campaign.day })}</p>
        <p class="dim small">{t("base.won_hint")}</p>
      </section>
    {/if}

    {#if group}
      <section class="panel">
        <div class="row">
          <h2>{t("front.group", { n: group.id })}</h2>
          <button class="quiet small" onclick={() => (groupId = null)}>✕</button>
        </div>
        <ul class="plain" title={t("front.heal_hint")}>
          {#each group.units as u (u.callsign)}
            <li>
              <span class="own">{u.callsign}</span> <span class="dim small">{t(`class.${u.class}`)}</span>
              <span class="mono small" class:alert={u.strength < 50}>{wounded(u)}</span>
            </li>
          {/each}
        </ul>
        <p class="mono small dim">
          {t("front.group_stats", { power: group.power, moves: group.moves, cost: group.sortie_cost })}
        </p>
        <p class="small">
          {#if group.moved && group.fought}
            {t("front.spent")}
          {:else if group.moved}
            {t("front.moved")}
          {:else}
            {t("front.march_hint")}
          {/if}
        </p>
        {#each group.targets as target (`${target.cell.x},${target.cell.y}`)}
          <div class="target" class:focus={target.outpost !== null && target.outpost === outpostId}>
            <div class="row">
              <strong class="enemy">{targetName(target)}</strong>
              <span class="mono small">{odds(target)}</span>
            </div>
            <div class="actions">
              <button
                class="buy"
                disabled={group.sortie_cost > campaign.credits}
                title={t("front.auto_hint")}
                onclick={() => auto(target)}
              >
                {t("front.auto", { cost: group.sortie_cost })}
              </button>
              <button
                class="buy own-border"
                disabled={group.sortie_cost > campaign.credits}
                title={t(`front.${battleKey(target)}_hint`)}
                onclick={() => command(target)}
              >
                {t(`front.${battleKey(target)}`)}
              </button>
              {#if target.outpost !== null}
                <button
                  class="buy own-border"
                  disabled={group.sortie_cost > campaign.credits}
                  title={t("front.infiltrate_hint")}
                  onclick={() => infiltrate(target)}
                >
                  {t("front.infiltrate")}
                </button>
              {/if}
            </div>
          </div>
        {/each}
        {#if group.at_base}
          <button class="quiet small" onclick={disband}>{t("front.disband")}</button>
        {/if}
      </section>
    {/if}

    <section>
      <h2>{t("front.groups", { n: campaign.groups.length, max: campaign.max_groups })}</h2>
      <ul class="plain">
        {#each campaign.groups as g (g.id)}
          <li>
            <button class="unit" aria-pressed={g.id === groupId} onclick={() => selectGroup(g.id)}>
              <span class="tick mono">{g.id}</span>
              <span class="own">{g.units.map((u) => u.callsign).join(", ")}</span>
              <span class="dim small">
                {g.moved && g.fought ? t("front.state_spent") : g.moved ? t("front.state_moved") : t("front.state_ready")}
              </span>
            </button>
          </li>
        {/each}
      </ul>
      {#if campaign.idle.length > 0}
        <p class="dim small">{t("front.form_hint", { slots: campaign.slots, n: atBase })}</p>
        <ul class="plain">
          {#each campaign.idle as callsign (callsign)}
            {@const on = picked.includes(callsign)}
            {@const unit = campaign.roster.find((u) => u.callsign === callsign)}
            <li>
              <button
                class="unit"
                aria-pressed={on}
                disabled={!on && picked.length >= campaign.slots}
                onclick={() => toggle(callsign)}
              >
                <span class="tick mono">{on ? "▣" : "□"}</span>
                <span class="own">{callsign}</span>
                <span class="dim small">{unit ? t(`class.${unit.class}`) : ""}</span>
                <span class="mono small" class:alert={(unit?.strength ?? 100) < 50}>{wounded(unit)}</span>
              </button>
            </li>
          {/each}
        </ul>
        <button
          class="buy"
          disabled={picked.length === 0 || campaign.groups.length >= campaign.max_groups}
          onclick={form}
        >
          {t("front.form")}
        </button>
      {/if}
    </section>

    {#if outpost}
      <section>
        <p class="kind mono">{t(`outpost_kind.${outpost.kind}`)} · {t(`base.status.${outpost.status}`, { n: campaign.stronghold_after })}</p>
        <h2 class="name">{outpost.name}</h2>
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
    {/if}

    <section class="log">
      <h2>{t("base.log")}</h2>
      <ul>
        {#each campaign.log.slice(0, 16) as e, i (i)}
          <li class="small" class:alert={e.type === "base_attacked" || e.type === "retaken" || e.type === "lost" || e.type === "unit_lost"}>{logText(e)}</li>
        {/each}
      </ul>
    </section>
  </aside>
</div>
{/if}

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
    display: flex;
    gap: 8px;
    align-items: baseline;
    color: var(--unknown);
    font-size: 16px;
  }
  .quiet {
    color: var(--text-dim);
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
  .start {
    display: grid;
    place-items: center;
    height: 100%;
    background: var(--bg);
  }
  .start section {
    max-width: 520px;
  }
  .choices {
    list-style: none;
    padding: 0;
    margin: 18px 0;
  }
  .choice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    width: 100%;
    margin-bottom: 8px;
    padding: 12px 14px;
    text-align: left;
  }
  .choice:hover,
  .choice:focus-visible {
    border-color: var(--own);
  }
  .hp {
    color: var(--own);
  }
  .small-go {
    width: auto;
    margin: 0;
    padding: 6px 14px;
    font-size: 13px;
  }
  .plain {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
  }
  .panel {
    padding: 10px;
    border: 1px solid var(--own);
    border-radius: 3px;
    background: var(--bg);
  }
  .panel h2 {
    margin: 0;
  }
  .target {
    margin: 8px 0;
    padding: 8px;
    border: 1px solid var(--line);
    border-left: 2px solid var(--enemy);
  }
  .target.focus {
    border-color: var(--unknown);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .own-border {
    border-color: var(--own);
    color: var(--own);
  }
  .enemy {
    color: var(--enemy);
  }
  .lost {
    padding: 10px;
    border: 1px solid var(--enemy);
    color: var(--enemy);
  }
  .log li.alert {
    color: var(--enemy);
  }
  .log li {
    margin-bottom: 6px;
    color: var(--text-dim);
    line-height: 1.4;
  }
</style>
