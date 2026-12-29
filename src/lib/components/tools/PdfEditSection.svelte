<script lang="ts">
  import { onDestroy } from "svelte";
  import type * as pdfjs from "pdfjs-dist";
  import { claim } from "../../claim";
  import * as engine from "../../engine";
  import { errText, isCancelled } from "../../errors";
  import { pdfOverlay, jumpToPdfPage, type EditPreview, type FileEntry, type RedactBox } from "../../files";
  import { fontCss, loadFonts, resolveFont, sysFonts, systemFamilies } from "../../fonts";
  import { fallo, fileNameOf, listo, TRASNO } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createJob } from "../../job";
  import { guessFont, fontNameOf, layout, pickAt, pickIn, sampleColors, type Align, type Pick } from "../../pdfEdit";
  import { openPdf, readPages, type PageText } from "../../pdfText";
  import { toast } from "../../toasts";
  import { jump } from "../../settings";
  import { rgbOf, type Bg } from "../../transparency";
  import { askOutput } from "./shared";
  import Icon from "../Icon.svelte";
  import BackgroundPicker from "../ui/BackgroundPicker.svelte";
  import ColorField from "../ui/ColorField.svelte";
  import FontPicker from "../ui/FontPicker.svelte";
  import JobStatus from "../ui/JobStatus.svelte";
  import NumberField from "../ui/NumberField.svelte";
  import PanelInfo from "../ui/PanelInfo.svelte";
  import Segmented from "../ui/Segmented.svelte";

  /** Editar o texto dun PDF de verdade: un clic nun texto (ou unha zona arrastrada) e o texto cámbiase dentro do propio PDF, coa
   *  letra, o tamaño e a cor do orixinal. Só onde non hai texto (unha dixitalización) vai por riba. O motor (`pdfEditProbe`) di
   *  en cada momento que letra usaría e se a páxina o permite. */
  export let file: FileEntry;

  interface Item {
    id: number;
    page: number;
    /** Tamaño da páxina vista, en puntos. */
    pw: number;
    ph: number;
    /** Zona en % da páxina. */
    x: number;
    y: number;
    w: number;
    h: number;
    text: string;
    family: string;
    bold: boolean;
    italic: boolean;
    size: number;
    color: string;
    bg: Bg | "transparent";
    bgColor: string;
    align: Align;
    leading: number;
    /** «pdf»: a letra do texto antigo; «own»: a que se escolla aquí. */
    fontMode: "pdf" | "own";
    /** Tamaño e cor co que se creou: se non se tocan, o texto novo leva os do PDF. */
    size0: number;
    color0: string;
    probe: engine.EditProbe | null;
    /** A edición coa que se fixo `probe`: se xa non coincide co que hai agora, a proba está vella. */
    probeKey: string;
  }

  loadFonts();
  const job = createJob();
  const busy = job.busy;
  let items: Item[] = [];
  let selected: number | null = null;
  let nextId = 1;
  let doc: pdfjs.PDFDocumentProxy | null = null;
  const texts = new Map<number, PageText>();
  let disposed = false;

  async function ensureDoc() {
    if (!doc) doc = await openPdf(file.path);
    return doc;
  }
  async function pageText(n: number): Promise<PageText> {
    let p = texts.get(n);
    if (!p) {
      p = (await readPages(await ensureDoc(), [n]))[0];
      texts.set(n, p);
    }
    return p;
  }

  const hexOf = (bg: Bg | "transparent", color: string) => {
    if (bg === "transparent") return null;
    const [r, g, b] = rgbOf(bg, color);
    return `#${[r, g, b].map((n) => n.toString(16).padStart(2, "0")).join("")}`;
  };
  const zonePt = (it: Item) => ({ x: (it.x / 100) * it.pw, y: (it.y / 100) * it.ph, w: (it.w / 100) * it.pw, h: (it.h / 100) * it.ph });
  const spec = (it: Item) => ({ family: it.family, bold: it.bold, italic: it.italic });

  const fresh = (it: Item) => it.probe !== null && it.probeKey === keyOf(it);

  /** Cousas que impiden gardar unha edición. */
  function problems(it: Item): string[] {
    const out: string[] = [];
    const p = fresh(it) ? it.probe : null;
    if (p?.bad) out.push(tr("A letra non pode escribir: {chars}", { chars: [...p.bad].slice(0, 8).join(" ") }));
    if (p && !p.inplace && it.bg === "transparent" && !p.cleanable) out.push(tr("Neste PDF o texto antigo só se pode tapar: escolle un fondo."));
    if (p && !p.inplace && it.bg === "transparent" && p.image) out.push(tr("A zona toca unha imaxe: escolle un fondo."));
    return out;
  }

  // ---------------------------------------------------------------- visor
  function previewOf(it: Item): EditPreview {
    const lines = it.text.split("\n");
    const lay = layout(zonePt(it), lines.length, it.size, it.leading, it.align);
    return {
      removed: it.probe?.removed ?? [],
      // O fondo só tapa a vista previa (co texto antigo debaixo); no ficheiro non se pinta onde o texto se cambia no sitio.
      bg: hexOf(it.bg, it.bgColor),
      color: it.color,
      lines,
      font: fontCss(spec(it)),
      size: it.size,
      leading: lay.lead,
      x: (lay.x / it.pw) * 100,
      baseline: (lay.baseline / it.ph) * 100,
      anchor: it.align === "center" ? "middle" : it.align === "right" ? "end" : "start",
    };
  }
  $: boxes = items.map((it): RedactBox => ({ id: it.id, page: it.page, x: it.x, y: it.y, w: it.w, h: it.h, edit: previewOf(it) }));

  const own = claim("pdfOverlay");
  $: pdfOverlay.set({ redact: { boxes, onAdd: draw, onRemove: remove, onChange: move, selected, onPick: pick, onSelect: (id) => (selected = id) } });
  onDestroy(() => {
    disposed = true;
    clearTimeout(probeTimer);
    job.clear();
    void doc?.destroy();
    own.release(() => pdfOverlay.set(null));
  });

  // ---------------------------------------------------------------- crear
  /** Pasa o que se escolleu na páxina a unha edición, co aspecto do texto de verdade (letra, tamaño, cores). */
  async function create(page: number, pw: number, ph: number, hit: Pick | null, zone: { x: number; y: number; w: number; h: number }) {
    const d = await ensureDoc();
    const pg = await d.getPage(page);
    const z = hit ? { x: hit.x, y: hit.y, w: hit.w, h: hit.h } : zone;
    const name = await fontNameOf(pg, hit?.font);
    const g = guessFont(name, undefined, systemFamilies($sysFonts));
    const col = await sampleColors(pg, z).catch(() => ({ bg: "#ffffff", fg: "#000000" }));
    pg.cleanup();
    if (disposed) return;
    const size = hit ? Math.round(hit.size * 10) / 10 : Math.max(6, Math.min(72, Math.round(z.h / 1.25)));
    const white = col.bg.toLowerCase() === "#ffffff";
    const it: Item = {
      id: nextId++,
      page,
      pw,
      ph,
      x: (z.x / pw) * 100,
      y: (z.y / ph) * 100,
      w: (z.w / pw) * 100,
      h: (z.h / ph) * 100,
      text: hit?.text ?? "",
      ...g,
      size,
      color: col.fg,
      bg: white ? "white" : "color",
      bgColor: col.bg,
      align: "left",
      leading: hit?.leading ?? 0,
      fontMode: "pdf",
      size0: size,
      color0: col.fg,
      probe: null,
      probeKey: "",
    };
    items = [...items, it];
    selected = it.id;
  }

  async function pageSize(n: number) {
    const pg = await (await ensureDoc()).getPage(n);
    const vp = pg.getViewport({ scale: 1 });
    pg.cleanup();
    return { pw: vp.width, ph: vp.height };
  }

  async function pick(page: number, xp: number, yp: number) {
    try {
      const { pw, ph } = await pageSize(page);
      const hit = pickAt(await pageText(page), (xp / 100) * pw, (yp / 100) * ph);
      if (!hit) return toast(tr("Aí non hai texto que editar. Para engadir texto novo, usa Marcas › Texto."), { kind: "warn", action: { label: tr("Ir a Texto"), run: () => jump.set({ tab: "marks", mode: "text" }) } });
      // Se xa hai unha edición exactamente aí, escóllese en vez de repetila.
      const same = items.find((i) => i.page === page && Math.abs(i.x - (hit.x / pw) * 100) < 0.2 && Math.abs(i.y - (hit.y / ph) * 100) < 0.2);
      if (same) return (selected = same.id);
      await create(page, pw, ph, hit, hit);
    } catch (e) {
      toast(`${tr("Non puiden ler o texto desa páxina.")} ${errText(e)}`, { kind: "warn" });
    }
  }

  async function draw(page: number, x: number, y: number, w: number, h: number) {
    try {
      const { pw, ph } = await pageSize(page);
      const zone = { x: (x / 100) * pw, y: (y / 100) * ph, w: (w / 100) * pw, h: (h / 100) * ph };
      const hit = pickIn(await pageText(page), zone);
      await create(page, pw, ph, hit, zone);
    } catch (e) {
      toast(`${tr("Non puiden ler o texto desa páxina.")} ${errText(e)}`, { kind: "warn" });
    }
  }

  function remove(id: number) {
    items = items.filter((i) => i.id !== id);
    if (selected === id) selected = null;
  }
  function move(id: number, r: { x: number; y: number; w: number; h: number }) {
    items = items.map((i) => (i.id === id ? { ...i, ...r, probe: null } : i));
    selected = id;
  }

  // ---------------------------------------------------------------- o que faría o motor
  /** A edición tal como se lle manda ao motor (para o ensaio e para gardar). */
  function toEdit(it: Item): engine.PdfTextEdit {
    const lay = layout(zonePt(it), it.text.split("\n").length, it.size, it.leading, it.align);
    return {
      page: it.page,
      x: it.x,
      y: it.y,
      w: it.w,
      h: it.h,
      text: it.text,
      textX: (lay.x / it.pw) * 100,
      baseline: (lay.baseline / it.ph) * 100,
      size: it.size,
      leading: lay.lead,
      color: it.color,
      bg: hexOf(it.bg, it.bgColor),
      font: resolveFont(spec(it)),
      align: it.align,
      customFont: it.fontMode === "own",
      customSize: Math.abs(it.size - it.size0) > 0.05,
      customColor: it.color.toLowerCase() !== it.color0.toLowerCase(),
    };
  }
  /** O que cambia o que o motor responde (o fondo non). */
  function keyOf(it: Item): string {
    const { bg: _bg, ...e } = toEdit(it);
    return JSON.stringify(e);
  }

  let probeTimer: ReturnType<typeof setTimeout> | undefined;
  let probeRun = 0;
  // Cada vez que algo cambia (zona, texto, letra, tamaño, cor, aliñado) o motor volve ensaiar.
  $: if (items) scheduleProbe();
  function scheduleProbe() {
    if (!items.some((i) => i.probeKey !== keyOf(i))) return;
    clearTimeout(probeTimer);
    probeTimer = setTimeout(runProbe, 350);
  }
  async function runProbe() {
    const mine = ++probeRun;
    const list = items.filter((i) => i.probeKey !== keyOf(i)).map((i) => ({ id: i.id, key: keyOf(i), edit: toEdit(i) }));
    if (!list.length) return;
    try {
      const r = await engine.pdfEditProbe(file.path, list.map((l) => l.edit));
      if (mine !== probeRun || disposed) return;
      items = items.map((i) => {
        const k = list.findIndex((l) => l.id === i.id);
        return k >= 0 ? { ...i, probe: r[k], probeKey: list[k].key } : i;
      });
    } catch {
      // Sen ensaio, só falta o aviso: ao gardar o motor volve comprobalo. Marcase como visto para non repetir sen parar.
      if (mine !== probeRun || disposed) return;
      items = items.map((i) => {
        const k = list.findIndex((l) => l.id === i.id);
        return k >= 0 ? { ...i, probeKey: list[k].key } : i;
      });
    }
  }

  // ---------------------------------------------------------------- gardar
  $: idx = items.findIndex((i) => i.id === selected);
  $: errors = items.map((i) => problems(i));
  $: canSave = items.length > 0 && errors.every((e) => !e.length);
  $: onlyCovered = items.filter((i) => i.probe && !i.probe.cleanable).length;
  const snippet = (s: string) => s.replace(/\s+/g, " ").trim() || "—";

  async function run() {
    try {
      const out = await askOutput(file, tr("-editado"), "pdf");
      if (!out) return;
      await job.run(TRASNO.traballando, fallo("editando"), async () => {
        const r = await engine.pdfEditText(file.path, out, items.map(toEdit), true);
        const covered = r.covered ? `\n${tr("Non puiden quitar o texto antigo de {n} {n:edición|edicións}: só o tapei e segue no ficheiro.", { n: r.covered })}` : "";
        return `${listo()} ${fileNameOf(r.output_path)}${covered}`;
      });
    } catch (e) {
      if (!isCancelled(e)) job.say(false, `${fallo("editando")}\n${errText(e)}`);
    }
  }
</script>

<PanelInfo text={$t("Clic nun texto para editalo, ou arrastra para substituír unha zona (p. ex. nunha dixitalización). Cámbiase dentro do PDF, coa letra, o tamaño e a cor de orixe. Para engadir texto novo está Marcas › Texto.")} />

<div class="stack">
  {#if items.length}
    <div class="list" role="listbox" aria-label={$t("Edicións")}>
      {#each items as it, k (it.id)}
        <div class="li" class:on={it.id === selected}>
          <button class="pick" role="option" aria-selected={it.id === selected} on:click={() => { selected = it.id; jumpToPdfPage(it.page); }}>
            <span class="pg">{$t("Páx.")} {it.page}</span>
            <span class="sn">{snippet(it.text)}</span>
            {#if errors[k].length}<span class="bad" aria-hidden="true">!</span>{/if}
          </button>
          <button class="del" on:click={() => remove(it.id)} aria-label={$t("Quitar esta edición")} title={$t("Quitar esta edición")}><Icon name="close" size={13} /></button>
        </div>
      {/each}
    </div>
  {/if}

  {#if idx >= 0}
    <div class="group">
      <label class="ta">
        <span class="lab">{$t("Texto")}</span>
        <textarea rows="3" bind:value={items[idx].text}></textarea>
      </label>
      {#if items[idx].probe?.inplace}
        <Segmented
          label={$t("Letra")}
          options={[
            { value: "pdf", label: $t("Do PDF") },
            { value: "own", label: $t("Outra") },
          ]}
          bind:value={items[idx].fontMode}
        />
      {/if}
      {#if items[idx].fontMode === "own" || !items[idx].probe?.inplace}
        <FontPicker label={items[idx].probe?.inplace ? "" : $t("Letra")} bind:family={items[idx].family} bind:bold={items[idx].bold} bind:italic={items[idx].italic} defFamily="Helvetica" />
      {/if}
      <div class="pair">
        <NumberField label={$t("Tamaño")} unit="pt" min={2} max={300} step={0.5} bind:value={items[idx].size} def={items[idx].size0} />
        <ColorField label={$t("Cor")} bind:value={items[idx].color} />
      </div>
      <Segmented
        label={$t("Aliñar")}
        options={[
          { value: "left", label: $t("Esquerda") },
          { value: "center", label: $t("Centro") },
          { value: "right", label: $t("Dereita") },
        ]}
        bind:value={items[idx].align}
      />
      {#if items[idx].probe && !items[idx].probe.inplace}
        <BackgroundPicker transparent label={$t("Fondo")} info={$t("Transparente só quita o texto antigo e deixa o fondo como está. Non vale se o texto está nunha imaxe.")} bind:value={items[idx].bg} bind:color={items[idx].bgColor} />
      {/if}
      {#each errors[idx] ?? [] as m}<p class="warn" role="alert">{m}</p>{/each}
      {#if items[idx].probe}
        {@const p = items[idx].probe}
        {#if !p.cleanable}
          <p class="warn">{$t("Neste PDF o texto antigo só se pode tapar: seguirá no ficheiro.")}</p>
        {:else if p.inplace && items[idx].fontMode === "pdf"}
          <p class="note">
            {p.kept_font
              ? tr("Escríbese coa letra do PDF ({font}, {size} pt).", { font: p.font, size: Math.round(p.size * 10) / 10 })
              : tr("A letra do PDF ({font}) non ten todas as letras novas: úsase a máis parecida.", { font: p.font })}
          </p>
        {:else if !p.inplace}
          <p class="note">{$t("Aquí non hai texto que cambiar: o novo escríbese por riba.")}</p>
        {/if}
      {/if}
    </div>
  {/if}

  <button class="btn primary block" on:click={run} disabled={$busy || !canSave}>
    {items.length ? $t("Gardar copia con {n} {n:edición|edicións}", { n: items.length }) : $t("Gardar copia co cambio")}
  </button>
  {#if onlyCovered && idx < 0}<p class="warn">{$t("{n} {n:edición só tapa|edicións só tapan} o texto antigo: segue no ficheiro.", { n: onlyCovered })}</p>{/if}
  <JobStatus {job} />
</div>

<style>
  .list { display: flex; flex-direction: column; gap: 2px; max-height: 11rem; overflow-y: auto; overflow-x: hidden; overscroll-behavior-x: none; border: 1px solid var(--border); border-radius: var(--radius-sm); padding: 3px; }
  .li { display: flex; align-items: center; border-radius: 5px; }
  .li.on { background: color-mix(in srgb, var(--accent) 18%, transparent); }
  .pick { flex: 1; min-width: 0; display: flex; gap: 0.6rem; align-items: baseline; text-align: left; background: none; border: none; color: var(--text); padding: 0.35rem 0.5rem; font-size: var(--fs-md); border-radius: 5px; }
  .pick:hover { background: var(--bg-hover); }
  .pg { flex: 0 0 auto; font-size: var(--fs-xs); color: var(--text-faint); font-variant-numeric: tabular-nums; }
  .sn { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bad { flex: 0 0 auto; color: var(--accent-video); font-weight: 700; }
  .del { display: grid; place-items: center; width: 26px; height: 26px; flex: 0 0 auto; background: none; border: none; border-radius: 5px; color: var(--text-faint); }
  .del:hover { background: var(--bg-hover); color: var(--accent-video); }
  .ta { display: flex; flex-direction: column; gap: 0.2rem; }
  .lab { font-size: var(--fs-sm); color: var(--text-muted); }
  textarea { width: 100%; resize: vertical; min-height: 4.2rem; background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; font: inherit; font-size: var(--fs-md); }
  textarea:focus { outline: none; border-color: var(--accent); }
  .note { margin: 0; font-size: var(--fs-sm); color: var(--text-muted); }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 0.5rem; align-items: end; }
</style>
