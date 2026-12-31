<script lang="ts">
  import { t, tr } from "../../i18n";
  import type { BatchItem } from "../../procs";

  /** Os ficheiros dun lote, un por liña: como van e que saíu de cada un. Vale para un lote en marcha (Procesos) e para o rematado (historial). */
  export let items: BatchItem[];

  $: done = items.filter((i) => i.state === "done").length;
  $: bad = items.filter((i) => i.state === "error").length;
  const stateText = (i: BatchItem) =>
    i.state === "waiting" ? tr("Agarda") : i.state === "cancelled" ? tr("Cancelado") : i.state === "error" ? tr("Erro") : i.state === "working" ? (i.progress ? `${Math.round(i.progress * 100)} %` : "…") : (i.text ?? tr("Feito"));
</script>

<div class="bi" data-testid="batch-items">
  <p class="sum muted">{tr("{n} de {m} {m:ficheiro|ficheiros}", { n: done, m: items.length })}{bad ? ` · ${tr("{n} con erro", { n: bad })}` : ""}</p>
  <ul class="scrollbar-thin">
    {#each items as i}
      <li class={i.state} title={i.state === "error" ? i.text : undefined}>
        <span class="n">{i.name}</span>
        <span class="s">{stateText(i)}</span>
        {#if i.state === "error" && i.text}<span class="e">{i.text}</span>{/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .bi { display: flex; flex-direction: column; gap: 0.25rem; padding: 0.3rem 0.9rem 0.6rem; }
  .sum { margin: 0; font-size: var(--fs-xs); }
  ul { list-style: none; margin: 0; padding: 0; max-height: 14rem; overflow-y: auto; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 0.8rem; align-items: baseline; padding: 0.2rem 0; font-size: var(--fs-sm); border-top: 1px solid var(--border); }
  li:first-child { border-top: none; }
  .n { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .s { text-align: right; font-variant-numeric: tabular-nums; color: var(--text-muted); white-space: nowrap; }
  .waiting .n, .cancelled .n { color: var(--text-muted); }
  .done .s { color: var(--text); }
  .error .s { color: var(--accent-video); }
  .e { grid-column: 1 / -1; font-size: var(--fs-xs); color: var(--text-muted); overflow-wrap: anywhere; user-select: text; }
</style>
