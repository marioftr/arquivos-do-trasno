<script lang="ts">
  import type { Category } from "../engine";
  import type { FileEntry } from "../files";
  import { t } from "../i18n";
  import { formatBytes, CATEGORY_LABELS, PLAIN_TEXT, OFFICE_EXTS, SUBTITLE_EXTS, BOOK_EXTS, COMIC_EXTS } from "../formats";
  import ToolStrip from "./ui/ToolStrip.svelte";
  import FormBar from "./ui/FormBar.svelte";
  import InfoTip from "./ui/InfoTip.svelte";
  import { panelInfo } from "./ui/panelInfo";
  import { activeForm } from "../forms";
  import { canUndo, canRedo, shapes, undo, redo, clearAll, resetAnnoStyle } from "../annot";
  import { derived } from "svelte/store";
  import { viewCtx, where } from "../agent";
  const hasShapes = derived(shapes, (l) => l.length > 0);
  // Restablecer en Anotar: fóra as anotacións e o aspecto volve ao por defecto.
  const resetAnno = () => {
    clearAll();
    resetAnnoStyle();
  };
  import ConvertSection from "./tools/ConvertSection.svelte";
  import CompressSection from "./tools/CompressSection.svelte";
  import ImageEditSection from "./tools/ImageEditSection.svelte";
  import ImageOcrSection from "./tools/ImageOcrSection.svelte";
  import EditMediaSection from "./tools/EditMediaSection.svelte";
  import ExtractSection from "./tools/ExtractSection.svelte";
  import RestoreSection from "./tools/RestoreSection.svelte";
  import RestoreImageSection from "./tools/RestoreImageSection.svelte";
  import ResizeSection from "./tools/ResizeSection.svelte";
  import FlowSection from "./tools/FlowSection.svelte";
  import PdfMetaSection from "./tools/PdfMetaSection.svelte";
  import BookMetaSection from "./tools/BookMetaSection.svelte";
  import BookImagesSection from "./tools/BookImagesSection.svelte";
  import SvgSection from "./tools/SvgSection.svelte";
  import BookCompressSection from "./tools/BookCompressSection.svelte";
  import StitchSection from "./tools/StitchSection.svelte";
  import SliceSection from "./tools/SliceSection.svelte";
  import TagsSection from "./tools/TagsSection.svelte";
  import SilenceSection from "./tools/SilenceSection.svelte";
  import ModelViewSection from "./tools/ModelViewSection.svelte";
  import VideoSubtitlesSection from "./tools/VideoSubtitlesSection.svelte";
  import SubtitleSection from "./tools/SubtitleSection.svelte";
  import PdfSplitSection from "./tools/PdfSplitSection.svelte";
  import PdfMarksSection from "./tools/PdfMarksSection.svelte";
  import PdfTransformSection from "./tools/PdfTransformSection.svelte";
  import PdfCompressSection from "./tools/PdfCompressSection.svelte";
  import PdfSecuritySection from "./tools/PdfSecuritySection.svelte";
  import PdfRepairSection from "./tools/PdfRepairSection.svelte";
  import Segmented from "./ui/Segmented.svelte";
  import Lazy from "./ui/Lazy.svelte";
  import MkvTracksSection from "./tools/MkvTracksSection.svelte";
  import Icon from "./Icon.svelte";
  import { tools, openSettings, toolActions, jump } from "../settings";
  import { requestTool } from "../toolinstall";
  import MergeSection from "./tools/MergeSection.svelte";
  import InfoSection from "./tools/InfoSection.svelte";

  export let selection: FileEntry[] = [];
  let body: HTMLDivElement;

  $: multi = selection.length > 1;
  $: first = selection[0] as FileEntry | undefined;
  $: category = (selection.length && selection.every((f) => f.category === first!.category)
    ? first!.category
    : null) as Category | null;
  $: isPdf = category === "documento" && selection.every((f) => f.ext === "pdf");
  $: selKey = selection.map((f) => f.path).join("|");

  /** Cada tipo de ficheiro (ou lote) ten as súas pestañas: unha tarefa por pestana. */
  function tabsFor(cat: Category | null, many: boolean, pdf: boolean, ext: string, chapters: number, tt: (k: string) => string): { id: string; label: string; icon?: string }[] {
    const tab = (id: string, label: string, icon?: string) => ({ id, label: tt(label), icon });
    // Os contedores Matroska teñen a súa propia pestana de pistas (MKVToolNix).
    const mkvTab = () => (["mkv", "mka", "webm"].includes(ext) ? [tab("mkv", "Pistas")] : []);
    const multiMkv = () => [tab("mkv", "Pistas")];
    if (!cat) return [];
    if (many) {
      if (pdf) return [tab("merge", "Unir")];
      if (cat === "imaxe") return [tab("convert", "Converter"), tab("compress", "Comprimir"), tab("restore", "Restaurar"), tab("resize", "Redimensionar"), tab("merge", "Unir"), tab("stitch", "Xuntar"), tab("flow", "Fluxo")];
      if (cat === "video") return [tab("convert", "Converter"), tab("merge", "Unir"), ...multiMkv(), tab("flow", "Fluxo")];
      if (cat === "audio") return [tab("convert", "Converter"), tab("merge", "Unir"), ...multiMkv()];
      return [tab("convert", "Converter")];
    }
    switch (cat) {
      case "imaxe":
        // Nas imaxes Transformar é xirar, voltar e recortar: a icona é o cadro de recorte.
        return [tab("convert", "Converter"), tab("compress", "Comprimir"), tab("edit", "Transformar", "crop"), tab("restore", "Restaurar"), tab("cutout", "Quitar fondo"), tab("resize", "Redimensionar"), tab("slice", "Dividir"), tab("annotate", "Anotar"), tab("icons", "Iconas"), tab("ocr", "Recoñecer texto (OCR)"), tab("flow", "Fluxo"), tab("info", "Información")];
      case "video":
        return [tab("convert", "Converter"), tab("edit", "Editar"), tab("sound", "Son"), ...(ext === "gif" ? [] : [tab("restore", "Restaurar"), tab("transcribe", "Transcribir")]), tab("subtitles", "Subtítulos"), ...mkvTab(), tab("extract", "Extraer"), tab("flow", "Fluxo"), tab("info", "Información")];
      case "audio":
        return [tab("convert", "Converter"), tab("edit", "Editar"), tab("sound", "Son"), tab("transcribe", "Transcribir"), ...mkvTab(), ...(chapters > 0 ? [tab("chapters", "Capítulos")] : []), tab("tags", "Etiquetas"), tab("info", "Información")];
      case "documento":
        return pdf
          ? [
              tab("convert", "Converter"),
              tab("pages", "Páxinas"),
              tab("shape", "Transformar", "crop"),
              tab("complete", "Completar"),
              tab("textedit", "Editar texto"),
              tab("marks", "Marcas"),
              tab("optimize", "Comprimir e reparar"),
              tab("security", "Seguridade"),
              tab("ocr", "Recoñecer texto (OCR)"),
              tab("pdfmeta", "Metadatos"),
              tab("info", "Información"),
            ]
          : ext === "epub"
            ? [tab("convert", "Converter"), tab("bookcompress", "Comprimir"), tab("bookimg", "Extraer"), tab("bookmeta", "Metadatos"), tab("info", "Información")]
          : BOOK_EXTS.includes(ext)
            ? [tab("convert", "Converter"), tab("bookimg", "Extraer"), tab("info", "Información")]
          : COMIC_EXTS.includes(ext)
            ? [tab("convert", "Converter"), tab("bookcompress", "Comprimir"), tab("bookimg", "Extraer"), tab("info", "Información")]
          : ext === "svg"
            ? [tab("convert", "Converter"), tab("info", "Información")]
          : SUBTITLE_EXTS.includes(first?.ext ?? "")
            ? [tab("convert", "Converter"), tab("edit", "Resincronizar"), tab("info", "Información")]
            : PLAIN_TEXT.includes(first?.ext ?? "") || OFFICE_EXTS.includes(first?.ext ?? "")
            ? [tab("convert", "Converter"), tab("info", "Información")]
            : [tab("info", "Información")];
      case "modelo3d":
        return [tab("convert", "Converter"), tab("view", "Escena"), tab("info", "Información")];
      default:
        return [tab("convert", "Converter"), tab("info", "Información")];
    }
  }

  $: tabs = tabsFor(category, multi, isPdf, first?.ext ?? "", first?.chapters ?? 0, $t);
  let current = "convert";
  let lastTab = "";
  $: if (current && current !== lastTab) {
    lastTab = current;
  }
  $: viewCtx.set({ category: category ?? undefined, tool: current, ext: first?.ext, count: selection.length });
  $: if (tabs.length && !tabs.some((x) => x.id === current)) current = tabs[0].id;

  // Lembra a última pestana usada con cada tipo de ficheiro (e co lote).
  const TAB_KEY = "arquivos-do-trasno.tabs";
  let tabMem: Record<string, string> = {};
  try {
    tabMem = JSON.parse(localStorage.getItem(TAB_KEY) ?? "{}");
  } catch {
    tabMem = {};
  }
  $: memKey = category ? `${category}${multi ? "+" : ""}` : "";
  let lastKey = "";
  $: if (memKey !== lastKey) {
    lastKey = memKey;
    const saved = memKey ? tabMem[memKey] : "";
    if (saved && tabs.some((x) => x.id === saved)) current = saved;
  }
  $: if (memKey && memKey === lastKey && tabs.some((x) => x.id === current) && tabMem[memKey] !== current) {
    tabMem[memKey] = current;
    try {
      localStorage.setItem(TAB_KEY, JSON.stringify(tabMem));
    } catch {
      // ignorar
    }
  }

  /** Algunhas pestanas agrupan ferramentas parecidas: un selector enriba escolle cal. */
  function modesFor(tab: string, pdf: boolean, many: boolean, cat: Category | null, tt: (k: string) => string, ext = ""): { value: string; label: string }[] {
    const m = (value: string, label: string) => ({ value, label: tt(label) });
    // Un vídeo (ou varios) pódese converter a MP4 co perfil que máis lle conveña (comprimindo) ou a outro formato.
    if (tab === "convert" && cat === "video" && !pdf) return [m("mp4", "A MP4"), m("format", "A outro formato")];
    if (many) return [];
    // Un EPUB deixa sacar só a portada ou todas as imaxes; o FB2 só a portada e o CBZ só as páxinas.
    if (tab === "bookimg" && ext === "epub") return [m("cover", "Portada"), m("images", "Imaxes")];
    if (!pdf) {
      if (tab === "subtitles" && cat === "video") return [m("embed", "Incrustar"), m("burn", "Queimar"), m("extract", "Extraer")];
      // O son ten dúas tarefas: axustalo (volume, ruído, efectos) ou cortar os silencios.
      if (tab === "sound" && (cat === "video" || cat === "audio")) return [m("adjust", "Axustes"), m("silence", "Silencios")];
      if (tab === "extract" && cat === "video") return [m("frame", "Fotograma"), m("audio", "Audio")];
      return [];
    }
    switch (tab) {
      case "convert": return [m("format", "Formatos"), m("tables", "Táboas")];
      case "pages": return [m("organize", "Ordenar"), m("extract", "Extraer"), m("split", "Dividir")];
      case "complete": return [m("form", "Formulario"), m("outline", "Índice"), m("attach", "Anexos")];
      case "marks": return [m("text", "Texto"), m("watermark", "Marca de auga"), m("numbers", "Números"), m("image", "Firma / imaxe")];
      case "optimize": return [m("compress", "Comprimir"), m("repair", "Reparar")];
      default: return [];
    }
  }
  const sub: Record<string, string> = {};
  $: modes = modesFor(current, isPdf, multi, category, $t, first?.ext ?? "");
  $: if (modes.length && !modes.some((x) => x.value === sub[current])) sub[current] = modes[0].value;
  $: mode = modes.length ? sub[current] : "";
  // O historial conta cada cambio co ficheiro e o menú onde se fixo.
  $: where.set({
    file: multi ? $t("{n} {n:ficheiro|ficheiros}", { n: selection.length }) : (first?.name ?? ""),
    menu: [tabs.find((x) => x.id === current)?.label, modes.find((x) => x.value === mode)?.label].filter(Boolean).join(" · "),
  });

  // Ctrl+K: lista das ferramentas dispoñibles e salto directo a unha delas.
  $: toolActions.set(
    tabs.flatMap((tb) => {
      const ms = modesFor(tb.id, isPdf, multi, category, $t, first?.ext ?? "");
      return ms.length ? ms.map((m) => ({ id: `${tb.id}:${m.value}`, label: `${tb.label} · ${m.label}`, tab: tb.id, mode: m.value })) : [{ id: tb.id, label: tb.label, tab: tb.id }];
    }),
  );
  $: if ($jump && tabs.some((x) => x.id === $jump!.tab)) {
    current = $jump.tab;
    if ($jump.mode) sub[current] = $jump.mode;
    jump.set(null);
  }

  // Sen os programas externos, as ferramentas que dependen deles quedan bloqueadas (e explícase por que).
  $: locked = !!$tools && (current === "mkv" ? !$tools.mkvmerge : (category === "audio" || category === "video") && !$tools.ffmpeg);
</script>

<div class="tools">
  {#if !selection.length}
    <p class="muted hint">{$t("Abre un ficheiro e ensínoche as ferramentas que teño para el.")}</p>
  {:else if !category}
    <p class="muted hint">
      {$t("Hai ficheiros de tipos distintos marcados. Marca só do mesmo tipo (por exemplo, varios PDF ou varias imaxes) para traballar con eles xuntos.")}
    </p>
  {:else}
    <div class="shell">
    <ToolStrip {tabs} bind:value={current} on:again={() => body?.scrollTo({ top: 0, behavior: "smooth" })} />
    <div class="main">
    <header>
      <div class="ttl">
        <div class="tt"><h2>{tabs.find((x) => x.id === current)?.label ?? ""}</h2>{#if $panelInfo}<InfoTip text={$panelInfo} />{/if}</div>
        {#if multi}<p class="muted sub">{$t("{n} {n:ficheiro|ficheiros}", { n: selection.length })}&nbsp;·&nbsp;{$t(CATEGORY_LABELS[category])}</p>{/if}
      </div>
      {#if current === "annotate" && category === "imaxe"}
        <FormBar custom={{ canUndo, canRedo, dirty: hasShapes, undo, redo, reset: resetAnno }} />
      {:else}
        <FormBar form={$activeForm} />
      {/if}
    </header>

    <div class="body scrollbar-thin" bind:this={body}>
      {#if modes.length}
        <div class="modes"><Segmented options={modes} bind:value={sub[current]} /></div>
      {/if}
      {#key `${selKey}|${current}|${mode}`}
        {#if locked}
          <div class="locked">
            <Icon name="warning" size={20} />
            <p><strong>{$t("Esta ferramenta está bloqueada")}</strong></p>
            <p class="muted">
              {current === "mkv"
                ? $t("Editar as pistas dun MKV precisa MKVToolNix, que non está instalado.")
                : $t("O audio e o vídeo precisan FFmpeg, que non está instalado.")}
            </p>
            <button class="btn primary" on:click={() => requestTool(current === "mkv" ? "mkvmerge" : "ffmpeg")}>{$t("Instalar agora")}</button>
          </div>
        {:else if current === "mkv" && first}
          <MkvTracksSection {selection} />
        {:else if current === "convert" && mode === "format" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfConvertSection.svelte")} file={first} />
        {:else if current === "convert" && mode === "tables" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfTablesSection.svelte")} file={first} />
        {:else if current === "complete" && mode === "form" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfFormSection.svelte")} file={first} />
        {:else if current === "complete" && mode === "outline" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfOutlineSection.svelte")} file={first} />
        {:else if current === "complete" && mode === "attach" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfAttachSection.svelte")} file={first} />
        {:else if current === "textedit" && first && isPdf}
          <Lazy loader={() => import("./tools/PdfEditSection.svelte")} file={first} />
        {:else if current === "convert" && first && first.ext === "svg"}
          <SvgSection file={first} />
        {:else if current === "convert" && category === "video" && mode === "mp4"}
          <CompressSection {selection} category="video" />
        {:else if current === "convert"}
          <ConvertSection {selection} {category} />
        {:else if current === "icons" && category === "imaxe" && first}
          <Lazy loader={() => import("./tools/IconsSection.svelte")} file={first} />
        {:else if current === "cutout" && category === "imaxe" && first}
          <Lazy loader={() => import("./tools/CutoutSection.svelte")} file={first} />
        {:else if current === "transcribe" && first && (category === "audio" || category === "video")}
          <Lazy loader={() => import("./tools/TranscribeSection.svelte")} file={first} />
        {:else if current === "resize" && category === "imaxe"}
          <ResizeSection {selection} />
        {:else if current === "stitch" && category === "imaxe"}
          <StitchSection {selection} />
        {:else if current === "slice" && category === "imaxe" && first}
          <SliceSection file={first} />
        {:else if current === "compress" && category === "imaxe"}
          <CompressSection {selection} {category} />
        {:else if current === "edit" && first && SUBTITLE_EXTS.includes(first.ext)}
          <SubtitleSection file={first} />
        {:else if current === "subtitles" && first && category === "video"}
          <VideoSubtitlesSection file={first} mode={mode as "embed" | "burn" | "extract"} />
        {:else if current === "view" && first && category === "modelo3d"}
          <ModelViewSection file={first} />
        {:else if current === "restore" && category === "imaxe"}
          <RestoreImageSection {selection} />
        {:else if current === "restore" && first && category === "video"}
          <RestoreSection file={first} />
        {:else if current === "pdfmeta" && first && isPdf}
          <PdfMetaSection file={first} />
        {:else if current === "bookmeta" && first}
          <BookMetaSection file={first} />
        {:else if current === "bookimg" && first}
          <BookImagesSection file={first} mode={mode === "images" ? "images" : "cover"} />
        {:else if current === "bookcompress" && first}
          <BookCompressSection file={first} />
        {:else if current === "chapters" && first && category === "audio"}
          <Lazy loader={() => import("./tools/ChaptersSection.svelte")} file={first} />
        {:else if current === "tags" && first && category === "audio"}
          <TagsSection file={first} />
        {:else if current === "sound" && mode === "silence" && first}
          <SilenceSection file={first} />
        {:else if current === "sound" && first}
          <EditMediaSection file={first} part="sound" />
        {:else if current === "annotate" && first && category === "imaxe"}
          <Lazy loader={() => import("./tools/AnnotateSection.svelte")} file={first} />
        {:else if current === "edit" && first && category === "imaxe"}
          <ImageEditSection file={first} />
        {:else if current === "edit" && first}
          <EditMediaSection file={first} />
        {:else if current === "extract" && first}
          <ExtractSection file={first} mode={mode === "audio" ? "audio" : "frame"} />
        {:else if current === "pages" && mode === "extract" && first}
          <Lazy loader={() => import("./tools/PdfPagesSection.svelte")} file={first} />
        {:else if current === "pages" && mode === "split" && first}
          <PdfSplitSection file={first} />
        {:else if current === "pages" && first}
          <Lazy loader={() => import("./tools/PdfOrganizeSection.svelte")} file={first} />
        {:else if current === "shape" && first}
          <PdfTransformSection file={first} />
        {:else if current === "marks" && first}
          <PdfMarksSection file={first} kind={mode as "watermark" | "numbers" | "text" | "image"} />
        {:else if current === "ocr" && first && category === "imaxe"}
          <ImageOcrSection file={first} />
        {:else if current === "ocr" && first}
          <Lazy loader={() => import("./tools/PdfOcrSection.svelte")} file={first} />
        {:else if current === "optimize" && mode === "repair" && first}
          <PdfRepairSection file={first} />
        {:else if current === "optimize" && first}
          <PdfCompressSection file={first} />
        {:else if current === "security" && first}
          <PdfSecuritySection file={first} />
        {:else if current === "flow" && (category === "imaxe" || category === "video")}
          <FlowSection {selection} {category} />
        {:else if current === "merge"}
          <MergeSection {selection} {category} />
        {:else if current === "info" && first}
          <InfoSection file={first} />
        {/if}
      {/key}
    </div>
    </div>
    </div>
  {/if}
</div>

<style>
  .tools { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .shell { flex: 1; min-height: 0; display: flex; }
  .main { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  @media (max-width: 1050px) { .shell { flex-direction: column; } }
  header { display: flex; align-items: center; gap: 0.5rem; padding: 0.55rem 0.8rem 0.45rem 1.1rem; min-height: 3rem; }
  .ttl { flex: 1; min-width: 0; }
  .tt { display: flex; align-items: center; gap: 0.25rem; min-width: 0; }
  header h2 { margin: 0; font-size: var(--fs-lg); font-weight: var(--fw-strong); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { margin: 0.1rem 0 0; font-size: var(--fs-xs); }
  .body { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; overscroll-behavior-x: none; padding: 0.9rem 1.1rem 1.5rem; }
  .locked { display: flex; flex-direction: column; align-items: center; gap: 0.6rem; text-align: center; padding: 2rem 1rem; color: var(--accent-pdf); }
  .locked p { margin: 0; color: var(--text); }
  .locked .muted { color: var(--text-muted); }
  .modes { margin-bottom: 0.9rem; }
  .hint { padding: 1.2rem 1.1rem; font-size: var(--fs-md); }
</style>
