// Editar texto de PDF (ver docs/edicion-pdf.md): escoller un texto co rato, adiviñar o seu aspecto e calcular onde se escribe o novo.
// Todo en puntos da páxina tal como se ve (orixe arriba á esquerda), igual que o motor.

import type * as pdfjs from "pdfjs-dist";
import { cellsOf, type Cell, type Line, type PageText } from "./pdfText";

/** A liña base cae a esta fracción do tamaño por debaixo do centro da caixa dunha liña. O motor e o visor usan a mesma. */
export const BASELINE_K = 0.28;
/** Caixa dunha liña ao escoller un texto: de 0,78 do tamaño por riba da liña base a 0,22 por debaixo (só toca esa liña). */
export const ASC = 0.78;
export const DESC = 0.22;

export type Align = "left" | "center" | "right";

export interface Pick {
  /** Zona en puntos. */
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
  size: number;
  /** Distancia entre liñas base (0 = unha soa liña). */
  leading: number;
  /** Identificador interno de pdf.js da primeira letra. */
  font?: string;
}

/** O texto (cela) que hai baixo un punto, ou null. */
export function pickAt(page: PageText, x: number, y: number): Pick | null {
  for (const line of page.lines) {
    if (y < line.y - line.size * 0.9 || y > line.y + line.size * 0.3) continue;
    for (const c of cellsOf(line)) {
      if (x >= c.x0 - 1.5 && x <= c.x1 + 1.5) return fromCell(line, c);
    }
  }
  return null;
}

function fromCell(line: Line, c: Cell): Pick {
  const size = c.items[0]?.size ?? line.size;
  return { x: c.x0, y: line.y - ASC * size, w: c.x1 - c.x0, h: size, text: c.text, size, leading: 0, font: c.items[0]?.font };
}

/** O texto que hai dentro dunha zona arrastrada: as letras (medidas polo reparto do fragmento) cuxo centro cae dentro. Chega para
 *  encher o campo; o que se quita de verdade di o motor. Se hai unha soa liña, a caixa axústase en vertical a ela. */
export function pickIn(page: PageText, zone: { x: number; y: number; w: number; h: number }): Pick | null {
  const rows: { line: Line; text: string; x0: number; x1: number }[] = [];
  for (const line of page.lines) {
    const top = line.y - ASC * line.size;
    const bottom = line.y + DESC * line.size;
    const overlap = Math.min(bottom, zone.y + zone.h) - Math.max(top, zone.y);
    if (overlap < (bottom - top) * 0.4) continue;
    let a = -1;
    let b = -1;
    for (let i = 0; i < line.text.length; i++) {
      const mid = (line.xs[i] + line.xs[i + 1]) / 2;
      if (mid >= zone.x && mid <= zone.x + zone.w) {
        if (a < 0) a = i;
        b = i;
      }
    }
    if (a < 0) continue;
    rows.push({ line, text: line.text.slice(a, b + 1), x0: line.xs[a], x1: line.xs[b + 1] });
  }
  if (!rows.length) return null;
  const first = rows[0].line;
  const last = rows[rows.length - 1].line;
  const size = first.size;
  const leading = rows.length > 1 ? (last.y - first.y) / (rows.length - 1) : 0;
  const top = first.y - ASC * size;
  const bottom = last.y + DESC * last.size;
  return { x: zone.x, y: top, w: zone.w, h: bottom - top, text: rows.map((r) => r.text.trim()).join("\n"), size, leading, font: first.items[0]?.font };
}

/** Onde cae o texto dentro da zona: X (esquerda, centro ou dereita da zona segundo o aliñado) e liña base da primeira liña. O texto
 *  colócase centrado en vertical dentro da zona (unha liña de caixa estándar queda na súa liña base orixinal). */
export function layout(zone: { x: number; y: number; w: number; h: number }, lines: number, size: number, leading: number, align: Align) {
  const lead = leading > 0 ? leading : size * 1.2;
  const baseline = zone.y + (zone.h - (lines - 1) * lead) / 2 + BASELINE_K * size;
  const x = align === "center" ? zone.x + zone.w / 2 : align === "right" ? zone.x + zone.w : zone.x;
  return { x, baseline, lead };
}

// ------------------------------------------------------------------ letras

export interface Guess {
  family: string;
  bold: boolean;
  italic: boolean;
}

const norm = (s: string) => s.replace(/^[A-Z]{6}\+/, "").toLowerCase().replace(/[^a-z0-9]/g, "");

/** A letra máis parecida á do PDF: unha do sistema co mesmo nome ou, se non, a estándar (sen serifa, con serifa ou monoespazada). */
export function guessFont(name: string | undefined, generic: string | undefined, families: string[]): Guess {
  const raw = (name ?? "").replace(/^[A-Z]{6}\+/, "");
  const low = raw.toLowerCase();
  const bold = /bold|black|heavy|demi|semibold|negrita/.test(low);
  const italic = /italic|oblique|cursiva|kursiv/.test(low);
  const base = norm(raw);
  let best = "";
  for (const f of families) {
    const nf = norm(f);
    if (nf && base.startsWith(nf) && nf.length > norm(best).length) best = f;
  }
  if (best) return { family: `sys:${best}`, bold, italic };
  if (generic === "monospace" || /courier|mono|consolas|lucidaconsole|typewriter/.test(base)) return { family: "Courier", bold, italic };
  if (generic === "serif" || /times|georgia|garamond|cambria|palatino|bookman|minion|serif(?!.*sans)/.test(base)) return { family: "Times", bold, italic };
  return { family: "Helvetica", bold, italic };
}

/** Nome da letra dunha páxina (despois de cargala): «ABCDEF+Calibri-Bold». */
export async function fontNameOf(page: pdfjs.PDFPageProxy, id: string | undefined): Promise<string | undefined> {
  if (!id) return undefined;
  try {
    await page.getOperatorList();
    return page.commonObjs.has(id) ? (page.commonObjs.get(id) as { name?: string }).name : undefined;
  } catch {
    return undefined;
  }
}

// ------------------------------------------------------------------ cores

const hex = (r: number, g: number, b: number) => `#${[r, g, b].map((n) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0")).join("")}`;

/** Debuxa a páxina e le a zona: o fondo (a cor máis frecuente) e a cor do texto (a que máis se afasta do fondo). */
export async function sampleColors(page: pdfjs.PDFPageProxy, zone: { x: number; y: number; w: number; h: number }): Promise<{ bg: string; fg: string }> {
  const scale = 2;
  const vp = page.getViewport({ scale });
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(vp.width));
  canvas.height = Math.max(1, Math.round(vp.height));
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  try {
    await page.render({ canvasContext: ctx, viewport: vp }).promise;
    const x = Math.max(0, Math.floor(zone.x * scale));
    const y = Math.max(0, Math.floor(zone.y * scale));
    const w = Math.max(1, Math.min(canvas.width - x, Math.ceil(zone.w * scale)));
    const h = Math.max(1, Math.min(canvas.height - y, Math.ceil(zone.h * scale)));
    const d = ctx.getImageData(x, y, w, h).data;
    const count = new Map<number, number>();
    for (let i = 0; i < d.length; i += 4) {
      const k = ((d[i] >> 3) << 10) | ((d[i + 1] >> 3) << 5) | (d[i + 2] >> 3);
      count.set(k, (count.get(k) ?? 0) + 1);
    }
    let topKey = 0;
    let top = -1;
    for (const [k, n] of count) if (n > top) ((top = n), (topKey = k));
    // O fondo: a media dos píxeles que caen no mesmo cubo.
    let br = 0, bgc = 0, bb = 0, bn = 0;
    for (let i = 0; i < d.length; i += 4) {
      const k = ((d[i] >> 3) << 10) | ((d[i + 1] >> 3) << 5) | (d[i + 2] >> 3);
      if (k === topKey) ((br += d[i]), (bgc += d[i + 1]), (bb += d[i + 2]), bn++);
    }
    const bg: [number, number, number] = [br / bn, bgc / bn, bb / bn];
    const dist = (i: number) => Math.hypot(d[i] - bg[0], d[i + 1] - bg[1], d[i + 2] - bg[2]);
    let max = 0;
    for (let i = 0; i < d.length; i += 4) max = Math.max(max, dist(i));
    let fg = "#000000";
    if (max > 60) {
      let r = 0, g = 0, b = 0, n = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (dist(i) >= max * 0.8) ((r += d[i]), (g += d[i + 1]), (b += d[i + 2]), n++);
      }
      fg = hex(r / n, g / n, b / n);
    }
    return { bg: hex(...bg), fg };
  } finally {
    canvas.width = canvas.height = 0;
  }
}

// ------------------------------------------------------------------ letras que o PDF pode escribir

const CP1252_HIGH = [0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178];

/** As letras do texto que o PDF non pode escribir cunha letra normal (Latin-1 e a puntuación de Windows-1252), sen repetir. */
export function unsupportedChars(text: string): string[] {
  const bad = new Set<string>();
  for (const ch of text) {
    const u = ch.codePointAt(0)!;
    if (ch === "\n" || ch === "\r" || ch === "\t") continue;
    if ((u >= 0x20 && u <= 0x7e) || (u >= 0xa0 && u <= 0xff) || (u !== 0 && CP1252_HIGH.includes(u))) continue;
    bad.add(ch);
  }
  return [...bad];
}
