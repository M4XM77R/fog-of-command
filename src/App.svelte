<script lang="ts">
  import { onMount } from "svelte";
  import { game } from "./lib/game.svelte";
  import { t } from "./lib/i18n";
  import TopBar from "./lib/components/TopBar.svelte";
  import UnitList from "./lib/components/UnitList.svelte";
  import MapView from "./lib/components/MapView.svelte";
  import RadioLog from "./lib/components/RadioLog.svelte";
  import CommandBar from "./lib/components/CommandBar.svelte";
  import MissionScreen from "./lib/screens/MissionScreen.svelte";
  import ReconScreen from "./lib/screens/ReconScreen.svelte";
  import PlanningScreen from "./lib/screens/PlanningScreen.svelte";
  import BriefingScreen from "./lib/screens/BriefingScreen.svelte";
  import DebriefScreen from "./lib/screens/DebriefScreen.svelte";
  import TitleScreen from "./lib/menu/TitleScreen.svelte";
  import IntroScreen from "./lib/menu/IntroScreen.svelte";
  import OperationsScreen from "./lib/menu/OperationsScreen.svelte";
  import BaseScreen from "./lib/campaign/BaseScreen.svelte";
  import SettingsScreen from "./lib/menu/SettingsScreen.svelte";
  import ControlsScreen from "./lib/menu/ControlsScreen.svelte";
  import TutorialCard from "./lib/menu/TutorialCard.svelte";
  import PauseMenu from "./lib/menu/PauseMenu.svelte";
  import HelpOverlay from "./lib/menu/HelpOverlay.svelte";
  import { fade } from "svelte/transition";
  import type { Pos, SubdueAim } from "./lib/types";
  import { wake } from "./lib/sound";

  /** Points the player marked on the map, offered as a route in the order bar. */
  let mapPoints = $state<Pos[]>([]);
  let selected = $state<string | null>(null);
  /** The takedown being ordered, drawn as a range ring on the map. */
  let aim = $state<SubdueAim | null>(null);

  onMount(() => {
    const pending = game.connect();
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  });

  // Select the first unit once the mission runs; forget it when the mission closes.
  $effect(() => {
    if (!game.picture) selected = null;
    else if (selected === null) selected = game.picture.units[0]?.callsign ?? null;
  });

  function onKeydown(event: KeyboardEvent) {
    wake();
    if (event.target instanceof HTMLSelectElement || event.target instanceof HTMLInputElement) return;
    if (event.key === "m" || event.key === "M") {
      game.toggleMute();
      return;
    }
    if (game.screen !== "mission") return;
    if (event.key === "Escape") {
      if (game.helpOpen) game.helpOpen = false;
      else game.menuOpen = !game.menuOpen;
      return;
    }
    if (event.key === "F1" || event.key === "?") {
      event.preventDefault();
      game.helpOpen = !game.helpOpen;
      return;
    }
    if (game.menuOpen || game.helpOpen) return;
    if (event.key === "Enter" && game.tutorial?.step?.until.type === "continue") {
      event.preventDefault();
      void game.continueTutorial();
      return;
    }
    if (game.phase !== "running" || !game.picture) return;
    if (event.key === " ") {
      event.preventDefault();
      void game.togglePause();
    } else if (event.key === "+") {
      void game.shiftSpeed(true);
    } else if (event.key === "-") {
      void game.shiftSpeed(false);
    } else {
      const unit = game.picture.units[Number(event.key) - 1];
      if (unit && unit.kind !== "post") selected = unit.callsign;
    }
  }

  function onpick(pos: Pos, shift: boolean) {
    mapPoints = shift ? [...mapPoints, pos] : [pos];
  }
</script>

<svelte:window onkeydown={onKeydown} onpointerdown={wake} />

{#if !game.ready}
  <p class="connecting mono">{t("app.connecting")}</p>
{:else}
  {#key `${game.screen}:${game.phase}`}
    <div class="screen" in:fade={{ duration: 250 }}>
      {#if game.screen === "title"}
        <TitleScreen />
      {:else if game.screen === "intro"}
        <IntroScreen />
      {:else if game.screen === "operations"}
        <OperationsScreen />
      {:else if game.screen === "base" && game.campaign}
        <BaseScreen campaign={game.campaign} />
      {:else if game.screen === "settings"}
        <SettingsScreen />
      {:else if game.screen === "controls"}
        <ControlsScreen />
      {:else if !game.briefing || !game.plan || !game.menu}
        <p class="connecting mono">{t("app.connecting")}</p>
      {:else if game.phase === "mission"}
        <MissionScreen briefing={game.briefing} />
      {:else if game.phase === "recon"}
        <ReconScreen briefing={game.briefing} menu={game.menu} />
      {:else if game.phase === "planning"}
        <PlanningScreen briefing={game.briefing} />
      {:else if game.phase === "briefing"}
        <BriefingScreen briefing={game.briefing} menu={game.menu} />
      {:else if game.phase === "debrief" && game.debrief && game.picture}
        <DebriefScreen debrief={game.debrief} picture={game.picture} entries={game.radioLog} />
      {:else if game.picture}
        {@const picture = game.picture}
        <div class="layout">
          <header data-tutorial="top_bar"><TopBar briefing={picture.briefing} /></header>
          <aside class="units" data-tutorial="units">
            <UnitList {picture} time={game.time} bind:selected />
          </aside>
          <main data-tutorial="map">
            <MapView briefing={picture.briefing} {picture} time={game.time} {selected} {mapPoints} {onpick} {aim} extent={game.menu.post_sites.map((s) => s.pos)} />
          </main>
          <aside class="radio" data-tutorial="radio"><RadioLog briefing={picture.briefing} entries={game.radioLog} /></aside>
          <footer data-tutorial="orders">
            <CommandBar {picture} bind:selected bind:mapPoints bind:aim />
          </footer>
        </div>
      {:else}
        <p class="connecting mono">{t("app.connecting")}</p>
      {/if}
    </div>
  {/key}
  {#if game.screen === "mission"}
    {#if game.tutorial?.step && !game.menuOpen}
      <TutorialCard tutorial={game.tutorial} />
    {/if}
    {#if game.menuOpen}
      <PauseMenu />
    {/if}
    {#if game.helpOpen}
      <HelpOverlay />
    {/if}
  {/if}
{/if}

<style>
  .screen {
    height: 100%;
  }
  .layout {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(220px, 18%) 1fr minmax(320px, 24%);
    grid-template-rows: auto 1fr auto;
    grid-template-areas:
      "top top top"
      "units map radio"
      "cmd cmd cmd";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
  }
  .units {
    grid-area: units;
    min-height: 0;
  }
  main {
    grid-area: map;
    min-width: 0;
    min-height: 0;
  }
  .radio {
    grid-area: radio;
    min-height: 0;
  }
  footer {
    grid-area: cmd;
  }
  header,
  aside,
  main,
  footer {
    background: var(--surface);
  }
  .connecting {
    padding: 24px;
    color: var(--text-dim);
  }
</style>
