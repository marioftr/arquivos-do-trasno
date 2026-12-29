// Estado do espazo de traballo: os ficheiros cargados, cal se está vendo e
// cales están marcados para operacións en lote (unir, comprimir varios...).

import { noteAction, persistedBool } from "./agent";
import { forgetView } from "./viewCache";
import { forgetOcr } from "./ocr";
import { forgetAnno } from "./annot";
import { forgetFile } from "./forms";
import { forgetPdf } from "./pdfState";
import { forgetTransparency } from "./transparency";
import type { FontSpec } from "./fonts";
import { writable, get } from "svelte/store";
import { convertFileSrc } from "@tauri-apps/api/core";
import { call } from "./errors";
import * as engine from "./engine";
import type { Category } from "./engine";
import { extensionOf, fileNameOf } from "./formats";
import { tr } from "./i18n";
import { toast } from "./toasts";
import { dialog, discSource, downloadTab } from "./settings";

export interface FileEntry {
  path: string;
  name: string;
  ext: string;
  category: Category;
  size?: number;
  pages?: number;
  width?: number;
  height?: number;
  duration?: number;
  /** Capítulos que ten (audiolibros). */
  chapters?: number;
}

export const files = writable<FileEntry[]>([]);
export const activePath = writable<string | null>(null);
export const checked = writable<Set<string>>(new Set());
/** Modo «seleccionar varios»: a lista amosa as caixas para marcar ficheiros e traballar con todos á vez. Fóra del, un clic só abre o ficheiro. */
export const selecting = writable(false);

/** Edición de imaxe en curso, para previsualizala en directo no visor. */
export interface ImagePreview {
  rotate: number;
  flipH: boolean;
  flipV: boolean;
  grayscale: boolean;
  invert: boolean;
  brightness: number;
  contrast: number;
  blur: number;
}
export const imageEdit = writable<ImagePreview | null>(null);

function patch(path: string, change: Partial<FileEntry>) {
  files.update((list) => list.map((f) => (f.path === path ? { ...f, ...change } : f)));
}

// Lecturas pesadas (ffprobe) de catro en catro: con cen ficheiros non se lanzan cen procesos á vez.
const queue: (() => Promise<void>)[] = [];
let running = 0;
function later(job: () => Promise<void>) {
  queue.push(job);
  pump();
}
function pump() {
  while (running < 4 && queue.length) {
    const job = queue.shift()!;
    running++;
    job().catch(() => {}).finally(() => {
      running--;
      pump();
    });
  }
}

/** Le os datos dun ficheiro (tamaño, páxinas, duración, dimensións) en segundo plano. */
function loadMeta(entry: FileEntry) {
  const { path, category } = entry;
  engine.fileSize(path).then((size) => patch(path, { size })).catch(() => {});
  if (category === "documento" && entry.ext === "pdf") {
    engine.pdfPageCount(path).then((pages) => patch(path, { pages })).catch(() => {});
  }
  if (category === "audio" || category === "video") {
    later(() =>
      engine
      .probeMedia(path)
      .then((info) => {
        const v = info.streams?.find((s) => s.codec_type === "video");
        const duration = Number(info.format?.duration);
        patch(path, {
          duration: isFinite(duration) ? duration : undefined,
          chapters: info.chapters?.length || undefined,
          width: v?.width,
          height: v?.height,
        });
      })
      .catch(() => {}));
  }
  if (category === "imaxe") {
    engine.imageDimensions(path).then(([width, height]) => patch(path, { width, height })).catch(() => {});
  }
}

/** Deixa a lista como estaba (mantendo os datos máis novos dos ficheiros que seguen), sen contalo outra vez. */
function restoreFiles(before: FileEntry[]) {
  const cur = get(files);
  const list = before.map((b) => cur.find((c) => c.path === b.path) ?? b);
  files.set(list);
  checked.update((s) => new Set([...s].filter((p) => list.some((f) => f.path === p))));
  if (!list.some((f) => f.path === get(activePath))) activePath.set(list[0]?.path ?? null);
}

/** Unidades, imaxes ISO ou CUE e cartafoles VIDEO_TS non son ficheiros para a lista: abren Copiar un disco. */
async function takeDiscs(input: string[]): Promise<string[]> {
  const maybe = (p: string) => input.length <= 8 || /\.(iso|cue)$/i.test(p) || !/\.[^\\/]+$/.test(p);
  const flags = await Promise.all(input.map((p) => (maybe(p) ? engine.discIsDisc(p).catch(() => false) : Promise.resolve(false))));
  const disc = input.find((_, i) => flags[i]);
  if (!disc) return input;
  discSource.set(disc);
  downloadTab.set("disc");
  dialog.set("download");
  return input.filter((_, i) => !flags[i]);
}

export async function addPaths(inputPaths: string[]) {
  const input = await takeDiscs(inputPaths);
  if (!input.length) return;
  let selectedNew = false;
  const beforeList = get(files);
  const before = beforeList.length;
  // Os cartafoles abren as súas ficheiros; as categorías míranse todas á vez e despois entran por orde.
  const paths = [...new Set(await engine.expandPaths(input).catch(() => input))];
  let skipped = 0;
  const kinds = await Promise.all(paths.map((p) => engine.detectCategory(p).then((c) => ({ c }), () => ({ c: null as Category | null }))));
  for (const [idx, path] of paths.entries()) {
    if (get(files).some((f) => f.path === path)) {
      // Xa estaba: avísase e queda á vista.
      toast(tr("«{name}» xa estaba na lista: non o gardo dúas veces.", { name: fileNameOf(path) }));
      if (!selectedNew) activePath.set(path);
      selectedNew = true;
      continue;
    }
    const category = kinds[idx].c;
    if (!category) {
      toast(tr("Rebusquei en «{name}» e non fun quen de lelo. Estará danado ou protexido?", { name: fileNameOf(path) }), { kind: "warn" });
      continue;
    }
    if (category === "descoñecido") {
      if (paths.length > 3) {
        skipped++;
        continue;
      }
      toast(tr("Un «.{ext}»? Rabuño a cabeza: «{name}» non é cousa que saiba traballar.", { ext: extensionOf(path) || "?", name: fileNameOf(path) }), { kind: "warn" });
      continue;
    }
    const entry: FileEntry = { path, name: fileNameOf(path), ext: extensionOf(path), category };
    files.update((list) => [...list, entry]);
    // O primeiro ficheiro recén importado queda seleccionado e á vista.
    if (!selectedNew) {
      activePath.set(path);
      selectedNew = true;
    }

    loadMeta(entry);
  }
  const added = get(files).length - before;
  if (added === 1) noteAction("O trasno engadiu «{name}»", { name: get(files)[get(files).length - 1].name }, () => restoreFiles(beforeList));
  else if (added > 1) noteAction("O trasno engadiu {n} {n:ficheiro|ficheiros}", { n: added }, () => restoreFiles(beforeList));
  if (skipped) toast(tr("Deixei {n} {n:ficheiro|ficheiros} fóra da lista: non coñezo ese tipo de cousas.", { n: skipped }), { kind: "warn" });
}

// O último ficheiro quitado, para poder desfacelo.
let lastRemoved: { entry: FileEntry; index: number; wasChecked: boolean } | null = null;

export function undoRemove() {
  const r = lastRemoved;
  if (!r || get(files).some((f) => f.path === r.entry.path)) return;
  lastRemoved = null;
  files.update((l) => {
    const next = [...l];
    next.splice(Math.min(r.index, next.length), 0, r.entry);
    return next;
  });
  if (r.wasChecked) checked.update((s) => new Set(s).add(r.entry.path));
  activePath.set(r.entry.path);
}

/**
 * Quen decide se se poden quitar uns ficheiros da lista: se algún o está a usar un traballo, pregunta e, se se acepta, cancélao.
 * Rexístrao `job.ts` (que sabe que traballos hai); sen el, sempre vale.
 */
export const removeGuard: { fn: ((paths: string[]) => Promise<boolean>) | null } = { fn: null };
/** Os ficheiros que se acaban de quitar: o visor solta o seu e despois paran as lecturas en segundo plano (a vista previa), para poder expulsar o disco. */
function release(paths: string[]) {
  for (const p of paths) void forgetPreviewsOf(p);
}
function forgetPreviewsOf(p: string) {
  // Dá tempo a que o visor desmonte o reprodutor (que é quen mantén aberto o ficheiro).
  return new Promise<void>((resolve) =>
    setTimeout(() => {
      if (get(files).some((f) => f.path === p)) return resolve();
      void engine.releaseFile(p).catch(() => {});
      void engine.forgetPreviews(p).catch(() => {});
      resolve();
    }, 350),
  );
}

export async function removeFile(path: string) {
  if (removeGuard.fn && !(await removeGuard.fn([path]))) return;
  removeFileNow(path);
  release([path]);
}

function removeFileNow(path: string) {
  const beforeList = get(files);
  const index = get(files).findIndex((f) => f.path === path);
  if (index >= 0) {
    lastRemoved = { entry: get(files)[index], index, wasChecked: get(checked).has(path) };
    noteAction("O trasno quitou «{name}» da lista", { name: lastRemoved.entry.name }, () => restoreFiles(beforeList));
    toast(tr("«{name}» desapareceu da lista (o ficheiro segue onde estaba). Foi sen querer?", { name: lastRemoved.entry.name }), { action: { label: tr("Desfacer"), run: undoRemove } });
  }
  const list = get(files).filter((f) => f.path !== path);
  files.set(list);
  checked.update((s) => {
    const next = new Set(s);
    next.delete(path);
    return next;
  });
  if (get(activePath) === path) activePath.set(list[0]?.path ?? null);
}

// Os ficheiros quitados de golpe (os marcados), para poder desfacelo.
let lastBatch: { entry: FileEntry; index: number }[] | null = null;
function undoBatch() {
  const b = lastBatch;
  if (!b) return;
  lastBatch = null;
  files.update((l) => {
    const next = [...l];
    for (const r of b) if (!next.some((f) => f.path === r.entry.path)) next.splice(Math.min(r.index, next.length), 0, r.entry);
    return next;
  });
  checked.update((s) => {
    const n = new Set(s);
    for (const r of b) n.add(r.entry.path);
    return n;
  });
}
/** Quita da lista os ficheiros marcados (non se tocan no disco). */
export async function removeChecked() {
  const set = get(checked);
  const list = get(files);
  if (removeGuard.fn && !(await removeGuard.fn([...set]))) return;
  const gonePaths = [...set];
  removeCheckedNow(set, list);
  release(gonePaths);
}

function removeCheckedNow(set: Set<string>, list: FileEntry[]) {
  const gone = list.map((entry, index) => ({ entry, index })).filter((x) => set.has(x.entry.path));
  if (!gone.length) return;
  lastBatch = gone;
  const rest = list.filter((f) => !set.has(f.path));
  files.set(rest);
  checked.set(new Set());
  if (!rest.some((f) => f.path === get(activePath))) activePath.set(rest[0]?.path ?? null);
  noteAction("O trasno quitou {n} {n:ficheiro|ficheiros} da lista", { n: gone.length }, () => restoreFiles(list));
  toast(tr("{n} {n:ficheiro desapareceu|ficheiros desapareceron} da lista ({n:segue|seguen} onde {n:estaba|estaban}). Foi sen querer?", { n: gone.length }), { action: { label: tr("Desfacer"), run: undoBatch } });
}

export async function clearAll() {
  const beforeList = get(files);
  if (removeGuard.fn && !(await removeGuard.fn(beforeList.map((f) => f.path)))) return;
  release(beforeList.map((f) => f.path));
  if (beforeList.length) noteAction("O trasno baleirou a lista de ficheiros", undefined, () => restoreFiles(beforeList));
  files.set([]);
  checked.set(new Set());
  activePath.set(null);
}

export function toggleChecked(path: string) {
  checked.update((s) => {
    const next = new Set(s);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    return next;
  });
}

export function setChecked(paths: string[]) {
  checked.set(new Set(paths));
}

/** Move o ficheiro da posición `from` á posición `to` da lista. */
export function moveFileTo(from: number, to: number) {
  files.update((list) => {
    to = Math.max(0, Math.min(list.length - 1, to));
    if (from === to || from < 0 || from >= list.length) return list;
    const next = [...list];
    const [x] = next.splice(from, 1);
    next.splice(to, 0, x);
    noteAction("O trasno moveu «{name}» na lista", { name: x.name }, () => restoreFiles(list));
    return next;
  });
}

/** Marca todos os ficheiros entre dous índices (Maiús + clic). */
export function checkRange(a: number, b: number) {
  const list = get(files);
  const [lo, hi] = a < b ? [a, b] : [b, a];
  checked.update((s) => {
    const next = new Set(s);
    for (let i = lo; i <= hi; i++) if (list[i]) next.add(list[i].path);
    return next;
  });
}

export function moveFile(path: string, delta: -1 | 1) {
  files.update((list) => {
    const i = list.findIndex((f) => f.path === path);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= list.length) return list;
    const next = [...list];
    [next[i], next[j]] = [next[j], next[i]];
    noteAction("O trasno moveu «{name}» na lista", { name: list[i].name }, () => restoreFiles(list));
    return next;
  });
}

/** URL que o visor pode cargar. Só funciona despois de `allow_view`. */
export async function viewUrl(path: string): Promise<string> {
  await call("allow_view", { path });
  return convertFileSrc(path);
}

// ----------------------------------------------------- vistas previas dos cambios

/** Cambios de PDF que o visor debuxa por riba das páxinas antes de aplicalos. */
export interface PdfOverlay {
  /** Xiro (graos) da páxina `page`, ou de todas se é null. */
  rotate?: { degrees: number; page: number | null };
  /** Páxinas escollidas (as demais atenúanse). */
  select?: number[];
  /** Márxenes a quitar, en puntos do PDF. */
  crop?: { l: number; b: number; r: number; t: number };
  /** Texto de marca de auga (centrado, co seu xiro). */
  text?: { text: string; xPct: number; yPct: number; size: number; color: string; opacity: number; angle: number; centered: boolean; pages: number[] | null; font?: FontSpec };
  numbers?: { position: string; format: string; start: number; size: number; margin: number; color: string; pages?: number[] | null; font?: FontSpec };
  image?: { url: string; xPct: number; yPct: number; widthPct: number; opacity: number; pages: number[] | null };
  /** Zonas a tapar: arrástrase sobre a páxina para debuxalas; cada unha leva un «×» para quitala. En % da páxina, desde arriba á esquerda. */
  redact?: {
    boxes: RedactBox[];
    onAdd: (page: number, x: number, y: number, w: number, h: number) => void;
    onRemove: (id: number) => void;
    /** Unha zona moveuse ou cambiou de tamaño. */
    onChange: (id: number, r: { x: number; y: number; w: number; h: number }) => void;
    /** Zona escollida (editar texto). */
    selected?: number | null;
    /** Un clic (sen arrastrar) sobre a páxina, en % da páxina. */
    onPick?: (page: number, x: number, y: number) => void;
    /** Un clic sobre unha zona sen moverla. */
    onSelect?: (id: number) => void;
  };
  /** Textos colocados sobre as páxinas: seleccionables, arrastrables e redimensionables directamente no visor. */
  items?: {
    list: PdfTextBox[];
    selected: number | null;
    editing: number | null;
    onSelect: (id: number | null) => void;
    onPlace: (page: number, xPct: number, yPct: number) => void;
    onMove: (id: number, xPct: number, yPct: number) => void;
    onResize: (id: number, size: number) => void;
    onRotate: (id: number, angle: number) => void;
    onEdit: (id: number, text: string, style?: { bold: boolean; italic: boolean }) => void;
    onEditing: (id: number | null) => void;
  };
}
/** Unha zona a tapar, en % da páxina desde arriba á esquerda. */
export interface RedactBox {
  id: number;
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
  /** Se é unha edición de texto: como queda (o visor debuxa o texto novo e o que desaparece). */
  edit?: EditPreview;
}
/** O que o visor debuxa dunha edición de texto, en % da páxina (x, y desde arriba á esquerda) e puntos. */
export interface EditPreview {
  /** Letras que desaparecen de verdade do ficheiro: x, y, ancho, alto. */
  removed: [number, number, number, number][];
  /** Cor do fondo (CSS) ou null se non se pinta fondo. */
  bg: string | null;
  color: string;
  lines: string[];
  /** Declaracións CSS da letra (`fontCss`). */
  font: string;
  size: number;
  leading: number;
  /** Onde empeza a primeira liña (en % da páxina) e a súa liña base. */
  x: number;
  baseline: number;
  anchor: "start" | "middle" | "end";
}
/** Un texto sobre unha páxina. A posición é a esquina de arriba á esquerda, en % da páxina desde abaixo á esquerda. */
export interface PdfTextBox {
  id: number;
  page: number;
  xPct: number;
  yPct: number;
  text: string;
  size: number;
  color: string;
  family: string;
  bold: boolean;
  italic: boolean;
  /** Graos, en sentido contrario ao reloxo. */
  angle: number;
}
export const pdfOverlay = writable<PdfOverlay | null>(null);
/** Pide ao visor de PDF que vaia a unha páxina (as listas das ferramentas poden premer nelas). */
export const pdfJump = writable<{ page: number; n: number } | null>(null);
export const jumpToPdfPage = (page: number) => pdfJump.set({ page, n: Date.now() });
/** Textos engadidos a cada PDF, lembrados ao cambiar de ficheiro (mentres a app siga aberta). */
export const pdfTextStash = new Map<string, PdfTextBox[]>();
let pdfTextId = 0;
export const newPdfTextId = () => ++pdfTextId;


/** Recorte de imaxe sobre o visor, en píxeles da imaxe orixinal. */
export interface ImageCrop {
  x: number;
  y: number;
  w: number;
  h: number;
}
export const imageCrop = writable<ImageCrop | null>(null);
/** Mentres está activo, arrastrar sobre a imaxe debuxa un recorte novo (en vez de mover a vista). */
export const imageCropEnabled = writable(false);
/** URL que está a amosar o visor de imaxe (a orixinal ou unha vista previa PNG), para poder debuxar sobre ela. */
export const imageUrl = writable("");
/** Tamaño (px) da imaxe tal como a amosa o visor, xa coa orientación EXIF. */
export const imageNatural = writable({ w: 0, h: 0 });
/** Relación de aspecto elixida para un vídeo («16/9»), que o visor amosa antes de converter; baleiro = a orixinal. */
export const videoDar = writable("");

/** Vista previa de audio e vídeo: velocidade, volume e salto a un instante. */
export interface MediaPreview {
  speed: number;
  volume: number;
  /** Efectos de son que o visor aplica en directo (WebAudio): graves e agudos en dB, eco (atraso en ms) e esvaecer (s do resultado). */
  bass?: number;
  treble?: number;
  echoMs?: number;
  fadeIn?: number;
  fadeOut?: number;
}
export const mediaPreview = writable<MediaPreview | null>(null);
/** Son preparado co ruído quitado e/ou ao revés (URL): o visor reprodúceo, sincronizado, no lugar do son do ficheiro. */
export const mediaAux = writable<string | null>(null);
/** Cor que o visor aplica en directo ao vídeo (a vista previa de «Restaurar»): brillo, contraste e saturación. */
export const mediaLook = writable<{ brightness: number; contrast: number; saturation: number } | null>(null);
/** Fotograma restaurado (URL) que o visor amosa por riba do vídeo mentres se compara co orixinal. */
export const mediaStill = writable<string | null>(null);
export const mediaSeek = writable<{ t: number; stamp: number } | null>(null);
/** Instante (s) en que está o reprodutor do visor, para usalo nas ferramentas. */
export const mediaTime = writable<number>(0);
/** Intervalo que queda ao cortar (s); o visor móstrao sobre a liña de tempo e permite arrastralo. */
export const trimRange = writable<{ start: number; end: number } | null>(null);

/** Proporción fixa do recorte (ancho / alto) ou null para libre. */
export const imageCropAspect = writable<number | null>(null);
/** «Dividir»: o recorte do visor móstrase dividido en columnas × filas, cada parte numerada. */
export const imageSlice = writable<{ cols: number; rows: number; byColumns: boolean } | null>(null);

// ----------------------------------------------------- lembrar a sesión

const SESSION_KEY = "arquivos-do-trasno.session";
let restored = false;
/** Se a lista de ficheiros se lembra ao pechar a app. Por defecto non: así nunca queda aberto un ficheiro dun USB ou dun disco que xa non está. */
export const rememberFiles = persistedBool("arquivos-do-trasno.lembrar-ficheiros", false);

/** Garda a lista, o ficheiro activo e os marcados cada vez que cambian (só despois de restaurar, para non pisar o gardado). */
function startSaving() {
  const save = () => {
    if (!restored) return;
    if (!get(rememberFiles)) {
      try {
        localStorage.removeItem(SESSION_KEY);
      } catch {
        // sen almacenamento: nada que borrar
      }
      return;
    }
    try {
      localStorage.setItem(
        SESSION_KEY,
        JSON.stringify({ paths: get(files).map((f) => f.path), active: get(activePath), checked: [...get(checked)] }),
      );
    } catch {
      // sen almacenamento: simplemente non se lembra
    }
  };
  files.subscribe(save);
  activePath.subscribe(save);
  checked.subscribe(save);
  rememberFiles.subscribe(save);
}
startSaving();

/** Volve poñer os ficheiros da última vez que seguen existindo. Chámase unha vez ao abrir a aplicación. */
export async function restoreSession() {
  try {
    const raw = get(rememberFiles) ? localStorage.getItem(SESSION_KEY) : null;
    if (raw) {
      const s = JSON.parse(raw) as { paths?: string[]; active?: string | null; checked?: string[] };
      const alive: string[] = [];
      for (const p of s.paths ?? []) {
        if (await engine.fileSize(p).then(() => true).catch(() => false)) alive.push(p);
      }
      const missing = (s.paths?.length ?? 0) - alive.length;
      await addPaths(alive);
      if (s.active && alive.includes(s.active)) activePath.set(s.active);
      checked.set(new Set((s.checked ?? []).filter((p) => alive.includes(p))));
      if (missing > 0) toast(tr("Da última vez había {n} {n:ficheiro que xa non está|ficheiros que xa non están} onde {n:o|os} deixaches. {n:Busqueino|Busqueinos} por todas partes e nada.", { n: missing }), { kind: "warn" });
    }
  } catch {
    // sesión rota: empézase en branco
  }
  restored = true;
  files.update((l) => l); // fixa o estado actual
}

/** Sobe cada vez que se reimporta un ficheiro: os visores e as ferramentas volven montarse. */
export const reloadTick = writable(0);

/** Reimporta un ficheiro: esquece vistas previas, axustes, anotacións e textos lidos, volve detectalo e volve a ler os seus datos. */
export async function reimportFile(path: string) {
  const old = get(files).find((f) => f.path === path);
  if (!old) return;
  forgetView(path);
  forgetOcr(path);
  forgetAnno(path);
  forgetFile(path);
  forgetPdf(path);
  forgetTransparency(path);
  await engine.forgetPreviews(path).catch(() => {});
  let category: Category | null = null;
  try {
    category = await engine.detectCategory(path);
  } catch {
    category = null;
  }
  if (!category || category === "descoñecido") {
    toast(tr("Rebusquei en «{name}» e non fun quen de lelo. Estará danado ou protexido?", { name: old.name }), { kind: "warn" });
    return;
  }
  const entry: FileEntry = { path, name: fileNameOf(path), ext: extensionOf(path), category };
  files.update((l) => l.map((f) => (f.path === path ? entry : f)));
  loadMeta(entry);
  reloadTick.update((n) => n + 1);
  noteAction("O trasno reimportou «{name}»", { name: entry.name });
}
