<script lang="ts">
  import { age, duration } from "../format";
  import { t, tm } from "../i18n";
  import { game } from "../game.svelte";
  import { orderText, wordText } from "../text";
  import type { OrderStatus, PlayerPicture, Tick } from "../types";
  import StatusBadge from "./StatusBadge.svelte";

  let {
    picture,
    time,
    selected = $bindable(),
  }: { picture: PlayerPicture; time: Tick; selected: string | null } = $props();

  /** Display only: bought time minus the time since the launch report. */
  function flightLeft(launched: Tick | null, grounded: boolean): Tick {
    if (launched === null) return picture.briefing.drone_time;
    if (grounded) return 0;
    return picture.briefing.drone_time - (time - launched);
  }

  /** The call did not get through, or the unit wants it again. */
  const needsResend = (o: OrderStatus) => o.state === "say_again" || o.state === "no_ack" || o.state === "confirm";
</script>

<section>
  <h2>{t("units.title")}</h2>
  {#each picture.units as unit, i (unit.callsign)}
    {@const fix = unit.last_position}
    <button
      class="unit"
      aria-pressed={selected === unit.callsign}
      disabled={unit.kind === "post"}
      onclick={() => (selected = unit.callsign)}
    >
      <span class="head">
        <span class="key mono">{i + 1}</span>
        <span class="callsign">{unit.callsign}</span>
        <span class="kind">{t(`kind.${unit.kind}`)}</span>
      </span>
      <StatusBadge status={unit.status} />
      {#if picture.briefing.battle && unit.kind === "squad"}
        <span class="line strength" class:alert={unit.strength < 50}>
          <span class="bar"><span style="width: {unit.strength}%"></span></span>
          <span class="mono">{unit.strength === 0 ? t("units.out_of_action") : t("units.strength", { n: unit.strength })}</span>
        </span>
      {:else if unit.compromised}
        <span class="line alert">⚠ {t("units.compromised")}</span>
      {/if}
      {#if unit.escorting}
        <span class="line good">★ {tm("units.escorting")}</span>
      {/if}
      {#if unit.kind === "drone"}
        <span class="line mono">{t("units.flight", { time: duration(flightLeft(unit.launched, unit.status === "grounded")) })}</span>
      {/if}
      {#if unit.kind !== "post"}
        <span class="line">
          {fix ? t("units.last_fix", { age: age(time - fix.tick) }) : t("units.no_fix")}
        </span>
        <span class="line">
          {unit.reached.length > 0
            ? t("units.reached", { list: unit.reached.join(", ") })
            : t("units.reached_none")}
        </span>
      {/if}
      {#if unit.waiting.length > 0}
        <span class="line word">{t("units.waiting", { list: unit.waiting.map((o) => wordText(o.codeword)).join(", ") })}</span>
      {/if}
      {#if unit.last_order && unit.last_order.state !== "withdrawn"}
        {@const order = unit.last_order}
        <span class="line order {order.state}">
          {t(`order.state.${order.state}`)}
          <span class="what">{t("units.last_order", { order: orderText(order.command) })}</span>
        </span>
      {/if}
    </button>
    {#if unit.last_order && needsResend(unit.last_order)}
      {@const command = unit.last_order.command}
      <button class="resend" onclick={() => game.send(command)}>↻ {t("units.resend")}</button>
    {/if}
  {/each}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    overflow-y: auto;
    height: 100%;
  }
  .unit {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    text-align: left;
  }
  .unit:disabled {
    opacity: 1;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .key {
    border: 1px solid var(--line);
    border-radius: 2px;
    padding: 0 5px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .callsign {
    color: var(--own);
    font-weight: 600;
  }
  .kind {
    font-size: 11px;
    color: var(--text-dim);
  }
  .line {
    font-size: 12px;
    color: var(--text-dim);
  }
  .alert {
    color: var(--unknown);
  }
  .good {
    color: var(--civilian);
  }
  .word {
    color: var(--unknown);
  }
  .order {
    display: flex;
    flex-direction: column;
  }
  .order .what {
    font-size: 11px;
  }
  .order.acknowledged {
    color: var(--civilian);
  }
  .order.say_again,
  .order.confirm,
  .order.no_ack {
    color: var(--unknown);
  }
  .resend {
    margin-top: -6px;
    border-color: var(--unknown);
    color: var(--unknown);
    font-size: 12px;
  }
  .strength {
    display: flex;
    align-items: center;
    gap: 0.5em;
  }
  .bar {
    flex: 1;
    height: 4px;
    background: var(--line, #333);
    border-radius: 2px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--own);
  }
  .strength.alert .bar span {
    background: var(--enemy);
  }
</style>
