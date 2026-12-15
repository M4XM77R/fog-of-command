<script lang="ts">
  // Details of one contact: where it came from, how old and how sure it is.
  import { age, clock, gridRef } from "../format";
  import { t } from "../i18n";
  import { reliabilityText, sourceText, strengthText } from "../intel";
  import type { ContactEntry, Tick } from "../types";

  let {
    contact,
    time,
    onclose,
  }: { contact: ContactEntry; time: Tick; onclose: () => void } = $props();
</script>

<div class="panel" role="dialog" aria-label={t("contact.title", { id: contact.id })}>
  <h2>{t("contact.title", { id: contact.id })}</h2>
  <dl class="mono">
    <dt>{t("contact.source")}</dt>
    <dd>{sourceText(contact)}</dd>
    <dt>{t("contact.strength")}</dt>
    <dd>{strengthText(contact.strength)}</dd>
    <dt>{t("contact.reliability")}</dt>
    <dd class={contact.reliability}>{reliabilityText(contact.reliability)}</dd>
    <dt>{t("contact.position")}</dt>
    <dd>{gridRef(contact.pos)}</dd>
    <dt>{t("contact.seen")}</dt>
    <dd>{t("contact.seen_value", { time: clock(contact.observed), age: age(time - contact.observed) })}</dd>
    <dt>{t("contact.received")}</dt>
    <dd>{clock(contact.received)}</dd>
  </dl>
  {#if contact.lost !== null}
    <p class="lost mono">{t("contact.lost", { time: clock(contact.lost) })}</p>
  {/if}
  {#if contact.detained !== null}
    <p class="lost mono">{t("contact.detained", { time: clock(contact.detained) })}</p>
  {/if}
  {#if contact.broken !== null}
    <p class="lost mono">{t("contact.broken", { time: clock(contact.broken) })}</p>
  {/if}
  {#if contact.destroyed !== null}
    <p class="lost mono">{t("contact.destroyed", { time: clock(contact.destroyed) })}</p>
  {/if}
  <button onclick={onclose}>{t("contact.close")}</button>
</div>

<style>
  .panel {
    position: absolute;
    top: 12px;
    right: 12px;
    width: 300px;
    padding: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 3px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0 0 10px;
    font-size: 12px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
  }
  .confirmed,
  .probable {
    color: var(--enemy);
  }
  .unclear {
    color: var(--unknown);
  }
  .lost {
    margin: 0 0 10px;
    font-size: 12px;
    color: var(--text-dim);
  }
</style>
