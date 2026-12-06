<script lang="ts">
  // The story so far, typed out like a telex. Space or Enter: next, Esc: skip.
  import { onDestroy } from "svelte";
  import { game } from "../game.svelte";
  import { has, t } from "../i18n";
  import { blip, tick, wake } from "../sound";

  /** Cards `story.intro.1`, `story.intro.2`, ... as many as the language file has. */
  const cards: string[] = [];
  for (let n = 1; ; n++) {
    const key = `story.intro.${n}`;
    if (!has(key)) break;
    cards.push(t(key));
  }

  let card = $state(0);
  let shown = $state(0);
  const full = $derived(cards[card] ?? "");
  const done = $derived(shown >= full.length);

  const timer = setInterval(() => {
    if (shown < full.length) {
      shown += 1;
      if (shown % 3 === 0 && full[shown - 1] !== " ") tick();
    }
  }, 22);
  onDestroy(() => clearInterval(timer));

  async function finish() {
    await game.introSeen();
    game.back();
  }

  function next() {
    wake();
    if (!done) {
      shown = full.length;
      return;
    }
    blip();
    if (card + 1 < cards.length) {
      card += 1;
      shown = 0;
    } else {
      void finish();
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      void finish();
    } else if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      next();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="intro" role="presentation" onclick={next}>
  <div class="sheet mono">
    <p class="head">{t("intro.head", { n: card + 1, total: cards.length })}</p>
    <p class="text">{full.slice(0, shown)}<span class="cursor" class:blink={done}>█</span></p>
  </div>
  <p class="keys mono">
    {done ? t("intro.next") : t("intro.faster")} · {t("intro.skip")}
  </p>
  <button class="skip" onclick={(e) => (e.stopPropagation(), void finish())}>{t("intro.skip_button")}</button>
</div>

<style>
  .intro {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    background: radial-gradient(ellipse at center, #121a16 0%, var(--bg) 70%);
    cursor: pointer;
  }
  .sheet {
    width: min(720px, 80vw);
    min-height: 260px;
    padding: 28px 32px;
    border: 1px solid var(--line);
    background: color-mix(in srgb, var(--surface) 70%, transparent);
  }
  .head {
    margin: 0 0 18px;
    color: var(--own);
    font-size: 12px;
    letter-spacing: 0.2em;
  }
  .text {
    margin: 0;
    font-size: 16px;
    line-height: 1.7;
    white-space: pre-line;
  }
  .cursor {
    color: var(--own);
  }
  .blink {
    animation: blink 1s steps(1) infinite;
  }
  @keyframes blink {
    50% {
      opacity: 0;
    }
  }
  .keys {
    margin-top: 18px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .skip {
    position: absolute;
    right: 24px;
    bottom: 24px;
  }
</style>
