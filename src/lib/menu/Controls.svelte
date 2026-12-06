<script lang="ts">
  // Keys and mouse, for the controls screen and the help overlay (F1).
  import { t, type TextKey } from "../i18n";

  const rows: [string, TextKey][] = [
    ["Space", "controls.pause"],
    ["+ / −", "controls.speed"],
    ["1 – 9", "controls.unit"],
    ["M", "controls.sound"],
    ["Esc", "controls.menu"],
    ["F1 / ?", "controls.help"],
    ["Enter", "controls.continue"],
    ["Click", "controls.click"],
    ["Shift + Click", "controls.shift_click"],
  ];
</script>

<table>
  <tbody>
    {#each rows as [key, text] (key)}
      <tr>
        <td class="key mono"><kbd>{key}</kbd></td>
        <td>{t(text)}</td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    border-collapse: collapse;
    font-size: 14px;
  }
  td {
    padding: 7px 14px 7px 0;
    border-bottom: 1px solid var(--line);
  }
  .key {
    white-space: nowrap;
  }
  kbd {
    display: inline-block;
    min-width: 2.2em;
    padding: 2px 8px;
    border: 1px solid var(--line);
    border-bottom-width: 2px;
    border-radius: 3px;
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: 12px;
    text-align: center;
  }
</style>
