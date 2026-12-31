// O trasno como axente: lembra o que fixo a persoa (para contalo na barra inferior) e ten un
// repertorio de consellos que solta de cando en vez. Os consellos pódense apagar en Axustes.

import { writable, get } from "svelte/store";
import { tr } from "./i18n";
import type { BatchItem } from "./procs";

export function persistedBool(key: string, fallback: boolean) {
  let v = fallback;
  try {
    const s = localStorage.getItem(key);
    if (s === "1" || s === "0") v = s === "1";
  } catch {
    // ignorar
  }
  const store = writable(v);
  store.subscribe((x) => {
    try {
      localStorage.setItem(key, x ? "1" : "0");
    } catch {
      // ignorar
    }
  });
  return store;
}

export const tipsOn = persistedBool("arquivos-do-trasno.tips", true);

export interface Action {
  text: string;
  at: number;
  /** Como deixar as cousas como estaban antes desta acción (se se pode). */
  undo?: () => void;
  /** Texto completo para copiar (os erros). */
  copy?: string;
  /** Ficheiros que deixou o traballo (para abrilos ou amosalos no cartafol desde o historial). */
  outputs?: string[];
  /** Os ficheiros, se o traballo foi un lote: como saíu cada un. */
  items?: BatchItem[];
}
/** Cando arrancou esta sesión: os procesos anteriores só se len do historial gardado. */
export const sessionStart = Date.now();
/** Como acabou o último traballo da app: serve para unha pequena animación na barra e no trasno. */
export const jobEnd = writable<{ kind: "done" | "cancelled" | "error"; title: string; at: number } | null>(null);
/** Últimas accións, a máis recente primeiro. Sempre en terceira persoa: o programa conta o que fixo o trasno. */
export const actions = writable<Action[]>([]);
/** Ficheiro e menú que hai á vista: os cambios de axustes e anotacións cóntanse con eles («en «foto.png» (Editar)»). */
export const where = writable<{ file: string; menu: string }>({ file: "", menu: "" });
export function noteAction(gl: string, vars?: Record<string, string | number>, undo?: () => void, copy?: string, outputs?: string[], here = false, items?: BatchItem[]) {
  let text = tr(gl, vars);
  if (here) {
    const w = get(where);
    if (w.file && w.menu) text += ` ${tr("en «{file}» ({menu})", w)}`;
    else if (w.file) text += ` ${tr("en «{file}»", w)}`;
    else if (w.menu) text += ` ${tr("en {menu}", w)}`;
  }
  actions.update((l) => (l[0]?.text === text && Date.now() - l[0].at < 4000 ? [{ text, at: Date.now(), undo: l[0].undo ?? undo, copy: copy ?? l[0].copy, outputs: outputs ?? l[0].outputs, items: items ?? l[0].items }, ...l.slice(1)] : [{ text, at: Date.now(), undo, copy, outputs, items }, ...l].slice(0, 300)));
}

/** Un cambio feito no ficheiro e menú que hai á vista. */
export const noteHere = (gl: string, vars?: Record<string, string | number>, undo?: () => void) => noteAction(gl, vars, undo, undefined, undefined, true);

/** Número de cambios que se desfán ao premer a acción `idx` (0 é a máis recente): ela e todas as posteriores. */
export const revertCount = (list: Action[], idx: number) => list.slice(0, idx + 1).filter((a) => a.undo).length;

/** Desfai, da máis nova á máis vella, a acción `idx` e todo o que veu despois. */
export function revertTo(idx: number): number {
  const l = get(actions);
  if (!l[idx]) return 0;
  let n = 0;
  for (const a of l.slice(0, idx + 1)) {
    try {
      if (a.undo) {
        a.undo();
        n++;
      }
    } catch {
      // un paso que non se pode desfacer non debe frear os demais
    }
  }
  actions.set(l.slice(idx + 1));
  noteAction(n === 1 ? "O trasno retrocedeu un cambio" : "O trasno retrocedeu {n} {n:cambio|cambios}", { n });
  return n;
}

/**
 * Os botóns do menú que sae ao pasar o rato polo trasno. É a única lista: o menú, as opcións de «Ao premer o trasno»
 * e o titorial saen dela, así que un botón novo aparece en todos eses sitios sen tocar máis.
 * `a` e `r`: ángulo (graos) e raio (px) arredor do trasno. O anel interior vai de arriba a abaixo; o exterior queda
 * nos ocos entre cada dous botóns do interior.
 */
export const DOCK_R1 = 118;
export const DOCK_R2 = 166;
export type ClickAction = "link" | "procs" | "settings" | "torrent" | "disc" | "say" | "palette";
export type DockItem = { id: ClickAction; icon: string; label: string; action: string; tone: string; a: number; r: number; actionId?: string };
export const DOCK: readonly DockItem[] = [
  { id: "say", icon: "chat", label: "Comentario do trasno", action: "Soltar un comentario", tone: "var(--accent-pdf)", a: 91.5, r: DOCK_R1 },
  { id: "link", icon: "link", label: "Descargar por ligazón", action: "Descargar por ligazón", tone: "var(--accent-video)", a: 61.5, r: DOCK_R1 },
  { id: "procs", icon: "layers", label: "Procesos", action: "Abrir os procesos", tone: "var(--accent-conversor)", a: 31.5, r: DOCK_R1 },
  { id: "settings", icon: "gear", label: "Axustes", action: "Abrir os axustes", tone: "var(--text-muted)", a: 1.5, r: DOCK_R1 },
  { id: "torrent", icon: "magnet", label: "Descargar torrent", action: "Descargar torrent", tone: "var(--accent-audio)", a: 76.5, r: DOCK_R2 },
  { id: "disc", icon: "disc", label: "Copiar un disco", action: "Copiar un disco", tone: "var(--accent-conversor)", a: 46.5, r: DOCK_R2 },
  { id: "palette", icon: "search", label: "Buscar", action: "Abrir o buscador", tone: "var(--accent)", a: 16.5, r: DOCK_R2, actionId: "g.palette" },
];
function persistedText<T extends string>(key: string, allowed: T[], fallback: T) {
  let v = fallback;
  try {
    const s = localStorage.getItem(key);
    if (s && (allowed as string[]).includes(s)) v = s as T;
  } catch {
    // ignorar
  }
  const store = writable<T>(v);
  store.subscribe((x) => {
    try {
      localStorage.setItem(key, x);
    } catch {
      // ignorar
    }
  });
  return store;
}
/** Opcións de «Ao premer o trasno»: todos os botóns do menú. */
export const CLICK_ITEMS: readonly DockItem[] = DOCK;
export const trasnoClick = persistedText<ClickAction>("arquivos-do-trasno.trasno-click", DOCK.map((x) => x.id), "procs");

// ---- o globo do trasno (un só á vez)
export interface Bubble {
  id: number;
  text: string;
  /** «tip» leva o prefixo «Sabías que…»; «info» é un comentario ou aviso sen máis. */
  kind: "tip" | "info" | "warn";
  action?: { label: string; run: () => void };
  /** Texto que o botón de copiar deixa no portapapeis. */
  copy?: string;
  /** Notificación: o trasno pestanexa e queda sorprendido. */
  notify?: boolean;
  /** Comentario de compañía: non se le en voz alta aos lectores de pantalla (os avisos e resultados si). */
  quiet?: boolean;
}
export const bubble = writable<Bubble | null>(null);
let bubbleId = 0;
let bubbleTimer: ReturnType<typeof setTimeout> | undefined;

/** O trasno está na cabeceira dunha xanela (non no seu sitio). Os avisos importantes sáenlle alí; o resto agarda a que volva (os consellos e comentarios de compañía, non). */
export const trasnoCovered = writable(false);
type Say = { text: string; kind: Bubble["kind"]; ms: number; action?: Bubble["action"]; extra: { copy?: string; notify?: boolean; quiet?: boolean } };
let held: Say | null = null;
const important = (kind: Bubble["kind"], extra: { notify?: boolean }) => kind === "warn" || !!extra.notify;
trasnoCovered.subscribe((covered) => {
  if (covered) {
    // O que se estaba dicindo ao abrirse a xanela: se é importante queda no globo da cabeceira; se non, agarda.
    const b = get(bubble);
    if (b && !important(b.kind, b)) {
      if (!b.quiet && b.kind !== "tip") held = { text: b.text, kind: b.kind, ms: 14000, action: b.action, extra: { copy: b.copy, notify: b.notify } };
      hideBubble();
    }
  } else if (held) {
    const h = held;
    held = null;
    trasnoSay(h.text, h.kind, h.ms, h.action, h.extra);
  }
});

export function trasnoSay(text: string, kind: Bubble["kind"] = "info", ms = 14000, action?: Bubble["action"], extra: { copy?: string; notify?: boolean; quiet?: boolean } = {}) {
  if (get(trasnoCovered) && !important(kind, extra)) {
    // Un comentario de compañía ou un consello perdense; un resultado agarda a que o trasno volva.
    if (!extra.quiet && kind !== "tip") held = { text, kind, ms, action, extra };
    return;
  }
  const id = ++bubbleId;
  bubble.set({ id, text, kind, action, copy: extra.copy, notify: extra.notify, quiet: extra.quiet });
  clearTimeout(bubbleTimer);
  bubbleTimer = setTimeout(() => bubble.update((b) => (b?.id === id ? null : b)), ms);
}
/** Mentres o punteiro está sobre o globo non se vai; ao saír, queda un pouco máis para acabar de ler. */
export function holdBubble() {
  clearTimeout(bubbleTimer);
}
export function releaseBubble(ms = 5000) {
  const id = get(bubble)?.id;
  clearTimeout(bubbleTimer);
  bubbleTimer = setTimeout(() => bubble.update((b) => (b?.id === id ? null : b)), ms);
}
export function hideBubble() {
  clearTimeout(bubbleTimer);
  bubble.set(null);
}

const DONE_LINES = [
  "Feito! «{name}» xa está listo.",
  "Rematado. «{name}» saíu sen un rabuñón.",
  "Listo: «{name}» está no seu sitio.",
  "Todo en orde con «{name}».",
  "Traballo feito. Xa podes revisar «{name}».",
  "Outro menos: «{name}» rematado.",
];
let lastDone = -1;
/** Un comentario curto cando un traballo remata ben (sen repetir o anterior). */
export function trasnoDone(name: string) {
  if (get(bubble)?.kind === "warn") return;
  let i = Math.floor(Math.random() * DONE_LINES.length);
  if (i === lastDone) i = (i + 1) % DONE_LINES.length;
  lastDone = i;
  trasnoSay(tr(DONE_LINES[i], { name }), "info", 7000);
}

/** O trasno non pode estar en dous sitios: mentres voa ata o botón de empezar, o da barra agóchase. */
export const trasnoAway = writable(false);

/** Ficheiro e ferramenta á vista: os comentarios do trasno tenen que ver con eles. */
export const viewCtx = writable<{ category?: string; tool?: string; ext?: string; count?: number }>({});

/** Avance en directo do traballo da app en marcha (a lista de procesos só se refresca cada poucos segundos). */
export const liveProgress = writable<number | null>(null);

export const TIPS = [
  "Ctrl+K abre o buscador de accións.",
  "Arrastrar ficheiros á xanela é a forma máis rápida de engadilos.",
  "Coa ferramenta Seleccionar pódese mover, escalar e xirar calquera anotación.",
  "Ctrl+Z desfai o último cambio dos axustes, e Restablecer volve aos valores por defecto.",
  "Cada ficheiro lembra os seus propios axustes mentres a aplicación siga aberta.",
  "O botón central do rato move a imaxe aínda que estea activa unha ferramenta de anotación.",
  "Os ficheiros da lista pódense arrastrar para cambiarlles a orde.",
  "Se se marcan varios ficheiros do mesmo tipo, a ferramenta aplícase a todos á vez.",
  "Quitar un ficheiro da lista non o borra do disco, e pódese desfacer.",
  "O recadro de progreso da barra inferior abre a lista de procesos.",
  "O texto das imaxes pódese seleccionar e copiar coa ferramenta de texto.",
  "O historial da barra inferior permite volver ao estado de calquera acción anterior.",
  "Ctrl+O abre o selector de ficheiros.",
  "Ctrl+W quita da lista o ficheiro que se está vendo, sen borralo do disco.",
  "O que fai o trasno ao premelo pódese cambiar en Axustes.",
  "Mantendo o punteiro sobre o trasno sae un menú con accesos rápidos.",
  "Os atallos de teclado pódense cambiar en Axustes.",
  "Todo o que remata queda rexistrado no historial de procesos.",
  "Maiús + clic na lista marca todos os ficheiros entre dous.",
  "Se un proceso se cancela, non queda ningún ficheiro a medias.",
  "O buscador de accións (Ctrl+K) tamén atopa ferramentas e axustes.",
  "O número de versión da barra inferior abre as novidades.",
  "No historial da barra inferior, premer unha acción desfai ese cambio e os posteriores.",
];

// ---- comentarios segundo o ficheiro aberto e a ferramenta activa
export const CTX: Record<string, string[]> = {
  "*": ["Aquí sigo, listo para o que faga falta.", "Cando queiras, pásame outro ficheiro: non me canso.", "Se algo sae raro, un Ctrl+Z e aquí non pasou nada.", "Na barra de abaixo apunto todo o que se fai, por se hai que desfacer algo.", "Non hai présa: eu aquí sigo.", "Se tocas algo sen querer, o historial da barra de abaixo sabe volver atrás.", "Podes arrastrarme ficheiros directamente á xanela: eu encárgome do resto.", "Levo a conta de todo o que fas, pero non xulgo.", "Un trasno ordenado é un trasno feliz. Un ficheiro ordenado, tamén.", "Se algo tarda, probablemente é un vídeo. Os vídeos sempre tardan.", "Prefiro os ficheiros pequenos, pero respecto os grandes."],
  imaxe: ["O WebP adoita pesar bastante menos que o JPG coa mesma calidade.", "O PNG conserva a transparencia; o JPG non.", "O JPG perde un chisco de calidade cada vez que se garda: convén traballar sobre unha copia."],
  video: ["Un bitrate máis baixo dá ficheiros máis pequenos, ata que se nota: o truco é parar un chisco antes.", "O H.265 reduce o peso, pero non todos os reprodutores o len.", "Os vídeos entrelazados de cinta piden desentrelazado ao convertilos.", "Reducir a altura máxima a 720p aforra moito peso e apenas se nota nunha pantalla pequena."],
  audio: ["Con 128 kbps abonda para voz; para música convén 192 ou máis.", "O MP3 é o máis compatible; o FLAC garda todo sen perdas.", "Eu non xulgo o gusto musical de ninguén: só convirto.", "O WAV non leva compresión: pesa moito, pero é perfecto para editar.", "Subir o bitrate non mellora un audio que xa viña comprimido."],
  documento: ["Un PDF pesado adoita levar imaxes sen optimizar: Comprimir pode axudar moito.", "Un PDF escaneado é unha imaxe: sen OCR, o seu texto non se pode seleccionar.", "Ctrl+F busca texto dentro do PDF aberto."],
  modelo3d: ["No visor do modelo, arrastrar co rato xira a vista e a roda achega e afasta.", "Os modelos FBX e glTF ábrense co mesmo cargador do visor."],
  convert: ["Cambiar de formato nunca toca o ficheiro orixinal: sempre se garda unha copia.", "Eu non xulgo: convirto o que sexa, mentres teña solución.", "Con varios ficheiros marcados, a conversión faise en lote."],
  compress: ["En Comprimir, cada ficheiro lembra os seus axustes mentres a aplicación siga aberta.", "Estimar o tamaño antes de comprimir evita sorpresas."],
  annotate: ["A goma borra trazo a trazo; «Borrar todas as anotacións» limpa a imaxe de golpe.", "A letra, o tamaño e a cor dun texto pódense cambiar despois de escribilo.", "Cada ferramenta de debuxo lembra o seu propio groso."],
  info: ["A pestana Información amosa metadatos que o visor non ensina.", "A información dun ficheiro inclúe o seu SHA-256, que serve para comparar dous ficheiros."],
  extract: ["Extraer o son dun vídeo non modifica o vídeo orixinal."],
  mkv: ["Cambiar as pistas dun MKV non recodifica nada: só se reempaqueta."],
  merge: ["Na unión, a orde da lista é a orde final do resultado."],
  pages: ["Marcar páxinas nas miniaturas é máis rápido que escribir os números."],
  security: ["Se se perde o contrasinal dun PDF cifrado, non hai maneira de recuperalo."],
};

/** Comentarios propios dun formato concreto. */
const EXT_CTX: Record<string, string[]> = {
  pdf: ["Un PDF escaneado non ten texto seleccionable: a ferramenta de texto da imaxe pode lelo."],
  avi: ["O AVI é un contedor antigo: convertelo a MP4 adoita aforrar moito espazo.", "Os AVI vellos agochan pistas estrañas; en Pistas pódese ver o que levan."],
  mkv: ["O MKV pode levar varias pistas de audio e subtítulos: en Pistas vense todas."],
  mp4: ["O MP4 H.264 abre case en calquera sitio."],
  mov: ["Os MOV do móbil adoitan pesar moito: convertelos a MP4 ou baixar a altura máxima axuda."],
  gif: ["Un GIF pesa moito máis que o mesmo vídeo en MP4 ou WebM.", "O GIF só ten 256 cores; ao convertelo a PNG ou JPG non se gaña calidade."],
  png: ["O PNG non perde calidade ao gardarse (salvo que se comprima con perdas); o JPG e o WebP si, aínda que pesan moito menos.", "Un PNG con moita foto dentro pesa moito: en JPG ou WebP aforra bastante."],
  jpg: ["O JPG perde un chisco de calidade cada vez que se garda: convén traballar sobre unha copia."],
  jpeg: ["O JPEG perde un chisco de calidade cada vez que se garda: convén traballar sobre unha copia."],
  webp: ["O WebP pesa menos que o JPG coa mesma calidade, pero algúns programas vellos non o abren."],
  avif: ["O AVIF comprime moito máis que o JPG; para arquivar sen perdas hai o modo «Sen perdas».", "Algúns programas vellos aínda non abren AVIF: o JPG é máis universal."],
  heic: ["O HEIC das cámaras de iPhone non o abre todo o mundo: converter a JPG axuda a compartilo."],
  jxl: ["O JPEG XL pode ir sen perdas e adoita pesar menos ca un PNG."],
  wav: ["O WAV non leva compresión: pesa moito, pero é perfecto para editar."],
  mp3: ["O MP3 é o máis compatible. Pasalo a outro formato con perdas non devolve calidade."],
  flac: ["O FLAC garda todo sen perdas e pesa bastante menos que un WAV."],
  glb: ["O GLB leva o modelo e as texturas nun só ficheiro."],
  fbx: ["Os FBX e glTF ábrense co mesmo cargador do visor."],
};
/** Comentarios para cando hai varios ficheiros marcados á vez. */
const MULTI_CTX: Record<string, string[]> = {
  "*": ["Con varios ficheiros marcados, o que se axuste aplícase a todos á vez.", "Os ficheiros marcados convértense en lote, e cada un garda o seu propio resultado."],
  imaxe: ["Varias imaxes marcadas: o lado máximo axusta todas ao mesmo tamaño sen deformalas.", "Varias imaxes marcadas pódense unir nun só PDF desde Unir."],
  video: ["Varios vídeos marcados: o mesmo perfil vale para todos, e o lote tarda máis que un só.", "Os vídeos marcados pódense unir nun só desde Unir."],
  audio: ["Varios audios marcados poden unirse nun só desde Unir, na orde da lista."],
  documento: ["Varios PDF marcados poden unirse nun só desde Unir, na orde da lista."],
};

/** As últimas frases ditas: non se repite ningunha ata que pasen outras 10. */
const recent: string[] = [];
/** Un comentario ao chou, con preferencia polo que ten que ver co ficheiro e a ferramenta. */
export function pickComment(category?: string, tool?: string, ext?: string, count = 1): Bubble {
  // O máis propio primeiro: o formato concreto, a selección múltiple, a ferramenta e o tipo; o xeral só enche.
  const own = [...(EXT_CTX[(ext ?? "").toLowerCase()] ?? []), ...(count > 1 ? [...(MULTI_CTX[category ?? ""] ?? []), ...MULTI_CTX["*"]] : []), ...(CTX[tool ?? ""] ?? []), ...(CTX[category ?? ""] ?? [])].map((text) => ({ text, kind: "info" as const }));
  const general = CTX["*"].map((text) => ({ text, kind: "info" as const }));
  const tips = TIPS.map((text) => ({ text, kind: "tip" as const }));
  // Con algo á vista, o propio pesa tres veces; sen nada, só o xeral.
  const all = own.length ? [...own, ...own, ...own, ...general, ...tips] : [...general, ...general, ...tips];
  let pool = all.filter((x) => !recent.includes(x.text));
  if (!pool.length) pool = all;
  const c = pool[Math.floor(Math.random() * pool.length)];
  recent.push(c.text);
  if (recent.length > 10) recent.shift();
  return { id: 0, text: c.text, kind: c.kind };
}

// ---- axustes cambiados: o trasno conta o que se tocou
const LABEL: Record<string, string> = {
  targetExt: "o formato", quality: "a calidade", audioBitrate: "o bitrate de audio", audioKbps: "o bitrate de audio", bitrate: "o bitrate", videoKbps: "o bitrate de vídeo",
  crf: "a calidade (CRF)", profile: "o perfil", maxHeight: "a altura máxima", maxSide: "o lado máximo", resizeW: "o ancho", resizeH: "o alto", keepRatio: "manter a proporción",
  dar: "a relación de aspecto", deinterlace: "o desentrelazado", rotate: "o xiro", flipH: "o espello horizontal", flipV: "o espello vertical", grayscale: "a escala de grises",
  invert: "a inversión de cor", blur: "o desenfoque", brightness: "o brillo", contrast: "o contraste", volume: "o volume", speed: "a velocidade", pageSpec: "as páxinas",
  cropOn: "o recorte", cw: "o recorte", cx: "o recorte", cy: "o recorte", wmText: "o texto da marca", wmSize: "o tamaño da marca", wmColor: "a cor da marca",
  wmOpacity: "a opacidade da marca", wmAngle: "o xiro da marca", wmFamily: "a letra da marca", wmBold: "a negriña da marca", wmItalic: "a cursiva da marca",
  lossless: "o modo sen perdas", mode: "o modo", compat: "a compatibilidade", sizeValue: "o tamaño obxectivo", select: "a pista escollida", kind: "o modo",
  // Restaurar vídeo, Redimensionar e Xuntar
  stabilize: "a estabilización", denoise: "o ruído", sharpen: "a nitidez", deflicker: "o parpadeo", saturation: "a saturación",
  how: "o modo de axuste", width: "o ancho", height: "o alto", percent: "a porcentaxe", noUpscale: "non ampliar as imaxes pequenas", crop: "o que facer coa proporción", side: "o lado maior", lock: "manter a proporción",
  cols: "as columnas", rows: "as filas", shape: "a forma das partes", order: "a numeración",
  direction: "a dirección", align: "a igualación do tamaño", removeOverlap: "quitar tramos repetidos", gap: "o espazo entre capturas", background: "o fondo", format: "o formato",
  // Transcribir e Quitar fondo
  model: "a calidade", language: "o idioma da voz", translate: "traducir ao inglés", shortLines: "as liñas curtas", ext: "o formato", color: "a cor do fondo",
};
// Valores de texto que se amosan tal cal; para os demais amósase só o que cambiou (nunca un código interno).
const RAW_VALUE = new Set(["targetExt", "pageSpec", "wmText", "wmFamily", "dar", "maxHeight", "wmColor", "format", "ext"]);
const LEVEL_NAMES = { 0: "non", 1: "suave", 2: "normal", 3: "forte" };
const VALUE_LABEL: Record<string, Record<string, string>> = {
  mode: { quality: "calidade", bitrate: "bitrate", size: "tamaño máximo" },
  stabilize: LEVEL_NAMES, denoise: LEVEL_NAMES, sharpen: LEVEL_NAMES,
  how: { 0: "porcentaxe", 1: "píxeles" },
  crop: { 0: "recortar polo centro", 1: "estirar" },
  shape: { 0: "libre", 1: "1:1", 2: "4:5", 3: "3:4", 4: "9:16", 5: "16:9" },
  order: { 0: "por filas", 1: "por columnas" },
  format: { same: "igual que o orixinal" },
  background: { transparent: "transparente", white: "branco", black: "negro", gray: "gris neutro", color: "unha cor" },
  model: { "whisper-base": "rápida", "whisper-small": "equilibrada", "whisper-medium": "precisa" },
  language: { auto: "detectar" },
  direction: { vertical: "unha debaixo doutra", horizontal: "unha ao carón doutra" },
  align: { narrowest: "á máis pequena", widest: "á máis grande" },
};
export function describeForm(before: Record<string, any>, after: Record<string, any>, restore?: () => void) {
  const seen = new Set<string>();
  for (const k of Object.keys(after)) {
    if (before[k] === after[k] || !LABEL[k] || seen.has(LABEL[k])) continue;
    const v = after[k];
    if (v === "" || v === null || v === undefined || typeof v === "object") continue;
    seen.add(LABEL[k]);
    const what = tr(LABEL[k]);
    if (typeof v === "boolean") noteHere(v ? "O trasno activou {what}" : "O trasno desactivou {what}", { what }, restore);
    else if (VALUE_LABEL[k]?.[v]) noteHere("O trasno cambiou {what} a {value}", { what, value: tr(VALUE_LABEL[k][v]) }, restore);
    else if (typeof v === "number" || RAW_VALUE.has(k)) noteHere("O trasno cambiou {what} a {value}", { what, value: k === "targetExt" || k === "format" || k === "ext" ? String(v).toUpperCase() : String(v) }, restore);
    else noteHere("O trasno cambiou {what}", { what }, restore);
    if (seen.size >= 2) break;
  }
  if (!seen.size && Object.keys(after).some((k) => before[k] !== after[k])) noteHere("O trasno cambiou un axuste", undefined, restore);
}
