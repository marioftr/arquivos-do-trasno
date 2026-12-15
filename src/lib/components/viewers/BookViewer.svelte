<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { t } from "../../i18n";
  import { spans } from "../../bookText";
  import { actionFor } from "../../keymap";
  import Icon from "../Icon.svelte";
  import ZoomRuler from "../ui/ZoomRuler.svelte";

  /** Lector de libros (EPUB, FB2): ou todo seguido, como un PDF, ou páxina a páxina; con tamaño e tipo de letra. */
  export let file: FileEntry;

  type Mode = "scroll" | "pages";
  type Item = { i: number; ch: engine.BookChapter };
  const PREFS = "arquivos-do-trasno.libro";
  const ZMIN = 70;
  const ZMAX = 250;
  const clampSize = (v: number) => Math.max(ZMIN, Math.min(ZMAX, Math.round(v)));

  function savedPrefs(): { mode: Mode; size: number; font: "serif" | "sans" } {
    try {
      const p = JSON.parse(localStorage.getItem(PREFS) ?? "{}");
      return { mode: p.mode === "pages" ? "pages" : "scroll", size: clampSize(Number(p.size) || 100), font: p.font === "sans" ? "sans" : "serif" };
    } catch {
      return { mode: "scroll", size: 100, font: "serif" };
    }
  }
  const prefs = savedPrefs();
  let mode: Mode = prefs.mode;
  let size = prefs.size;
  let font: "serif" | "sans" = prefs.font;
  $: paged = mode === "pages";
  $: try {
    localStorage.setItem(PREFS, JSON.stringify({ mode, size, font }));
  } catch {
    // sen almacenamento: vale só mentres a app está aberta
  }

  let outline: engine.BookOutline | null = null;
  let items: Item[] = [];
  let index = 0;
  let cover = "";
  let err = "";
  let box: HTMLDivElement;
  let topEl: HTMLElement | undefined;
  let bottomEl: HTMLElement | undefined;
  let W = 0;
  let H = 0;
  let token = 0;
  let page = 0;
  let pages = 1;
  $: total = outline?.titles.length ?? 0;
  /** Cantos capítulos hai agora mesmo (`total` actualízase un chisco tarde dentro dunha función). */
  const count = () => outline?.titles.length ?? 0;

  $: load(file.path);
  async function load(path: string) {
    outline = null;
    items = [];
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

  /** Abre un capítulo (só el: no modo continuo vanse engadindo os veciños ao achegarse ás beiras). */
  async function open(i: number, atEnd = false) {
    if (!outline || i < 0 || i >= count()) return;
    const mine = ++token;
    try {
      const ch = await engine.bookChapter(file.path, i);
      if (mine !== token) return;
      items = [{ i, ch }];
      index = i;
      await tick();
      if (paged) {
        recount();
        show(atEnd ? pages - 1 : 0);
      } else {
        if (box) box.scrollTop = 0;
        watch();
      }
    } catch (e) {
      err = errText(e);
    }
  }

  /** No modo continuo, vai ao capítulo se xa está cargado; se non, ábreo. */
  function goChapter(i: number) {
    const at = !paged && box?.querySelector<HTMLElement>(`article[data-i="${i}"]`);
    if (at) {
      at.scrollIntoView({ block: "start" });
      index = i;
    } else void open(i);
  }

  // ---- modo continuo: os capítulos cárganse ao achegarse ás beiras
  let io: IntersectionObserver | null = null;
  let loadingMore = false;
  function watch() {
    io?.disconnect();
    io = null;
    if (paged || !box || !topEl || !bottomEl) return;
    io = new IntersectionObserver(
      (es) => {
        for (const e of es) if (e.isIntersecting) void more(e.target === bottomEl ? 1 : -1);
      },
      { root: box, rootMargin: "600px 0px" },
    );
    io.observe(topEl);
    io.observe(bottomEl);
  }
  $: if (box && !paged && topEl && bottomEl) watch();
  onDestroy(() => {
    io?.disconnect();
    cancelAnimationFrame(rl);
    cancelAnimationFrame(tracking);
  });

  async function more(dir: 1 | -1) {
    if (paged || loadingMore || !items.length) return;
    const n = (dir === 1 ? items[items.length - 1] : items[0]).i + dir;
    if (n < 0 || n >= count()) return;
    loadingMore = true;
    const mine = token;
    try {
      const ch = await engine.bookChapter(file.path, n);
      if (mine !== token) return;
      if (dir === 1) items = [...items, { i: n, ch }];
      else {
        const h = box.scrollHeight;
        const top = box.scrollTop;
        items = [{ i: n, ch }, ...items];
        await tick();
        box.scrollTop = top + (box.scrollHeight - h);
      }
    } catch (e) {
      err = errText(e);
    } finally {
      loadingMore = false;
    }
    await tick();
    if (mine === token) watch(); // volve mirar: se aínda queda sitio, segue cargando
  }

  let tracking = 0;
  function onScroll() {
    if (paged || tracking) return;
    tracking = requestAnimationFrame(() => {
      tracking = 0;
      if (!box) return;
      const r = box.getBoundingClientRect();
      const line = r.top + r.height * 0.3;
      let cur = items[0]?.i ?? 0;
      for (const a of box.querySelectorAll<HTMLElement>("article[data-i]")) if (a.getBoundingClientRect().top <= line) cur = Number(a.dataset.i);
      if (cur !== index) index = cur;
    });
  }

  // ---- modo páxinas: o capítulo repártese en columnas e cada páxina é unha columna
  $: pad = Math.max(28, Math.min((W - 220) / 2, (W - 672 * (size / 100)) / 2));
  function recount() {
    if (paged && box && W) pages = Math.max(1, Math.ceil((box.scrollWidth - 1) / W));
  }
  function show(n: number) {
    page = Math.max(0, Math.min(pages - 1, n));
    if (box) box.scrollLeft = page * W;
  }
  let rl = 0;
  /** Se cambia o ancho, o tamaño ou a letra, o texto repártese distinto: quédase pola mesma parte do capítulo. */
  $: if (paged && W && H) relayout(size, font);
  function relayout(..._deps: unknown[]) {
    cancelAnimationFrame(rl);
    rl = requestAnimationFrame(() => {
      const f = pages > 0 ? page / pages : 0;
      recount();
      show(Math.round(f * pages));
    });
  }

  function turn(d: 1 | -1) {
    if (paged) {
      const n = page + d;
      if (n >= 0 && n < pages) show(n);
      else void open(index + d, d < 0);
    } else box?.scrollBy({ top: d * box.clientHeight * 0.9, behavior: "smooth" });
  }
  $: atStart = index === 0 && (paged ? page === 0 : (box?.scrollTop ?? 0) < 4);
  $: atEnd = index >= total - 1 && paged && page >= pages - 1;

  async function setMode(m: Mode) {
    if (mode === m) return;
    mode = m;
    await tick();
    await open(index);
  }
  const setSize = (v: number) => (size = clampSize(v));

  let lastWheel = 0;
  function wheel(e: WheelEvent) {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      setSize(size + (e.deltaY < 0 ? 10 : -10));
      return;
    }
    if (!paged) return;
    e.preventDefault();
    const now = performance.now();
    const fresh = now - lastWheel > 140; // un xesto do touchpad dá moitos eventos: só conta un
    lastWheel = now;
    if (fresh && Math.abs(e.deltaY) > 2) turn(e.deltaY > 0 ? 1 : -1);
  }

  function key(e: KeyboardEvent) {
    if ((e.target as HTMLElement)?.closest?.("input, select, textarea, [contenteditable], [data-filelist]")) return;
    const id = actionFor(e, "pdf");
    if (id === "p.next") turn(1);
    else if (id === "p.prev") turn(-1);
    else if (id === "p.first") void open(0);
    else if (id === "p.last") void open(count() - 1, true);
    else if (id === "p.zoomIn") setSize(size + 10);
    else if (id === "p.zoomOut") setSize(size - 10);
    else if (id === "p.fitWidth") setSize(100);
    else return;
    e.preventDefault();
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
      <button class="ib" on:click={() => goChapter(index - 1)} disabled={index === 0} title={$t("Capítulo anterior")} aria-label={$t("Capítulo anterior")}><Icon name="back" size={16} /></button>
      <select value={index} on:change={(e) => goChapter(Number(e.currentTarget.value))} aria-label={$t("Capítulo")}>
        {#each outline.titles as title, i}<option value={i}>{i + 1}. {title}</option>{/each}
      </select>
      <button class="ib" on:click={() => goChapter(index + 1)} disabled={index >= total - 1} title={$t("Capítulo seguinte")} aria-label={$t("Capítulo seguinte")}><Icon name="arrow-right" size={16} /></button>
    </div>
    <div class="stage">
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="page scrollbar-thin"
        class:paged
        class:sans={font === "sans"}
        style={`--z:${size / 100}`}
        bind:this={box}
        bind:clientWidth={W}
        bind:clientHeight={H}
        tabindex="0"
        on:scroll={onScroll}
        on:wheel|nonpassive={wheel}
      >
        {#if !paged}<div class="sentinel" bind:this={topEl}></div>{/if}
        {#each items as it (it.i)}
          <article data-i={it.i} style={paged ? `margin:0 ${pad}px;column-width:${Math.max(120, W - 2 * pad)}px;column-gap:${2 * pad}px` : ""}>
            {#if it.i === 0 && (cover || outline.meta.title)}
              <header>
                {#if cover}<img src={cover} alt={$t("Portada")} />{/if}
                {#if outline.meta.title}<h1>{outline.meta.title}</h1>{/if}
                {#if outline.meta.author}<p class="by">{outline.meta.author}</p>{/if}
              </header>
            {/if}
            {#each it.ch.blocks as b}
              {#if b.kind === "heading"}
                <svelte:element this={"h" + Math.min(6, Math.max(2, b.level + 1))}>{#each spans(b.md) as s}{#if s.em}<em>{s.t}</em>{:else}{s.t}{/if}{/each}</svelte:element>
              {:else if b.kind === "rule"}
                <hr />
              {:else}
                <p class={b.kind}>{#each spans(b.md) as s}{#if s.strong && s.em}<strong><em>{s.t}</em></strong>{:else if s.strong}<strong>{s.t}</strong>{:else if s.em}<em>{s.t}</em>{:else}{s.t}{/if}{/each}</p>
              {/if}
            {/each}
          </article>
        {/each}
        {#if !paged}<div class="sentinel" bind:this={bottomEl}></div>{/if}
      </div>
      {#if paged}
        <button class="edge left" style={`width:${pad}px`} on:click={() => turn(-1)} disabled={atStart} aria-label={$t("Páxina anterior")}><Icon name="back" size={18} /></button>
        <button class="edge right" style={`width:${pad}px`} on:click={() => turn(1)} disabled={atEnd} aria-label={$t("Páxina seguinte")}><Icon name="arrow-right" size={18} /></button>
      {/if}
    </div>
    <div class="bar foot">
      <button class="btn" class:on={!paged} on:click={() => setMode("scroll")}>{$t("Continuo")}</button>
      <button class="btn" class:on={paged} on:click={() => setMode("pages")}>{$t("Páxinas")}</button>
      <select class="font" bind:value={font} aria-label={$t("Tipo de letra")}>
        <option value="serif">{$t("Con serifa")}</option>
        <option value="sans">{$t("Sen serifa")}</option>
      </select>
      <ZoomRuler value={size} min={ZMIN} max={ZMAX} ticks={[70, 100, 150, 200, 250]} labeled={[70, 100, 150, 200, 250]} label={$t("Tamaño do texto")} onChange={setSize} />
      <span class="muted pct">{size} %</span>
      {#if paged}
        <span class="pgbox">
          <button class="btn ghost icon" on:click={() => turn(-1)} disabled={atStart} aria-label={$t("Páxina anterior")} title={$t("Páxina anterior")}><Icon name="back" size={14} /></button>
          <input type="number" min="1" max={pages} value={page + 1} on:change={(e) => show(Number(e.currentTarget.value) - 1)} aria-label={$t("Páxina")} />
          <span class="muted">/ {pages}</span>
          <button class="btn ghost icon" on:click={() => turn(1)} disabled={atEnd} aria-label={$t("Páxina seguinte")} title={$t("Páxina seguinte")}><Icon name="arrow-right" size={14} /></button>
        </span>
      {/if}
    </div>
  {/if}
</div>

<style>
  .book { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .bar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--border); }
  .bar select:not(.font) { flex: 1; min-width: 0; }
  .bar.foot { border-bottom: none; border-top: 1px solid var(--border); padding: 0.5rem 0.9rem 0.5rem max(0.9rem, var(--dock-gap, 0px)); font-size: var(--fs-md); }
  .bar.foot > * { flex: none; }
  .btn.on { border-color: var(--accent-conversor); color: var(--accent-conversor); }
  .pct { min-width: 3.2rem; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .pgbox { display: flex; align-items: center; gap: 0.35rem; margin-left: auto; white-space: nowrap; }
  .pgbox input { width: 3.4rem; height: 26px; text-align: center; background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: 5px; font: inherit; font-size: var(--fs-sm); }
  .pgbox input:focus { outline: none; border-color: var(--accent); }
  .ib { display: grid; place-items: center; width: 2rem; height: 2rem; padding: 0; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .ib:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .ib:disabled { opacity: 0.35; }

  .stage { position: relative; flex: 1; min-height: 0; }
  .page { --ff: Georgia, "Times New Roman", serif; position: absolute; inset: 0; overflow-y: auto; overflow-anchor: none; outline: none; }
  .page.sans { --ff: system-ui, "Segoe UI", Roboto, sans-serif; }
  .page.paged { overflow: hidden; }
  .sentinel { height: 1px; }
  article { max-width: calc(42rem * var(--z, 1)); margin: 0 auto; padding: 1.6rem 1.4rem 3rem; font-family: var(--ff); font-size: calc(1.05rem * var(--z, 1)); line-height: 1.65; }
  article + article { border-top: 1px solid var(--border); margin-top: 1.5rem; padding-top: 2.5rem; }
  .page.paged article { max-width: none; box-sizing: border-box; height: 100%; padding: 1.6rem 0; column-fill: auto; }
  header { text-align: center; margin-bottom: 2rem; break-inside: avoid; }
  header img { max-width: 220px; max-height: 320px; object-fit: contain; }
  h1 { font-size: 1.7em; margin: 0.8rem 0 0.2rem; }
  article :global(h2), article :global(h3), article :global(h4), article :global(h5), article :global(h6) { break-after: avoid; }
  .by { margin: 0; color: var(--text-muted); }
  p { margin: 0 0 0.9em; white-space: pre-line; orphans: 2; widows: 2; }
  p.item { margin: 0 0 0.3em; padding-left: 1.2em; text-indent: -0.9em; }
  p.item::before { content: "• "; }
  p.quote { margin-left: 1.6rem; font-style: italic; color: var(--text-muted); }
  hr { border: none; border-top: 1px solid var(--border); margin: 1.6rem 25%; }

  /* Beiras para pasar de páxina: ocupan a marxe, sen tapar o texto. */
  .edge { position: absolute; top: 0; bottom: 0; display: grid; place-items: center; padding: 0; border: none; background: none; color: var(--text-muted); opacity: 0; cursor: pointer; transition: opacity 0.12s ease; }
  .edge.left { left: 0; }
  .edge.right { right: 0; }
  .edge:hover:not(:disabled), .edge:focus-visible { opacity: 1; background: color-mix(in srgb, var(--text) 6%, transparent); }
  .edge:disabled { cursor: default; }
  .msg, .warn { padding: 2rem; margin: 0; }
  .warn { color: var(--accent-pdf); }
</style>
