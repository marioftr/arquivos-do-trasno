<script lang="ts">
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { t } from "../../i18n";
  import Icon from "../Icon.svelte";

  /** Lector de cómics (CBZ): unha páxina cada vez, axustada á xanela. */
  export let file: FileEntry;

  let total = 0;
  let index = 0;
  let src = "";
  let err = "";
  let token = 0;

  $: init(file.path);
  async function init(path: string) {
    total = 0;
    src = "";
    err = "";
    index = 0;
    try {
      const names = await engine.comicPages(path);
      if (path !== file.path) return;
      total = names.length;
      await show(0);
    } catch (e) {
      err = errText(e);
    }
  }

  async function show(i: number) {
    if (i < 0 || i >= total) return;
    const mine = ++token;
    try {
      const u = await viewUrl(await engine.comicPage(file.path, i));
      if (mine !== token) return;
      src = u;
      index = i;
      // A seguinte vai preparándose para que o cambio sexa inmediato.
      if (i + 1 < total) engine.comicPage(file.path, i + 1).then((p) => viewUrl(p)).catch(() => {});
    } catch (e) {
      err = errText(e);
    }
  }

  function key(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement)?.tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (e.key === "ArrowRight") show(index + 1);
    else if (e.key === "ArrowLeft") show(index - 1);
    else if (e.key === "Home") show(0);
    else if (e.key === "End") show(total - 1);
  }
</script>

<svelte:window on:keydown={key} />

<div class="comic">
  {#if err}
    <p class="warn" role="alert">{err}</p>
  {:else if !total}
    <p class="muted msg">{$t("Abrindo o cómic…")}</p>
  {:else}
    <div class="stage">
      {#if src}<img {src} alt={$t("Páxina {n}", { n: index + 1 })} />{/if}
    </div>
    <div class="bar">
      <button class="ib" on:click={() => show(index - 1)} disabled={index === 0} title={$t("Páxina anterior")} aria-label={$t("Páxina anterior")}><Icon name="up" size={16} /></button>
      <span class="n">{index + 1} / {total}</span>
      <button class="ib" on:click={() => show(index + 1)} disabled={index >= total - 1} title={$t("Páxina seguinte")} aria-label={$t("Páxina seguinte")}><Icon name="down" size={16} /></button>
    </div>
  {/if}
</div>

<style>
  .comic { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .stage { flex: 1; min-height: 0; display: grid; place-items: center; overflow: hidden; background: var(--bg-rail); }
  .stage img { max-width: 100%; max-height: 100%; object-fit: contain; }
  .bar { flex: none; display: flex; align-items: center; justify-content: center; gap: 0.6rem; padding: 0.35rem; border-top: 1px solid var(--border); }
  .n { min-width: 5rem; text-align: center; font-variant-numeric: tabular-nums; color: var(--text-muted); }
  .ib { display: grid; place-items: center; width: 2rem; height: 2rem; padding: 0; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .ib:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .ib:disabled { opacity: 0.35; }
  .msg, .warn { padding: 2rem; margin: 0; }
  .warn { color: var(--accent-pdf); }
</style>
