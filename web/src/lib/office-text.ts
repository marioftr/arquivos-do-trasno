/**
 * Documentos de Office (DOCX, ODT, PPTX, ODP, XLSX, ODS) lidos como texto no navegador, sen Office. É a mesma idea (e o mesmo
 * resultado) que `crates/trasno-engine/src/office_text.rs` na app: só o texto e a súa orde (títulos, énfase, listas, táboas,
 * diapositivas con notas, follas de cálculo), sen maquetación, imaxes nin estilos.
 */
import { UserError } from "./files";
import { tr } from "@app/lib/i18n";

export const DOC_EXTS = ["docx", "docm", "odt", "pptx", "pptm", "ppsx", "odp"];
export const SHEET_EXTS = ["xlsx", "xlsm", "ods"];
export const TEXT_EXTS = [...DOC_EXTS, ...SHEET_EXTS];

// ------------------------------------------------------------------ modelo

type Kind = "heading" | "para" | "item" | "quote";
interface Run {
  t: string;
  em: boolean;
  strong: boolean;
}
export interface Block {
  kind: Kind;
  level: number;
  runs: Run[];
}
export interface Chapter {
  title: string;
  blocks: Block[];
}
export interface Doc {
  title: string;
  author: string;
  language: string;
  chapters: Chapter[];
}
export interface Sheet {
  name: string;
  rows: string[][];
}

const plain = (b: Block) => b.runs.map((r) => r.t).join("");
const mdEsc = (t: string) => t.replace(/\\/g, "\\\\").replace(/\*/g, "\\*");

/** Markdown dun bloque: a énfase pégase ao texto (os espazos das beiras quedan fóra das marcas). */
function md(b: Block): string {
  return b.runs
    .map((r) => {
      if (!r.em && !r.strong) return mdEsc(r.t);
      const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(r.t)!;
      if (!m[2]) return r.t;
      const mark = r.em && r.strong ? "***" : r.strong ? "**" : "*";
      return `${m[1]}${mark}${mdEsc(m[2])}${mark}${m[3]}`;
    })
    .join("");
}

/** Un bloque a partir de anacos de texto: xunta os do mesmo estilo, colapsa espazos e quita os das beiras. Baleiro → null. */
function block(kind: Kind, level: number, runs: Run[]): Block | null {
  const out: Run[] = [];
  for (const r of runs) {
    const t = r.t.replace(/[^\S\n]+/g, " ").replace(/ ?\n ?/g, "\n");
    if (!t) continue;
    const last = out[out.length - 1];
    if (last && last.em === r.em && last.strong === r.strong) last.t += t;
    else out.push({ t, em: r.em, strong: r.strong });
  }
  while (out.length && out[0].t.trimStart() === "") out.shift();
  while (out.length && out[out.length - 1].t.trimEnd() === "") out.pop();
  if (!out.length) return null;
  out[0].t = out[0].t.trimStart();
  out[out.length - 1].t = out[out.length - 1].t.trimEnd();
  const b: Block = { kind, level, runs: out };
  return plain(b).trim() ? b : null;
}

const norm = (s: string) => s.split(/\s+/).filter(Boolean).join(" ");

/** Fila de táboa: as celas separadas por « | ». */
function rowBlock(cells: Run[][]): Block | null {
  if (cells.every((c) => !c.map((r) => r.t).join("").trim())) return null;
  const runs: Run[] = [];
  cells.forEach((c, i) => {
    if (i) runs.push({ t: " | ", em: false, strong: false });
    runs.push(...c);
  });
  return block("para", 0, runs);
}

const cellRuns = (blocks: Block[]): Run[] => {
  const out: Run[] = [];
  blocks.forEach((b, i) => {
    if (i) out.push({ t: " ", em: false, strong: false });
    out.push(...b.runs.map((r) => ({ ...r, t: r.t.replace(/\n/g, " ") })));
  });
  return out;
};

/** Capítulos a partir dos bloques: abre un capítulo cada título do nivel máis alto que haxa. */
function chaptersFrom(blocks: Block[]): Chapter[] {
  const heads = blocks.filter((b) => b.kind === "heading").map((b) => b.level);
  if (!heads.length) return blocks.length ? [{ title: "", blocks }] : [];
  const min = Math.min(...heads);
  const out: Chapter[] = [];
  let cur: Chapter = { title: "", blocks: [] };
  for (const b of blocks) {
    if (b.kind === "heading" && b.level === min) {
      if (cur.blocks.length) out.push(cur);
      cur = { title: plain(b), blocks: [b] };
    } else cur.blocks.push(b);
  }
  if (cur.blocks.length) out.push(cur);
  return out;
}

function dropTitleEcho(d: Doc) {
  const t = d.title.trim().toLowerCase();
  const c = d.chapters[0];
  if (!t || !c) return;
  if (c.blocks[0]?.kind === "heading" && plain(c.blocks[0]).trim().toLowerCase() === t) {
    c.blocks.shift();
    c.title = "";
  }
  if (!c.blocks.length) d.chapters.shift();
}

// ------------------------------------------------------------------ ZIP (só ler; e escribir sen comprimir)

type Zip = Map<string, { method: number; csize: number; offset: number }> & { data?: Uint8Array };

const MAX_ENTRY = 256 << 20;
const u16 = (b: Uint8Array, o: number) => b[o] | (b[o + 1] << 8);
const u32 = (b: Uint8Array, o: number) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (b[o + 3] << 24)) >>> 0;

const NOT_PACKAGE = () => new UserError(tr("O ficheiro non é un paquete válido: está estragado ou non é do formato que di a extensión."));
const LOCKED = () => new UserError(tr("Este documento ten contrasinal ou está nun formato antigo (DOC, XLS, PPT): só se len os DOCX, XLSX, PPTX e OpenDocument sen contrasinal."));

function openZip(data: Uint8Array): Zip {
  if (data.length >= 8 && u32(data, 0) === 0xe011cfd0 && u32(data, 4) === 0xe11ab1a1) throw LOCKED();
  let end = -1;
  for (let i = data.length - 22; i >= Math.max(0, data.length - 22 - 65535); i--) {
    if (u32(data, i) === 0x06054b50) {
      end = i;
      break;
    }
  }
  if (end < 0) throw NOT_PACKAGE();
  const count = u16(data, end + 10);
  let p = u32(data, end + 16);
  const z = new Map() as Zip;
  z.data = data;
  const dec = new TextDecoder();
  for (let i = 0; i < count; i++) {
    if (p + 46 > data.length || u32(data, p) !== 0x02014b50) throw NOT_PACKAGE();
    const method = u16(data, p + 10);
    const csize = u32(data, p + 20);
    const nlen = u16(data, p + 28);
    const elen = u16(data, p + 30);
    const clen = u16(data, p + 32);
    const offset = u32(data, p + 42);
    z.set(dec.decode(data.subarray(p + 46, p + 46 + nlen)), { method, csize, offset });
    p += 46 + nlen + elen + clen;
  }
  return z;
}

async function entry(z: Zip, name: string): Promise<Uint8Array | null> {
  const e = z.get(name);
  const data = z.data;
  if (!e || !data) return null;
  if (e.offset + 30 > data.length || u32(data, e.offset) !== 0x04034b50) throw NOT_PACKAGE();
  const start = e.offset + 30 + u16(data, e.offset + 26) + u16(data, e.offset + 28);
  const raw = data.subarray(start, start + e.csize);
  if (e.method === 0) return raw;
  if (e.method !== 8) throw NOT_PACKAGE();
  const out = await new Response(new Blob([raw]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).arrayBuffer();
  if (out.byteLength > MAX_ENTRY) throw NOT_PACKAGE();
  return new Uint8Array(out);
}

async function xml(z: Zip, name: string): Promise<Element | null> {
  const b = await entry(z, name);
  if (!b) return null;
  let text: string;
  if (b[0] === 0xff && b[1] === 0xfe) text = new TextDecoder("utf-16le").decode(b);
  else if (b[0] === 0xfe && b[1] === 0xff) text = new TextDecoder("utf-16be").decode(b);
  else text = new TextDecoder().decode(b);
  const doc = new DOMParser().parseFromString(text.replace(/^\ufeff/, ""), "application/xml");
  if (doc.getElementsByTagName("parsererror").length) throw NOT_PACKAGE();
  return doc.documentElement;
}

// ------------------------------------------------------------------ DOM

const kids = (e: Element) => Array.from(e.children);
const ln = (e: Element) => e.localName;
/** Valor dun atributo polo nome sen prefixo. */
function at(e: Element, name: string): string | null {
  for (const a of Array.from(e.attributes)) if (a.localName === name) return a.value;
  return null;
}
const R_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const kid = (e: Element, name: string) => kids(e).find((c) => ln(c) === name) ?? null;
const desc = (e: Element, name: string) => Array.from(e.getElementsByTagNameNS("*", name));

function joinPath(dir: string, target: string): string {
  if (target.startsWith("/")) return target.slice(1);
  const parts = dir.split("/").filter(Boolean);
  for (const p of target.split("/")) {
    if (p === "..") parts.pop();
    else if (p && p !== ".") parts.push(p);
  }
  return parts.join("/");
}

async function rels(z: Zip, path: string): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  const root = await xml(z, path);
  if (!root) return out;
  const dir = path.split("_rels/")[0];
  for (const r of desc(root, "Relationship")) {
    const id = at(r, "Id");
    const target = at(r, "Target");
    if (id && target) out.set(id, joinPath(dir, target));
  }
  return out;
}

async function meta(z: Zip, odf: boolean, stem: string): Promise<{ title: string; author: string; language: string }> {
  const root = await xml(z, odf ? "meta.xml" : "docProps/core.xml");
  const get = (n: string) => (root ? norm(desc(root, n)[0]?.textContent ?? "") : "");
  return { title: get("title") || stem, author: get("creator"), language: get("language") };
}

// ------------------------------------------------------------------ DOCX

type Styles = Map<string, { name: string; based: string | null }>;

async function docxStyles(z: Zip): Promise<Styles> {
  const out: Styles = new Map();
  const root = await xml(z, "word/styles.xml");
  if (!root) return out;
  for (const s of desc(root, "style")) {
    const id = at(s, "styleId");
    if (id) out.set(id, { name: (at(kid(s, "name") ?? s, "val") ?? "").toLowerCase(), based: kid(s, "basedOn") ? at(kid(s, "basedOn")!, "val") : null });
  }
  return out;
}

function styleKind(id: string, styles: Styles): [Kind, number] {
  let cur: string | null = id;
  for (let i = 0; i < 6 && cur; i++) {
    const s = styles.get(cur);
    const name = (s ? s.name : cur.toLowerCase()).replace(/[_-]/g, " ");
    const m = /^heading\s*(\d+)$/.exec(name.trim());
    if (m) return ["heading", Math.min(6, Math.max(1, Number(m[1])))];
    if (name === "title") return ["heading", 1];
    if (["quote", "intense quote", "block text"].includes(name)) return ["quote", 0];
    if (/^list (paragraph|bullet|number)/.test(name)) return ["item", 0];
    cur = s?.based ?? null;
  }
  return ["para", 0];
}

const on = (e: Element) => !["0", "false", "off", "none"].includes(at(e, "val") ?? "");

function docxRuns(el: Element, out: Run[]) {
  for (const c of kids(el)) {
    switch (ln(c)) {
      case "r": {
        const rpr = kid(c, "rPr");
        let em = false;
        let strong = false;
        if (rpr) for (const p of kids(rpr)) {
          if (["b", "bCs"].includes(ln(p))) strong = on(p);
          if (["i", "iCs"].includes(ln(p))) em = on(p);
        }
        for (const x of kids(c)) {
          const n = ln(x);
          if (n === "t") out.push({ t: x.textContent ?? "", em, strong });
          else if (n === "tab") out.push({ t: " ", em, strong });
          else if ((n === "br" || n === "cr") && at(x, "type") !== "page") out.push({ t: "\n", em, strong });
          else if (n === "noBreakHyphen") out.push({ t: "-", em, strong });
        }
        break;
      }
      case "hyperlink": case "ins": case "smartTag": case "fldSimple": case "sdt": case "sdtContent": case "moveTo": case "customXml":
        docxRuns(c, out);
        break;
    }
  }
}

function docxBlocks(el: Element, styles: Styles, out: Block[]) {
  for (const c of kids(el)) {
    switch (ln(c)) {
      case "p": {
        const ppr = kid(c, "pPr");
        let [kind, level] = ["para", 0] as [Kind, number];
        let numbered = false;
        if (ppr) {
          const st = kid(ppr, "pStyle");
          if (st) [kind, level] = styleKind(at(st, "val") ?? "", styles);
          const ol = kid(ppr, "outlineLvl");
          const n = ol ? Number(at(ol, "val")) : NaN;
          if (kind === "para" && Number.isInteger(n) && n >= 0 && n < 9) [kind, level] = ["heading", Math.min(6, n + 1)];
          const num = kid(ppr, "numPr");
          const id = num ? kid(num, "numId") : null;
          numbered = !!id && at(id, "val") !== "0";
        }
        const runs: Run[] = [];
        docxRuns(c, runs);
        const b = block(numbered && kind === "para" ? "item" : kind, level, runs);
        if (b) out.push(b);
        break;
      }
      case "tbl":
        for (const tr_ of kids(c).filter((x) => ln(x) === "tr")) {
          const cells = kids(tr_).filter((x) => ln(x) === "tc").map((tc) => {
            const inner: Block[] = [];
            docxBlocks(tc, styles, inner);
            return cellRuns(inner);
          });
          const b = rowBlock(cells);
          if (b) out.push(b);
        }
        break;
      case "sdt": case "sdtContent": case "customXml": case "ins": case "moveTo": case "smartTag":
        docxBlocks(c, styles, out);
        break;
    }
  }
}

async function readDocx(z: Zip, stem: string): Promise<Doc> {
  const root = await xml(z, "word/document.xml");
  if (!root) throw new UserError(tr("Este DOCX non ten texto que ler."));
  const blocks: Block[] = [];
  docxBlocks(kid(root, "body") ?? root, await docxStyles(z), blocks);
  const m = await meta(z, false, stem);
  const d: Doc = { ...m, chapters: chaptersFrom(blocks) };
  dropTitleEcho(d);
  return d;
}

// ------------------------------------------------------------------ OpenDocument (ODT e ODP)

function odfStyles(root: Element): Map<string, { em: boolean; strong: boolean }> {
  const out = new Map<string, { em: boolean; strong: boolean }>();
  for (const s of desc(root, "style")) {
    const name = at(s, "name");
    const tp = kids(s).find((x) => ln(x) === "text-properties");
    if (!name || !tp) continue;
    const w = at(tp, "font-weight") ?? "";
    const strong = w === "bold" || Number(w) >= 600;
    const em = ["italic", "oblique"].includes(at(tp, "font-style") ?? "");
    if (em || strong) out.set(name, { em, strong });
  }
  return out;
}

const SKIP = new Set(["note", "annotation", "tracked-changes", "annotation-end"]);

function odfInline(el: Element, styles: ReturnType<typeof odfStyles>, out: Run[], em: boolean, strong: boolean) {
  for (const n of Array.from(el.childNodes)) {
    if (n.nodeType === 3) {
      out.push({ t: n.nodeValue ?? "", em, strong });
      continue;
    }
    if (n.nodeType !== 1) continue;
    const c = n as Element;
    const name = ln(c);
    if (SKIP.has(name) || name === "frame") continue;
    if (name === "s") out.push({ t: " ".repeat(Math.min(200, Number(at(c, "c")) || 1)), em, strong });
    else if (name === "tab") out.push({ t: " ", em, strong });
    else if (name === "line-break") out.push({ t: "\n", em, strong });
    else if (name === "span") {
      const s = styles.get(at(c, "style-name") ?? "");
      odfInline(c, styles, out, em || !!s?.em, strong || !!s?.strong);
    } else odfInline(c, styles, out, em, strong);
  }
}

interface OdfBlock {
  block: Block;
  page: number;
  title: boolean;
  notes: boolean;
}

function odfWalk(root: Element): OdfBlock[] {
  const styles = odfStyles(root);
  const out: OdfBlock[] = [];
  const st = { page: 0, list: 0, notes: 0, frames: [] as string[] };
  const HIDE = ["page-number", "footer", "date-time", "header"];
  const para = (c: Element) => {
    const heading = ln(c) === "h";
    const runs: Run[] = [];
    odfInline(c, styles, runs, false, false);
    let kind: Kind = "para";
    let level = 0;
    if (heading) [kind, level] = ["heading", Math.min(6, Math.max(1, Number(at(c, "outline-level")) || 1))];
    else {
      const sn = (at(c, "style-name") ?? "").toLowerCase();
      if (sn.includes("quotation") || sn.startsWith("quote")) kind = "quote";
    }
    if (kind === "para" && st.list > 0) kind = "item";
    else if (kind === "para" && st.notes > 0) kind = "quote";
    return block(kind, level, runs);
  };
  const walk = (el: Element) => {
    for (const c of kids(el)) {
      const name = ln(c);
      if (SKIP.has(name)) continue;
      if (name === "h" || name === "p") {
        if (st.frames.some((f) => HIDE.includes(f))) continue;
        const b = para(c);
        if (b) out.push({ block: b, page: st.page, title: st.frames.includes("title"), notes: st.notes > 0 });
      } else if (name === "table") {
        for (const row of odfRows(c)) {
          const cells = kids(row).filter((x) => ["table-cell", "covered-table-cell"].includes(ln(x))).map((cell) => {
            const saved = out.length;
            const l = st.list;
            walk(cell);
            const inner = out.splice(saved).map((x) => x.block);
            st.list = l;
            return cellRuns(inner);
          });
          const b = rowBlock(cells);
          if (b) out.push({ block: b, page: st.page, title: false, notes: false });
        }
      } else if (name === "page") {
        st.page++;
        walk(c);
      } else if (name === "notes") {
        st.notes++;
        walk(c);
        st.notes--;
      } else if (name === "frame") {
        st.frames.push(at(c, "class") ?? "");
        walk(c);
        st.frames.pop();
      } else if (name === "list") {
        st.list++;
        walk(c);
        st.list--;
      } else walk(c);
    }
  };
  const body = desc(root, "body")[0] ?? root;
  walk(body);
  return out;
}

function odfRows(table: Element): Element[] {
  const out: Element[] = [];
  const go = (e: Element) => {
    for (const c of kids(e)) {
      if (ln(c) === "table-row") out.push(c);
      else if (["table-row-group", "table-header-rows", "table-rows"].includes(ln(c))) go(c);
    }
  };
  go(table);
  return out;
}

async function readOdt(z: Zip, stem: string): Promise<Doc> {
  const root = await xml(z, "content.xml");
  if (!root) throw new UserError(tr("Este ODT non ten texto que ler."));
  const blocks = odfWalk(root).map((b) => b.block);
  const d: Doc = { ...(await meta(z, true, stem)), chapters: chaptersFrom(blocks) };
  dropTitleEcho(d);
  return d;
}

function slideChapter(n: number, title: string[], body: Block[]): Chapter | null {
  if (!body.length && !title.length) return null;
  const t = norm(title.join(" "));
  const blocks: Block[] = [];
  if (t) blocks.push({ kind: "heading", level: 1, runs: [{ t, em: false, strong: false }] });
  blocks.push(...body);
  return { title: t || String(n), blocks };
}

async function readOdp(z: Zip, stem: string): Promise<Doc> {
  const root = await xml(z, "content.xml");
  if (!root) throw new UserError(tr("Este ODP non ten texto que ler."));
  const all = odfWalk(root);
  const pages = Math.max(0, ...all.map((b) => b.page));
  const chapters: Chapter[] = [];
  for (let p = 1; p <= pages; p++) {
    const title: string[] = [];
    const body: Block[] = [];
    for (const b of all.filter((x) => x.page === p)) {
      if (b.title && !b.notes) title.push(plain(b.block).replace(/\n/g, " "));
      else body.push(b.block);
    }
    const c = slideChapter(p, title, body);
    if (c) chapters.push(c);
  }
  return { ...(await meta(z, true, stem)), chapters };
}

// ------------------------------------------------------------------ PPTX

async function slidePaths(z: Zip): Promise<string[]> {
  const out: string[] = [];
  const map = await rels(z, "ppt/_rels/presentation.xml.rels");
  const pres = await xml(z, "ppt/presentation.xml");
  if (pres) for (const s of desc(pres, "sldId")) {
    const p = map.get(s.getAttributeNS(R_NS, "id") ?? "");
    if (p) out.push(p);
  }
  if (!out.length) {
    const found = [...z.keys()].map((n) => ({ n, k: /^ppt\/slides\/slide(\d+)\.xml$/.exec(n) })).filter((x) => x.k).sort((a, b) => Number(a.k![1]) - Number(b.k![1]));
    out.push(...found.map((x) => x.n));
  }
  return out;
}

function pptxShapes(root: Element, notesPage: boolean): { title: string[]; body: Block[] } {
  const title: string[] = [];
  const body: Block[] = [];
  const paragraphs = (tx: Element, kind: string, into: (b: Block) => void) => {
    const hide = ["sldNum", "ftr", "dt", "hdr", "sldImg"].includes(kind);
    const want = notesPage ? kind === "body" : !hide;
    for (const p of kids(tx).filter((x) => ln(x) === "p")) {
      const runs: Run[] = [];
      for (const r of kids(p)) {
        if (ln(r) === "r") {
          const rpr = kid(r, "rPr");
          const t = kid(r, "t");
          if (t) runs.push({ t: t.textContent ?? "", strong: !!rpr && at(rpr, "b") === "1", em: !!rpr && at(rpr, "i") === "1" });
        } else if (ln(r) === "br") runs.push({ t: "\n", em: false, strong: false });
      }
      const ppr = kid(p, "pPr");
      let item = !!ppr && Number(at(ppr, "lvl")) > 0;
      if (ppr) for (const x of kids(ppr)) {
        if (["buChar", "buAutoNum"].includes(ln(x))) item = true;
        else if (ln(x) === "buNone") item = false;
      }
      const b = block(item ? "item" : "para", 0, runs);
      if (b && want) into(b);
    }
  };
  const walk = (el: Element) => {
    for (const c of kids(el)) {
      const n = ln(c);
      if (n === "grpSp") walk(c);
      else if (n === "sp") {
        const ph = desc(c, "ph")[0];
        const kind = ph ? at(ph, "type") ?? "body" : "";
        const tx = kid(c, "txBody");
        if (tx) paragraphs(tx, kind, (b) => (!notesPage && (kind === "title" || kind === "ctrTitle") ? title.push(plain(b).replace(/\n/g, " ")) : body.push(b)));
      } else if (n === "graphicFrame") {
        for (const t of desc(c, "tbl")) for (const row of kids(t).filter((x) => ln(x) === "tr")) {
          const cells = kids(row).filter((x) => ln(x) === "tc").map((tc) => {
            const inner: Block[] = [];
            const tx = kid(tc, "txBody");
            if (tx) paragraphs(tx, "", (b) => inner.push(b));
            return cellRuns(inner);
          });
          const b = rowBlock(cells);
          if (b && !notesPage) body.push(b);
        }
      }
    }
  };
  const tree = desc(root, "spTree")[0];
  if (tree) walk(tree);
  return { title, body };
}

async function readPptx(z: Zip, stem: string): Promise<Doc> {
  const slides = await slidePaths(z);
  if (!slides.length) throw new UserError(tr("Esta presentación non ten diapositivas que ler."));
  const chapters: Chapter[] = [];
  for (let i = 0; i < slides.length; i++) {
    const root = await xml(z, slides[i]);
    if (!root) continue;
    const { title, body } = pptxShapes(root, false);
    const slash = slides[i].lastIndexOf("/");
    const note = [...(await rels(z, `${slides[i].slice(0, slash)}/_rels/${slides[i].slice(slash + 1)}.rels`)).values()].find((t) => t.includes("notesSlides/"));
    const nr = note ? await xml(z, note) : null;
    if (nr) for (const b of pptxShapes(nr, true).body) body.push({ ...b, kind: "quote" });
    const c = slideChapter(i + 1, title, body);
    if (c) chapters.push(c);
  }
  return { ...(await meta(z, false, stem)), chapters };
}

// ------------------------------------------------------------------ follas de cálculo

function colIndex(ref: string): number {
  const m = /^[A-Za-z]+/.exec(ref);
  if (!m) return -1;
  return [...m[0].toUpperCase()].reduce((a, ch) => a * 26 + ch.charCodeAt(0) - 64, 0) - 1;
}

const daysFromCivil = (y: number, m: number, d: number) => {
  y -= m <= 2 ? 1 : 0;
  const era = Math.floor(y / 400);
  const yoe = y - era * 400;
  const doy = Math.floor((153 * (m > 2 ? m - 3 : m + 9) + 2) / 5) + d - 1;
  return era * 146097 + yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy - 719468;
};
function civilFromDays(z: number): [number, number, number] {
  z += 719468;
  const era = Math.floor(z / 146097);
  const doe = z - era * 146097;
  const yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const d = doy - Math.floor((153 * mp + 2) / 5) + 1;
  const m = mp < 10 ? mp + 3 : mp - 9;
  return [yoe + era * 400 + (m <= 2 ? 1 : 0), m, d];
}
const p2 = (n: number) => String(n).padStart(2, "0");

/** Data (e hora, se a hai) dun número de serie de Excel. */
export function excelDate(serial: number, date1904 = false): string {
  let days = Math.floor(serial);
  let secs = Math.round((serial - days) * 86400);
  if (secs >= 86400) (days++, (secs = 0));
  const time = secs > 0 ? (secs % 60 === 0 ? `${p2(Math.floor(secs / 3600))}:${p2(Math.floor((secs % 3600) / 60))}` : `${p2(Math.floor(secs / 3600))}:${p2(Math.floor((secs % 3600) / 60))}:${p2(secs % 60)}`) : "";
  if (days === 0 && time) return time;
  const base = date1904 ? daysFromCivil(1904, 1, 1) : daysFromCivil(1899, 12, 30);
  const [y, m, d] = civilFromDays(base + days);
  const date = `${String(y).padStart(4, "0")}-${p2(m)}-${p2(d)}`;
  return time ? `${date} ${time}` : date;
}

function isDateFormat(id: number, custom: Map<number, string>): boolean {
  if ((id >= 14 && id <= 22) || (id >= 27 && id <= 36) || (id >= 45 && id <= 47) || (id >= 50 && id <= 58)) return true;
  const code = custom.get(id);
  if (!code) return false;
  let plainCode = "";
  let quote = false;
  let bracket = false;
  let esc = false;
  for (const ch of code) {
    if (esc) esc = false;
    else if (ch === "\\") esc = true;
    else if (ch === '"') quote = !quote;
    else if (ch === "[") bracket = true;
    else if (ch === "]") bracket = false;
    else if (!quote && !bracket) plainCode += ch.toLowerCase();
  }
  return !/[0#]/.test(plainCode) && /[ydhs]/.test(plainCode);
}

/** Un número como o amosa Excel (15 cifras significativas, sen o ruído dos decimais binarios). */
function tidyNumber(raw: string): string {
  const x = Number(raw.trim());
  if (!raw.trim() || !Number.isFinite(x) || x === 0 || Math.abs(x) < 1e-5 || Math.abs(x) >= 1e15) return raw.trim();
  return String(Number(x.toPrecision(15)));
}

function siText(si: Element): string {
  let s = "";
  for (const c of kids(si)) {
    if (ln(c) === "t") s += c.textContent ?? "";
    else if (ln(c) === "r") s += kids(c).filter((x) => ln(x) === "t").map((x) => x.textContent ?? "").join("");
  }
  return s;
}

async function xlsxSheets(z: Zip): Promise<Sheet[]> {
  const wb = await xml(z, "xl/workbook.xml");
  if (!wb) throw new UserError(tr("Este XLSX non ten folla de cálculo que ler."));
  const map = await rels(z, "xl/_rels/workbook.xml.rels");
  const pr = desc(wb, "workbookPr")[0];
  const date1904 = !!pr && ["1", "true"].includes(at(pr, "date1904") ?? "");
  const list = desc(wb, "sheet").map((s) => ({ name: at(s, "name") ?? "", path: map.get(s.getAttributeNS(R_NS, "id") ?? "") ?? "" })).filter((s) => s.path);
  const shared: string[] = [];
  const sst = await xml(z, "xl/sharedStrings.xml");
  if (sst) for (const si of kids(sst).filter((x) => ln(x) === "si")) shared.push(siText(si));
  const custom = new Map<number, string>();
  const xfFmt: number[] = [];
  const styles = await xml(z, "xl/styles.xml");
  if (styles) {
    for (const f of desc(styles, "numFmt")) {
      const id = Number(at(f, "numFmtId"));
      if (Number.isFinite(id)) custom.set(id, at(f, "formatCode") ?? "");
    }
    const xfs = desc(styles, "cellXfs")[0];
    if (xfs) for (const x of kids(xfs).filter((k) => ln(k) === "xf")) xfFmt.push(Number(at(x, "numFmtId")) || 0);
  }
  const out: Sheet[] = [];
  for (const { name, path } of list) {
    const root = await xml(z, path);
    if (!root) continue;
    const rows: string[][] = [];
    const data = desc(root, "sheetData")[0];
    for (const row of data ? kids(data).filter((x) => ln(x) === "row") : []) {
      const r = Number(at(row, "r"));
      while (Number.isFinite(r) && rows.length + 1 < Math.min(r, 1_048_576)) rows.push([]);
      const cells: string[] = [];
      for (const c of kids(row).filter((x) => ln(x) === "c")) {
        const ref = at(c, "r");
        const col = ref ? colIndex(ref) : cells.length;
        const ty = at(c, "t") ?? "n";
        const style = Number(at(c, "s")) || 0;
        const v = kid(c, "v")?.textContent ?? "";
        let text: string;
        if (ty === "s") text = shared[Number(v.trim())] ?? "";
        else if (ty === "inlineStr") text = kid(c, "is") ? siText(kid(c, "is")!) : "";
        else if (ty === "b") text = v.trim() === "1" ? "TRUE" : "FALSE";
        else if (ty === "str" || ty === "e") text = v;
        else if (!v.trim()) text = "";
        else {
          const n = Number(v.trim());
          text = Number.isFinite(n) && isDateFormat(xfFmt[style] ?? 0, custom) ? excelDate(n, date1904) : tidyNumber(v);
        }
        if (col >= 0 && col < 16384) {
          while (cells.length < col) cells.push("");
          cells[col] = text;
        }
      }
      while (cells.length && !cells[cells.length - 1]) cells.pop();
      rows.push(cells);
    }
    while (rows.length && !rows[rows.length - 1].length) rows.pop();
    out.push({ name, rows });
  }
  return out;
}

async function odsSheets(z: Zip): Promise<Sheet[]> {
  const root = await xml(z, "content.xml");
  if (!root) throw new UserError(tr("Este ODS non ten folla de cálculo que ler."));
  const styles = odfStyles(root);
  const out: Sheet[] = [];
  const book = desc(root, "spreadsheet")[0];
  for (const t of book ? kids(book).filter((x) => ln(x) === "table") : []) {
    const rows: string[][] = [];
    for (const row of odfRows(t)) {
      const cells: string[] = [];
      for (const cell of kids(row).filter((x) => ["table-cell", "covered-table-cell"].includes(ln(x)))) {
        const paras = kids(cell).filter((x) => ["p", "h"].includes(ln(x))).map((p) => {
          const runs: Run[] = [];
          odfInline(p, styles, runs, false, false);
          return runs.map((r) => r.t).join("");
        });
        let text = paras.join("\n");
        if (!text.trim()) {
          text = at(cell, "date-value") ?? at(cell, "string-value") ?? at(cell, "value") ?? at(cell, "boolean-value") ?? "";
          if (at(cell, "value-type") === "boolean") text = text.toUpperCase();
        }
        const rep = Number(at(cell, "number-columns-repeated")) || 1;
        for (let i = 0; i < Math.min(rep, text ? 1000 : 50); i++) cells.push(text);
      }
      while (cells.length && !cells[cells.length - 1]) cells.pop();
      const rep = Number(at(row, "number-rows-repeated")) || 1;
      for (let i = 0; i < Math.min(rep, cells.length ? 1000 : 50); i++) rows.push([...cells]);
    }
    while (rows.length && !rows[rows.length - 1].length) rows.pop();
    out.push({ name: at(t, "name") ?? "", rows });
  }
  return out;
}

// ------------------------------------------------------------------ saídas

const bytesOf = async (file: File) => new Uint8Array(await file.arrayBuffer());
const extOf = (f: File) => (/\.([^.]+)$/.exec(f.name)?.[1] ?? "").toLowerCase();
const stemOf = (f: File) => f.name.replace(/\.[^.]+$/, "");

export async function readDoc(file: File): Promise<Doc> {
  const ext = extOf(file);
  const z = openZip(await bytesOf(file));
  const stem = stemOf(file);
  let d: Doc;
  if (["docx", "docm"].includes(ext)) d = await readDocx(z, stem);
  else if (ext === "odt") d = await readOdt(z, stem);
  else if (["pptx", "pptm", "ppsx"].includes(ext)) d = await readPptx(z, stem);
  else if (ext === "odp") d = await readOdp(z, stem);
  else throw new UserError(tr("Este formato de documento non se pode ler."));
  if (!d.chapters.length) throw new UserError(tr("Non hai texto que ler neste documento."));
  return d;
}

export async function readSheets(file: File): Promise<Sheet[]> {
  const ext = extOf(file);
  const z = openZip(await bytesOf(file));
  const sheets = ["xlsx", "xlsm"].includes(ext) ? await xlsxSheets(z) : await odsSheets(z);
  if (sheets.every((s) => s.rows.every((r) => r.every((c) => !c.trim())))) throw new UserError(tr("Este libro de cálculo non ten datos que ler."));
  return sheets;
}

export const isSheet = (file: File) => SHEET_EXTS.includes(extOf(file));

export function toText(d: Doc): string {
  let out = "";
  if (d.title) out += d.title + "\n";
  if (d.author) out += d.author + "\n";
  if (out) out += "\n";
  for (const c of d.chapters) {
    const first = c.blocks[0];
    if (c.title && !(first?.kind === "heading" && plain(first) === c.title)) out += `\n${c.title}\n\n`;
    let prevItem = false;
    for (const b of c.blocks) {
      const item = b.kind === "item";
      if (prevItem && !item) out += "\n";
      if (b.kind === "heading") out += `\n${plain(b)}\n\n`;
      else if (b.kind === "para") out += `${plain(b)}\n\n`;
      else if (item) out += `- ${plain(b)}\n`;
      else if (b.kind === "quote") out += plain(b).split("\n").map((l) => `    ${l}`).join("\n") + "\n\n";
      prevItem = item;
    }
    if (prevItem) out += "\n";
  }
  return out.trim().replace(/\n{3,}/g, "\n\n") + "\n";
}

/** Un párrafo que empeza por «- », «#», «1.», «>»… sairía como lista ou título en Markdown: escápase a primeira marca. */
function leadEscape(s: string): string {
  const t = s.trimStart();
  const digits = /^\d+/.exec(t)?.[0].length ?? 0;
  const numbered = digits > 0 && ".)".includes(t[digits] ?? "x");
  if (/^[#>\-+|]/.test(t) || numbered) {
    const at_ = s.length - t.length + (numbered ? digits : 0);
    return `${s.slice(0, at_)}\\${s.slice(at_)}`;
  }
  return s;
}

export function toMarkdown(d: Doc): string {
  let out = "";
  if (d.title) out += `# ${d.title.replace(/\*/g, "\\*")}\n\n`;
  if (d.author) out += `*${d.author.replace(/\*/g, "\\*")}*\n\n`;
  for (const c of d.chapters) {
    const first = c.blocks[0];
    if (c.title && !(first?.kind === "heading" && plain(first) === c.title)) out += `## ${c.title.replace(/\*/g, "\\*")}\n\n`;
    let prevItem = false;
    for (const b of c.blocks) {
      const item = b.kind === "item";
      if (prevItem && !item) out += "\n";
      const text = leadEscape(md(b)).replace(/\n/g, "  \n");
      if (b.kind === "heading") out += `${"#".repeat(Math.min(6, Math.max(1, b.level) + 1))} ${md(b).replace(/\n/g, " ")}\n\n`;
      else if (b.kind === "para") out += `${text}\n\n`;
      else if (item) out += `- ${md(b).replace(/\n/g, " ")}\n`;
      else out += text.split("\n").map((l) => `> ${l}`).join("\n") + "\n\n";
      prevItem = item;
    }
    if (prevItem) out += "\n";
  }
  return out.trim() + "\n";
}

const csvCell = (c: string) => (/[,"\n\r]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c);
const used = (sheets: Sheet[]) => sheets.filter((s) => s.rows.some((r) => r.some((c) => c.trim())));

/** CSV da primeira folla con datos (comas, comiñas dobres, UTF-8). */
export const toCsv = (sheets: Sheet[]): string => (used(sheets)[0]?.rows ?? []).map((r) => r.map(csvCell).join(",") + "\r\n").join("");

export function sheetsToMarkdown(sheets: Sheet[]): string {
  const list = used(sheets);
  let out = "";
  for (const s of list) {
    const cols = Math.max(1, ...s.rows.map((r) => r.length));
    if (list.length > 1) out += `## ${s.name.replace(/\*/g, "\\*")}\n\n`;
    s.rows.forEach((r, i) => {
      const cells = Array.from({ length: cols }, (_, j) => (r[j] ?? "").replace(/\\/g, "\\\\").replace(/\|/g, "\\|").replace(/\n/g, "<br>"));
      out += `| ${cells.join(" | ")} |\n`;
      if (i === 0) out += `|${" --- |".repeat(cols)}\n`;
    });
    out += "\n";
  }
  return out.trimEnd() + "\n";
}

export function sheetsToText(sheets: Sheet[]): string {
  const list = used(sheets);
  let out = "";
  for (const s of list) {
    if (list.length > 1) out += `${s.name}\n`;
    for (const r of s.rows) out += r.map((c) => c.replace(/[\t\n\r]/g, " ")).join("\t") + "\n";
    out += "\n";
  }
  return out.trimEnd() + "\n";
}

// ------------------------------------------------------------------ EPUB (ZIP sen comprimir)

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
function crc32(b: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < b.length; i++) c = CRC[(c ^ b[i]) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** Escribe un ZIP sen comprimir (o EPUB leva o «mimetype» primeiro e sen comprimir, así que vale). */
export function zipStore(files: [string, string][]): Blob {
  const enc = new TextEncoder();
  const parts: BlobPart[] = [];
  const central: Uint8Array[] = [];
  let offset = 0;
  for (const [name, text] of files) {
    const n = enc.encode(name);
    const data = enc.encode(text);
    const crc = crc32(data);
    const head = new DataView(new ArrayBuffer(30));
    head.setUint32(0, 0x04034b50, true);
    head.setUint16(4, 20, true);
    head.setUint16(6, 0x0800, true);
    head.setUint32(14, crc, true);
    head.setUint32(18, data.length, true);
    head.setUint32(22, data.length, true);
    head.setUint16(26, n.length, true);
    parts.push(head.buffer, n, data);
    const c = new DataView(new ArrayBuffer(46));
    c.setUint32(0, 0x02014b50, true);
    c.setUint16(4, 20, true);
    c.setUint16(6, 20, true);
    c.setUint16(8, 0x0800, true);
    c.setUint32(16, crc, true);
    c.setUint32(20, data.length, true);
    c.setUint32(24, data.length, true);
    c.setUint16(28, n.length, true);
    c.setUint32(42, offset, true);
    central.push(new Uint8Array(c.buffer), n);
    offset += 30 + n.length + data.length;
  }
  const size = central.reduce((a, b) => a + b.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, offset, true);
  return new Blob([...parts, ...central, end.buffer], { type: "application/epub+zip" });
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const html = (b: Block) =>
  b.runs
    .map((r) => {
      let t = esc(r.t).replace(/\n/g, "<br/>");
      if (r.em) t = `<em>${t}</em>`;
      if (r.strong) t = `<strong>${t}</strong>`;
      return t;
    })
    .join("");

export function toEpub(d: Doc): Blob {
  const lang = d.language || "gl";
  const page = (title: string, body: string) => `<?xml version="1.0" encoding="utf-8"?>\n<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="${esc(lang)}"><head><meta charset="utf-8"/><title>${esc(title)}</title></head><body>${body}</body></html>`;
  const chapters = d.chapters.map((c, i) => {
    const first = c.blocks[0];
    let body = c.title && !(first?.kind === "heading" && plain(first) === c.title) ? `<h2>${esc(c.title)}</h2>\n` : "";
    let list = false;
    for (const b of c.blocks) {
      if (list && b.kind !== "item") (body += "</ul>\n"), (list = false);
      if (b.kind === "item" && !list) (body += "<ul>\n"), (list = true);
      if (b.kind === "heading") body += `<h${Math.min(6, b.level + 1)}>${html(b)}</h${Math.min(6, b.level + 1)}>\n`;
      else if (b.kind === "item") body += `<li>${html(b)}</li>\n`;
      else if (b.kind === "quote") body += `<blockquote><p>${html(b)}</p></blockquote>\n`;
      else body += `<p>${html(b)}</p>\n`;
    }
    if (list) body += "</ul>\n";
    return { id: `c${i + 1}`, title: c.title || `${i + 1}`, xhtml: page(c.title || d.title, body) };
  });
  const opf = `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:${crypto.randomUUID()}</dc:identifier><dc:title>${esc(d.title || "—")}</dc:title>${d.author ? `<dc:creator>${esc(d.author)}</dc:creator>` : ""}<dc:language>${esc(lang)}</dc:language><meta property="dcterms:modified">${new Date().toISOString().replace(/\.\d+Z$/, "Z")}</meta></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>${chapters.map((c) => `<item id="${c.id}" href="${c.id}.xhtml" media-type="application/xhtml+xml"/>`).join("")}</manifest><spine>${chapters.map((c) => `<itemref idref="${c.id}"/>`).join("")}</spine></package>`;
  const nav = page(d.title, `<nav xmlns:epub="http://www.idpf.org/2007/ops" epub:type="toc"><ol>${chapters.map((c) => `<li><a href="${c.id}.xhtml">${esc(c.title)}</a></li>`).join("")}</ol></nav>`);
  return zipStore([
    ["mimetype", "application/epub+zip"],
    ["META-INF/container.xml", `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`],
    ["OEBPS/content.opf", opf],
    ["OEBPS/nav.xhtml", nav],
    ...chapters.map((c) => [`OEBPS/${c.id}.xhtml`, c.xhtml] as [string, string]),
  ]);
}
