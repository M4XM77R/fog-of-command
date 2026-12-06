<script lang="ts">
  // Phase 4: how independently each squad acts, and a last look at the plan.
  import MapView from "../components/MapView.svelte";
  import { game } from "../game.svelte";
  import { t } from "../i18n";
  import { actionText, wordText } from "../text";
  import type { Briefing, ContactRule, Pace, Plan, ReconMenu } from "../types";
  import PhaseBar from "./PhaseBar.svelte";

  let { briefing, menu }: { briefing: Briefing; menu: ReconMenu } = $props();
  // The draft lives in `game`; edited there directly, since a prop must not be changed by its child.
  const plan = $derived(game.plan as Plan);

  const squads = $derived(briefing.units.filter((u) => u.kind === "squad"));
  const paces: Pace[] = ["quiet", "fast"];
  const rules: ContactRule[] = ["hold", "continue", "evade"];

  const recon = $derived(
    [
      ...menu.tips.filter((o) => plan.recon.tips.includes(o.index)).map((o) => o.id),
      ...(plan.recon.post !== null && menu.post_callsign
        ? [`${menu.post_callsign} (${menu.post_sites[plan.recon.post]?.name ?? "?"})`]
        : []),
      ...(plan.recon.drone_points > 0 && menu.drone_callsign
        ? [`${menu.drone_callsign} ${t("recon.drone_time", { min: (plan.recon.drone_points * menu.budget.drone_s_per_point) / 60 })}`]
        : []),
    ].join(", ") || t("brief.none"),
  );
</script>

<div class="screen">
  <header>
    <PhaseBar back="planning" nextLabel={t("nav.start")} onnext={() => game.start()} />
  </header>
  <aside data-tutorial="sidebar">
    <p class="mono dim">{t("brief.recon", { list: recon })}</p>
    {#each squads as s, i (s.callsign)}
      {@const sp = plan.squads[i]}
      <section>
        <h2 class="own">{s.callsign}</h2>
        <div class="row" role="group" aria-label={t("brief.pace")}>
          <span>{t("brief.pace")}</span>
          {#each paces as p (p)}
            <button aria-pressed={sp.pace === p} title={t(`pace.${p}_hint`)} onclick={() => (sp.pace = p)}>
              {t(`pace.${p}`)}
            </button>
          {/each}
        </div>
        <p class="hint">{t(`pace.${sp.pace}_hint`)}</p>
        <div class="row" role="group" aria-label={t("brief.contact")}>
          <span>{t("brief.contact")}</span>
        </div>
        <div class="row">
          {#each rules as r (r)}
            <button aria-pressed={sp.on_contact === r} onclick={() => (sp.on_contact = r)}>{t(`rule.${r}`)}</button>
          {/each}
        </div>
        <p class="mono small">
          {sp.route.length > 0 ? t("brief.route", { list: sp.route.map((w) => w.name).join(" → ") }) : t("brief.no_route")}
        </p>
        <p class="mono small">
          {t("brief.words", {
            list:
              sp.on_codeword.map((o) => `${wordText(o.codeword)}: ${actionText(o.action)}`).join("; ") ||
              t("brief.none"),
          })}
        </p>
        <p class="mono small">
          {t("brief.fallback", {
            list: sp.fallback.length > 0 ? sp.fallback.map((w) => w.name).join(" → ") : (briefing.exfil?.name ?? "-"),
          })}
        </p>
      </section>
    {/each}
  </aside>
  <main data-tutorial="map"><MapView {briefing} {plan} extent={menu.post_sites.map((s) => s.pos)} /></main>
</div>

<style>
  .screen {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(360px, 30%) 1fr;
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
  section {
    margin-top: 16px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .own {
    color: var(--own);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 6px 0;
  }
  .row > span {
    color: var(--text-dim);
    font-size: 12px;
    min-width: 10ch;
  }
  .hint,
  .dim {
    color: var(--text-dim);
    font-size: 12px;
    margin: 2px 0;
  }
  .small {
    font-size: 12px;
    margin: 4px 0;
  }
</style>
