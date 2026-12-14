<script lang="ts">
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { t } from "../../i18n";
  import { spans } from "../../bookText";
  import Icon from "../Icon.svelte";

  /** Lector de libros (EPUB, FB2): un capítulo cada vez, só texto. */
  export let file: FileEntry;

  let outline: engine.BookOutline | null = null;
  let chapter: engine.BookChapter | null = null;
  let index = 0;
  let cover = "";
  let err = "";
  let box: HTMLDivElement;
  let token = 0;

  $: load(file.path);
  async function load(path: string) {
    outline = null;
    chapter = null;
    err = "";
    cover = "";
    index = 0;
    try {
      const o = await engine.bookOutline(path);
      if (path !== file.path) return;
      outline = o;
      if (o.has_cover) engine.bookCover(path).then(async (c) => c && path === file.path && (cover = await viewUrl(c))).catch(() => {});
      await open(0);
    } catch (e) {
      err = errText(e);
    }
  }

  async function open(i: number) {
    if (!outline || i < 0 || i >= outline.titles.length) return;
    const mine = ++token;
    try {
      const c = await engine.bookChapter(file.path, i);
      if (mine !== token) return;
      chapter = c;
      index = i;
      box?.scrollTo({ top: 0 });
    } catch (e) {
      err = errText(e);
    }
  }

  function key(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement)?.tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (e.key === "ArrowRight") open(index + 1);
    else if (e.key === "ArrowLeft") open(index - 1);
  }
</script>

<svelte:window on:keydown={key} />

<div class="book">
  {#if err}
    <p class="warn" role="alert">{err}</p>
  {:else if !outline}
    <p class="muted msg">{$t("Abrindo o libro…")}</p>
  {:else}
    <div class="bar">
      <button class="ib" on:click={() => open(index - 1)} disabled={index === 0} title={$t("Capítulo anterior")} aria-label={$t("Capítulo anterior")}><Icon name="up" size={16} /></button>
      <select value={index} on:change={(e) => open(Number(e.currentTarget.value))} aria-label={$t("Capítulo")}>
        {#each outline.titles as title, i}<option value={i}>{i + 1}. {title}</option>{/each}
      </select>
      <button class="ib" on:click={() => open(index + 1)} disabled={index >= outline.titles.length - 1} title={$t("Capítulo seguinte")} aria-label={$t("Capítulo seguinte")}><Icon name="down" size={16} /></button>
    </div>
    <div class="page scrollbar-thin" bind:this={box}>
      <article>
        {#if index === 0 && (cover || outline.meta.title)}
          <header>
            {#if cover}<img src={cover} alt={$t("Portada")} />{/if}
            {#if outline.meta.title}<h1>{outline.meta.title}</h1>{/if}
            {#if outline.meta.author}<p class="by">{outline.meta.author}</p>{/if}
          </header>
        {/if}
        {#if chapter}
          {#each chapter.blocks as b}
            {#if b.kind === "heading"}
              <svelte:element this={"h" + Math.min(6, Math.max(2, b.level + 1))}>{#each spans(b.md) as s}{#if s.em}<em>{s.t}</em>{:else}{s.t}{/if}{/each}</svelte:element>
            {:else if b.kind === "rule"}
              <hr />
            {:else}
              <p class={b.kind}>{#each spans(b.md) as s}{#if s.strong && s.em}<strong><em>{s.t}</em></strong>{:else if s.strong}<strong>{s.t}</strong>{:else if s.em}<em>{s.t}</em>{:else}{s.t}{/if}{/each}</p>
            {/if}
          {/each}
        {/if}
      </article>
    </div>
  {/if}
</div>

<style>
  .book { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .bar { flex: none; display: flex; align-items: center; gap: 0.4rem; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--border); }
  .bar select { flex: 1; min-width: 0; }
  .ib { display: grid; place-items: center; width: 2rem; height: 2rem; padding: 0; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .ib:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .ib:disabled { opacity: 0.35; }
  .page { flex: 1; min-height: 0; overflow-y: auto; }
  article { max-width: 42rem; margin: 0 auto; padding: 1.6rem 1.4rem 3rem; font-family: Georgia, "Times New Roman", serif; font-size: 1.05rem; line-height: 1.65; }
  header { text-align: center; margin-bottom: 2rem; }
  header img { max-width: 220px; max-height: 320px; object-fit: contain; }
  h1 { font-size: 1.7rem; margin: 0.8rem 0 0.2rem; }
  .by { margin: 0; color: var(--text-muted); }
  p { margin: 0 0 0.9em; white-space: pre-line; }
  p.item { margin: 0 0 0.3em; padding-left: 1.2em; text-indent: -0.9em; }
  p.item::before { content: "• "; }
  p.quote { margin-left: 1.6rem; font-style: italic; color: var(--text-muted); }
  hr { border: none; border-top: 1px solid var(--border); margin: 1.6rem 25%; }
  .msg, .warn { padding: 2rem; margin: 0; }
  .warn { color: var(--accent-pdf); }
</style>
