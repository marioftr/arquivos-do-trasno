<script lang="ts">
  import { join } from "@tauri-apps/api/path";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { fileNameOf, formatBytes, TRASNO, fallo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createJob } from "../../job";
  import { askDir } from "./shared";
  import JobStatus from "../ui/JobStatus.svelte";
  import PanelInfo from "../ui/PanelInfo.svelte";

  /** Saca a portada, as imaxes que se elixan dun libro (EPUB) ou as páxinas dun cómic (CBZ) a ficheiros. */
  export let file: FileEntry;
  export let mode: "cover" | "images";

  type Item = { key: string | number; label: string; bytes?: number };

  const job = createJob();
  const busy = job.busy;
  $: comic = file.ext === "cbz";
  $: picker = comic || mode === "images";
  $: stem = file.name.replace(/\.[^.]+$/, "");

  let list: Item[] = [];
  let picked = new Set<string | number>();
  let thumbs: Record<string, string> = {};
  let loadErr = "";
  let loading = false;
  let cover = "";

  // No modo «Portada» vese a portada antes de sacala.
  $: showCover(file.path, !picker);
  async function showCover(path: string, on: boolean) {
    cover = "";
    if (!on) return;
    try {
      const p = await engine.bookCover(path);
      if (p && path === file.path) cover = await viewUrl(p);
    } catch {
      // sen portada: o botón di o motivo
    }
  }

  $: load(file.path, picker);
  async function load(path: string, on: boolean) {
    list = [];
    picked = new Set();
    thumbs = {};
    loadErr = "";
    if (!on) return;
    loading = true;
    try {
      const items: Item[] = comic
        ? (await engine.comicPages(path)).map((_, i) => ({ key: i, label: tr("Páxina {n}", { n: i + 1 }) }))
        : (await engine.bookImages(path)).map((i) => ({ key: i.name, label: i.cover ? tr("Portada") : fileNameOf(i.name), bytes: i.bytes }));
      if (path !== file.path) return;
      list = items;
      picked = new Set(items.map((i) => i.key));
    } catch (e) {
      if (path === file.path) loadErr = errText(e);
    } finally {
      if (path === file.path) loading = false;
    }
  }

  // Só se piden as miniaturas que se ven.
  let io: IntersectionObserver | null = null;
  function seen(node: HTMLElement, key: string | number) {
    if (!io) {
      io = new IntersectionObserver(
        (entries) => {
          for (const e of entries) {
            if (!e.isIntersecting) continue;
            io?.unobserve(e.target);
            const k = (e.target as HTMLElement).dataset.key ?? "";
            void thumb(file.path, comic ? Number(k) : k);
          }
        },
        { rootMargin: "200px" },
      );
    }
    node.dataset.key = String(key);
    io.observe(node);
    return { destroy: () => io?.unobserve(node) };
  }
  async function thumb(path: string, key: string | number) {
    let url = "";
    try {
      const p = typeof key === "number" ? await engine.comicThumb(path, key) : await engine.bookImageThumb(path, key);
      url = await viewUrl(p);
    } catch {
      // sen miniatura: a ficha segue valendo
    }
    if (path === file.path) thumbs = { ...thumbs, [String(key)]: url };
  }

  function toggle(key: string | number) {
    const s = new Set(picked);
    if (!s.delete(key)) s.add(key);
    picked = s;
  }
  const all = () => (picked = new Set(list.map((i) => i.key)));
  const none = () => (picked = new Set());

  async function run() {
    try {
      const dir = await askDir(file.path);
      if (!dir) return;
      await job.run(TRASNO.traballando, fallo("convertendo"), async () => {
        const chosen = list.filter((i) => picked.has(i.key)).map((i) => i.key);
        if (comic) {
          const folder = await join(dir, `${stem}-${tr("paxinas")}`);
          const done = await engine.comicExtractSelected(file.path, folder, (chosen as number[]).sort((a, b) => a - b));
          return tr("Feito! Gardei {n} {n:páxina|páxinas} en {dir}.", { n: done.length, dir: fileNameOf(folder) });
        }
        if (!picker) {
          const done = await engine.bookExtractImages(file.path, dir, true);
          return tr("Feito! Gardei a portada: {name}.", { name: fileNameOf(done[0]) });
        }
        const folder = await join(dir, `${stem}-${tr("imaxes")}`);
        const done = await engine.bookExtractSelected(file.path, folder, chosen as string[]);
        return tr("Feito! Gardei {n} {n:imaxe|imaxes} en {dir}.", { n: done.length, dir: fileNameOf(folder) });
      });
    } catch (e) {
      job.say(false, `${fallo("convertendo")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  {#if picker}
    <div class="group">
      <PanelInfo text={comic ? $t("As páxinas escóllense nas miniaturas.") : $t("As imaxes escóllense nas miniaturas.")} />
      {#if loadErr}
        <p class="muted" role="alert">{loadErr}</p>
      {:else if loading}
        <p class="muted">{$t("Buscando…")}</p>
      {:else}
        <div class="pair">
          <button class="btn" on:click={all} disabled={picked.size === list.length}>{$t("Todas")}</button>
          <button class="btn" on:click={none} disabled={!picked.size}>{$t("Ningunha")}</button>
        </div>
        <div class="grid scrollbar-thin">
          {#each list as it (it.key)}
            <button class="tile" class:on={picked.has(it.key)} on:click={() => toggle(it.key)} aria-pressed={picked.has(it.key)} use:seen={it.key}>
              <span class="thumb">{#if thumbs[String(it.key)]}<img src={thumbs[String(it.key)]} alt="" draggable="false" on:dragstart|preventDefault />{/if}</span>
              <span class="num">{it.label}</span>
              {#if it.bytes}<small>{formatBytes(it.bytes)}</small>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
    <button class="btn primary block" on:click={run} disabled={$busy || !picked.size}>
      {comic ? $t("Sacar {n} {n:páxina|páxinas}", { n: picked.size }) : $t("Sacar {n} {n:imaxe|imaxes}", { n: picked.size })}
    </button>
  {:else}
    {#if cover}<img class="cover" src={cover} alt={$t("Portada")} />{/if}
    <button class="btn primary block" on:click={run} disabled={$busy}>{$t("Sacar a portada")}</button>
  {/if}
  <JobStatus {job} />
</div>

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(78px, 1fr)); gap: 0.5rem; max-height: 22rem; overflow-y: auto; padding: 2px; }
  .tile { display: flex; flex-direction: column; align-items: center; gap: 0.2rem; padding: 0.35rem; min-width: 0; border: 2px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-input); color: var(--text-muted); cursor: pointer; }
  .tile:hover { border-color: var(--border-strong); }
  .tile.on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 16%, var(--bg-input)); color: var(--text); font-weight: var(--fw-strong); }
  .thumb { width: 100%; height: 84px; display: flex; align-items: center; justify-content: center; overflow: hidden; }
  .thumb img { max-width: 100%; max-height: 100%; background: #fff; user-select: none; -webkit-user-drag: none; pointer-events: none; }
  .tile:not(.on) .thumb img { opacity: 0.75; }
  .num { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--fs-xs); }
  .cover { align-self: center; max-width: 100%; max-height: 14rem; object-fit: contain; border-radius: var(--radius-sm); }
  small { font-size: var(--fs-xs); font-weight: var(--fw-normal, 400); color: var(--text-faint); }
</style>
