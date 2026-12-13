<script lang="ts">
  // Status is always shown with a symbol and a colour (DESIGN.md).
  import { t } from "../i18n";
  import type { ReportedStatus } from "../types";

  let { status }: { status: ReportedStatus } = $props();

  const symbols: Record<ReportedStatus, string> = {
    moving: "▶",
    halted: "■",
    route_complete: "✓",
    securing: "⊕",
    subduing: "⊗",
    returning: "↩",
    grounded: "▽",
    observing: "◉",
  };
</script>

<span class="badge {status}"><span aria-hidden="true">{symbols[status]}</span> {t(`status.${status}`)}</span>

<style>
  .badge {
    font-size: 12px;
  }
  .moving,
  .observing {
    color: var(--own);
  }
  .halted,
  .returning,
  .securing,
  .subduing {
    color: var(--unknown);
  }
  .route_complete {
    color: var(--civilian);
  }
  .grounded {
    color: var(--text-dim);
  }
</style>
