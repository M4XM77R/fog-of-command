<script lang="ts">
  import { onMount } from "svelte";
  import { game } from "./lib/game.svelte";
  import { t } from "./lib/i18n";
  import TopBar from "./lib/components/TopBar.svelte";
  import SquadList from "./lib/components/SquadList.svelte";
  import MapView from "./lib/components/MapView.svelte";
  import RadioLog from "./lib/components/RadioLog.svelte";
  import CommandBar from "./lib/components/CommandBar.svelte";
  import type { Pos } from "./lib/types";

  /** A point the player marked on the map, offered as a place in the order. */
  let mapPoint = $state<Pos | null>(null);
  let squadSelected = $state(true);

  onMount(() => {
    const pending = game.connect();
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key === " ") {
      event.preventDefault();
      void game.togglePause();
    } else if (event.key === "1") {
      squadSelected = true;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if game.ready && game.picture}
  <div class="layout">
    <header><TopBar picture={game.picture} /></header>
    <aside class="squads">
      <SquadList picture={game.picture} time={game.time} bind:selected={squadSelected} />
    </aside>
    <main><MapView picture={game.picture} time={game.time} bind:mapPoint /></main>
    <aside class="radio"><RadioLog
        callsign={game.picture.briefing.callsign}
        intel={game.picture.briefing.intel}
        entries={game.radioLog}
      /></aside>
    <footer>
      <CommandBar picture={game.picture} {squadSelected} bind:mapPoint />
    </footer>
  </div>
{:else}
  <p class="connecting mono">{t("top.connecting")}</p>
{/if}

<style>
  .layout {
    display: grid;
    height: 100%;
    grid-template-columns: minmax(200px, 18%) 1fr minmax(300px, 22%);
    grid-template-rows: auto 1fr auto;
    grid-template-areas:
      "top top top"
      "squads map radio"
      "cmd cmd cmd";
    gap: 1px;
    background: var(--line);
  }
  header {
    grid-area: top;
  }
  .squads {
    grid-area: squads;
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
