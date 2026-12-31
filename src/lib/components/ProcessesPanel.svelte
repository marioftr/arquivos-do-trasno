<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { t } from "../i18n";
  import { actions, sessionStart } from "../agent";
  export let part: "running" | "history" = "running";
  import { procs, refreshProcs, requestCancel, clearFinished, type Proc } from "../procs";
  import { cancelJob } from "../engine";
  import { queue, dequeue, moveQueued, retryable, retry, forgetRetry } from "../job";
  import Icon from "./Icon.svelte";
  import ActionList from "./ui/ActionList.svelte";
  import JobBar from "./ui/JobBar.svelte";
  import BatchItems from "./ui/BatchItems.svelte";
  import { pausedId } from "../jobui";

  let timer: ReturnType<typeof setInterval>;
  onMount(() => {
    refreshProcs();
    timer = setInterval(refreshProcs, 1000);
  });
  onDestroy(() => clearInterval(timer));

  $: running = $procs.filter((p) => p.state === "running");
  /** Os lotes abertos para ver cada ficheiro. */
  let open = new Set<string>();
  function flip(id: string) {
    if (open.has(id)) open.delete(id);
    else open.add(id);
    open = new Set(open);
  }
  $: histCount = $actions.length + $procs.filter((p) => p.state !== "running" && p.state !== "queued" && !(p.source === "app" && p.started >= sessionStart)).length;
  /** Baleira a lista e o historial gardado. Os ficheiros que deixaron os procesos non se tocan. */
  function clearHistory() {
    actions.set([]);
    clearFinished();
  }

  async function cancel(p: Proc) {
    pausedId.set(null);
    // Os da aplicación principal paranse aquí mesmo; os das xanelas rápidas pídeselles que se cancelen (borran só o incompleto).
    if (p.source === "app") await cancelJob().catch(() => false);
    else await requestCancel(p.id).catch(() => {});
    refreshProcs();
  }

  const length = (p: Proc) => {
    const s = Math.max(0, Math.round(((p.ended ?? Date.now()) - p.started) / 1000));
    return s >= 60 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${s} s`;
  };
</script>

{#if part === "running"}
  <section>
    <h3>{$t("En marcha")}<span class="muted cnt">&nbsp;·&nbsp;{running.length}</span></h3>
    {#if !running.length}
      <p class="muted note">{$t("Non hai ningún proceso en marcha. Descanso.")}</p>
    {/if}
    {#each running as p (p.id)}
      <div class="one">
        <JobBar proc={p} pct={p.progress} large onCancel={cancel} />
        {#if p.items?.length}
          <button class="more" on:click={() => flip(p.id)} aria-expanded={open.has(p.id)} data-testid="batch-toggle">
            <Icon name={open.has(p.id) ? "chevron-down" : "chevron-right"} size={14} />
            {open.has(p.id) ? $t("Agochar os ficheiros") : $t("Ver cada ficheiro")}
          </button>
          {#if open.has(p.id)}<div class="items"><BatchItems items={p.items} /></div>{/if}
        {/if}
      </div>
    {/each}
  </section>

  {#if $queue.length}
    <section>
      <h3>{$t("Na cola")}<span class="muted cnt">&nbsp;·&nbsp;{$queue.length}</span></h3>
      {#each $queue as q, i (q.id)}
        <div class="qrow">
          <span class="qn muted">{i + 1}</span>
          <span class="qt" title={q.title}>{q.title}<span class="muted qs">{q.subtitle}</span></span>
          <button class="ib" on:click={() => moveQueued(q.id, -1)} disabled={i === 0} title={$t("Adiantar")} aria-label={$t("Adiantar")}><Icon name="up" size={15} /></button>
          <button class="ib" on:click={() => moveQueued(q.id, 1)} disabled={i === $queue.length - 1} title={$t("Atrasar")} aria-label={$t("Atrasar")}><Icon name="down" size={15} /></button>
          <button class="ib" on:click={() => dequeue(q.id)} title={$t("Quitar da cola")} aria-label={$t("Quitar da cola")}><Icon name="close" size={15} /></button>
        </div>
      {/each}
    </section>
  {/if}

  {#if $retryable.length}
    <section>
      <h3>{$t("Para reintentar")}<span class="muted cnt">&nbsp;·&nbsp;{$retryable.length}</span></h3>
      {#each $retryable as r (r.id)}
        <div class="qrow">
          <span class="qt" title={r.title}>{r.title}<span class="muted qs">{r.state === "error" ? $t("Con erro") : $t("Cancelado")}</span></span>
          <button class="btn" on:click={() => retry(r.id)}><Icon name="redo" size={14} /> {$t("Reintentar")}</button>
          <button class="ib" on:click={() => forgetRetry(r.id)} title={$t("Descartar")} aria-label={$t("Descartar")}><Icon name="close" size={15} /></button>
        </div>
      {/each}
    </section>
  {/if}

{:else}
  <section>
    <div class="hh">
      <h3>{$t("Historial")}<span class="muted cnt">&nbsp;·&nbsp;{histCount}</span></h3>
      {#if histCount}<button class="btn ghost" on:click={clearHistory}>{$t("Borrar historial")}</button>{/if}
    </div>
    <div class="alist"><ActionList newestFirst /></div>
  </section>
{/if}

<style>
  .alist { border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); padding: 0.3rem 0; }
  section { display: flex; flex-direction: column; gap: 0.5rem; }
  h3 { margin: 0; font-size: var(--fs-md); font-weight: var(--fw-strong); }
  .cnt { font-weight: var(--fw-medium); }
  .hh { display: flex; align-items: center; justify-content: space-between; }
  .note { margin: 0; font-size: var(--fs-sm); }
  .one { display: flex; flex-direction: column; gap: 0.25rem; }
  .more { align-self: flex-start; display: inline-flex; align-items: center; gap: 0.3rem; padding: 0.15rem 0.3rem; background: none; border: none; color: var(--text-muted); font-size: var(--fs-sm); }
  .more:hover { color: var(--text); }
  .items { border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); }
  .qrow { display: flex; align-items: center; gap: 0.4rem; min-height: 44px; padding: 0 0.4rem 0 0.7rem; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); }
  .qn { width: 1.2rem; font-variant-numeric: tabular-nums; }
  .qt { flex: 1; min-width: 0; display: flex; flex-direction: column; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: var(--fw-medium); }
  .qs { font-size: var(--fs-xs); font-weight: normal; }
  .ib { display: grid; place-items: center; width: 32px; height: 32px; padding: 0; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .ib:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .ib:disabled { opacity: 0.35; }
</style>
