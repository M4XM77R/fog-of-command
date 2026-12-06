<script lang="ts">
  // The operations of the game: training and missions, with their file and record.
  import { game } from "../game.svelte";
  import { has, t } from "../i18n";
  import { blip, wake } from "../sound";
  import type { MissionEntry } from "../types";
  import VerdictBadge from "./VerdictBadge.svelte";

  let selected = $state(
    game.missions.find((m) => !(game.progress?.missions[m.id]?.best ?? null))?.id ??
      game.missions[0]?.id ??
      null,
  );
  const mission = $derived(game.missions.find((m) => m.id === selected) ?? null);

  /** `mission.<key>.<part>` or `story.<key>.<part>`, if the language file has it. */
  function text(m: MissionEntry, part: string, prefix = "mission"): string | null {
    const key = `${prefix}.${m.text_key}.${part}`;
    return m.text_key && has(key) ? t(key) : null;
  }

  function begin() {
    if (!mission) return;
    wake();
    blip();
    void game.open(mission.id);
  }

  function onkeydown(event: KeyboardEvent) {
    const i = game.missions.findIndex((m) => m.id === selected);
    if (event.key === "Escape") {
      game.show("title");
    } else if (event.key === "ArrowDown" && i + 1 < game.missions.length) {
      selected = game.missions[i + 1].id;
      blip();
    } else if (event.key === "ArrowUp" && i > 0) {
      selected = game.missions[i - 1].id;
      blip();
    } else if (event.key === "Enter") {
      begin();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="ops">
  <header>
    <button onclick={() => game.show("title")}>{t("nav.menu_back")}</button>
    <h1 class="mono">{t("ops.title")}</h1>
  </header>
  <ul class="list">
    {#each game.missions as m (m.id)}
      {@const record = game.progress?.missions[m.id]}
      <li>
        <button class="entry" aria-pressed={selected === m.id} onclick={() => (selected = m.id)}>
          <span class="kind mono">{m.training ? t("ops.training") : t("ops.operation")}</span>
          <span class="name">{text(m, "title") ?? m.name}</span>
          <span class="status mono">
            {#if record?.best}
              <VerdictBadge verdict={record.best} small />
            {:else if record && record.attempts > 0}
              {t("ops.tried", { n: record.attempts })}
            {:else}
              {t("ops.new")}
            {/if}
          </span>
        </button>
      </li>
    {/each}
  </ul>
  {#if mission}
    <article>
      <p class="kind mono">{mission.training ? t("ops.training") : t("ops.operation")}</p>
      <h2 class="name">{text(mission, "title") ?? mission.name}</h2>
      {#if text(mission, "dossier", "story")}
        <p class="dossier">{text(mission, "dossier", "story")}</p>
      {/if}
      <p>{text(mission, "summary") ?? t("mission.generic.summary")}</p>
      <dl class="mono">
        <dt>{t("ops.window")}</dt>
        <dd>
          {mission.time_limit > 0
            ? t("mission.time_value", { min: Math.round(mission.time_limit / 600) })
            : t("mission.no_limit")}
        </dd>
        <dt>{t("ops.squads")}</dt>
        <dd>{mission.squads}</dd>
        {#if game.progress?.missions[mission.id]}
          {@const record = game.progress.missions[mission.id]}
          <dt>{t("ops.attempts")}</dt>
          <dd>{record.attempts}</dd>
          <dt>{t("ops.best")}</dt>
          <dd>{#if record.best}<VerdictBadge verdict={record.best} small />{:else}–{/if}</dd>
        {/if}
      </dl>
      <button class="go" onclick={begin}>{t("ops.begin")}</button>
      {#if game.error}<p class="error mono">{game.error}</p>{/if}
    </article>
  {/if}
</div>

<style>
  .ops {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(300px, 32%) 1fr;
    grid-template-rows: auto 1fr;
    grid-template-areas:
      "top top"
      "list file";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 10px 16px;
    background: var(--surface);
  }
  h1 {
    margin: 0;
    font-size: 14px;
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }
  .list {
    grid-area: list;
    list-style: none;
    margin: 0;
    padding: 12px;
    background: var(--surface);
    overflow-y: auto;
  }
  .entry {
    display: grid;
    grid-template-columns: 1fr auto;
    grid-template-areas: "kind status" "name status";
    width: 100%;
    margin-bottom: 8px;
    padding: 12px 14px;
    text-align: left;
  }
  .entry .kind {
    grid-area: kind;
  }
  .entry .name {
    grid-area: name;
    font-size: 16px;
    font-weight: 600;
  }
  .entry .status {
    grid-area: status;
    align-self: center;
    font-size: 11px;
    color: var(--text-dim);
  }
  .kind {
    margin: 0;
    font-size: 11px;
    letter-spacing: 0.15em;
    text-transform: uppercase;
    color: var(--own);
  }
  article {
    grid-area: file;
    padding: 28px max(36px, calc(100% - 820px)) 28px 36px;
    background: var(--bg);
    overflow-y: auto;
  }
  article .name {
    margin: 4px 0 16px;
    font-size: 26px;
    color: var(--text);
    text-transform: none;
    letter-spacing: 0;
  }
  .dossier {
    padding-left: 12px;
    border-left: 2px solid var(--line);
    color: var(--text-dim);
    white-space: pre-line;
  }
  p {
    line-height: 1.6;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 18px;
    font-size: 13px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
  }
  .go {
    margin-top: 12px;
    padding: 10px 32px;
    border-color: var(--own);
    color: var(--own);
    font-weight: 600;
    font-size: 15px;
  }
  .error {
    color: var(--enemy);
    font-size: 12px;
  }
</style>
