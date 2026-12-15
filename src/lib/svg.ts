// SVG a imaxe: o propio visor (WebView) debuxa o SVG nun lenzo co tamaño pedido e saen os bytes en PNG, JPG ou WebP.
import { tr } from "./i18n";

const UNITS: Record<string, number> = { px: 1, pt: 4 / 3, pc: 16, mm: 96 / 25.4, cm: 96 / 2.54, in: 96, em: 16, ex: 8 };
export const SVG_MAX_SIDE = 16000;

function lengthPx(v: string | null): number {
  if (!v || v.trim().endsWith("%")) return 0;
  const m = v.trim().match(/^([0-9.]+(?:e[-+]?\d+)?)\s*([a-z]*)$/i);
  if (!m) return 0;
  const n = parseFloat(m[1]) * (UNITS[m[2].toLowerCase()] ?? 1);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

function parse(text: string): { doc: Document; root: Element } {
  const doc = new DOMParser().parseFromString(text, "image/svg+xml");
  const root = doc.documentElement;
  if (!root || root.localName.toLowerCase() !== "svg" || doc.querySelector("parsererror")) throw new Error(tr("O ficheiro non é un SVG válido."));
  return { doc, root };
}

/** Tamaño natural do SVG en píxeles: o das súas medidas, ou o do seu `viewBox`. */
export function svgSize(text: string): { w: number; h: number } {
  const { root } = parse(text);
  const vb = (root.getAttribute("viewBox") ?? "").trim().split(/[\s,]+/).map(Number);
  const vbOk = vb.length === 4 && vb[2] > 0 && vb[3] > 0;
  let w = lengthPx(root.getAttribute("width"));
  let h = lengthPx(root.getAttribute("height"));
  if (!w && !h && vbOk) [w, h] = [vb[2], vb[3]];
  else if (w && !h) h = vbOk ? (w * vb[3]) / vb[2] : w;
  else if (h && !w) w = vbOk ? (h * vb[2]) / vb[3] : h;
  return { w: Math.round(w || 512), h: Math.round(h || 512) };
}

export interface Rasterized {
  blob: Blob;
  width: number;
  height: number;
  /** Reduciuse máis do pedido por non pasar de `maxArea`. */
  capped: boolean;
}

/** Debuxa o SVG con ese ancho (a altura segue a proporción). `bg`: cor de fondo, ou null para deixalo transparente.
 * `maxArea`: píxeles máximos (os navegadores móbiles non aguantan un lenzo moi grande). */
export async function rasterizeSvg(text: string, width: number, mime: "image/png" | "image/jpeg" | "image/webp", bg: string | null, quality = 0.92, maxArea = Infinity): Promise<Rasterized> {
  const natural = svgSize(text);
  let w = Math.max(1, Math.min(SVG_MAX_SIDE, Math.round(width)));
  let h = Math.max(1, Math.min(SVG_MAX_SIDE, Math.round((w * natural.h) / natural.w)));
  let capped = false;
  if (w * h > maxArea) {
    const k = Math.sqrt(maxArea / (w * h));
    w = Math.max(1, Math.floor(w * k));
    h = Math.max(1, Math.floor(h * k));
    capped = true;
  }
  const { root } = parse(text);
  if (!root.getAttribute("viewBox")) root.setAttribute("viewBox", `0 0 ${natural.w} ${natural.h}`);
  root.setAttribute("width", String(w));
  root.setAttribute("height", String(h));
  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(root)], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.src = url;
    try {
      await img.decode();
    } catch {
      throw new Error(tr("Non puiden debuxar o SVG: ten algo que o visor non entende."));
    }
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d")!;
    if (bg) {
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
    }
    ctx.drawImage(img, 0, 0, w, h);
    const blob: Blob = await new Promise((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error(tr("Non puiden debuxar o SVG: ten algo que o visor non entende.")))), mime, quality));
    return { blob, width: w, height: h, capped };
  } finally {
    URL.revokeObjectURL(url);
  }
}
