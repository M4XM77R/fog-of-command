<script lang="ts">
  // The assessment in one word, with symbol and colour (DESIGN.md: never colour alone).
  import { t } from "../i18n";
  import type { Verdict } from "../types";

  let { verdict, small = false }: { verdict: Verdict; small?: boolean } = $props();

  const symbols: Record<Verdict, string> = {
    commendation: "★",
    satisfactory: "✓",
    under_review: "~",
    inquiry: "✗",
  };
</script>

<span class="verdict mono {verdict}" class:small>{symbols[verdict]} {t(`verdict.${verdict}`)}</span>

<style>
  .verdict {
    display: inline-block;
    padding: 6px 14px;
    border: 1px solid currentColor;
    font-size: 20px;
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  .small {
    padding: 1px 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
  }
  .commendation {
    color: var(--civilian);
  }
  .satisfactory {
    color: var(--own);
  }
  .under_review {
    color: var(--unknown);
  }
  .inquiry {
    color: var(--enemy);
  }
</style>
