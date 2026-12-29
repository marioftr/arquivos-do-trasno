import { save, open } from "@tauri-apps/plugin-dialog";
import { join } from "@tauri-apps/api/path";
import { get } from "svelte/store";
import * as engine from "../../engine";
import { outputMode, outputFolder } from "../../settings";
import { withExtension } from "../../formats";
import { tr } from "../../i18n";
import type { FileEntry } from "../../files";

export function samePath(a: string, b: string): boolean {
  return a.replace(/\\/g, "/").toLowerCase() === b.replace(/\\/g, "/").toLowerCase();
}

const baseName = (p: string) => p.replace(/^.*[\\/]/, "");
const dirName = (p: string) => p.replace(/[\\/][^\\/]*$/, "");

/** Onde gardar un ficheiro, segundo a preferencia de Axustes: pregunta, xunto ao orixinal ou no cartafol fixo.
 * Cando non pregunta, nunca pisa un ficheiro que xa exista (engade « (2)»...). */
export async function askPath(defaultPath: string): Promise<string | null> {
  const mode = get(outputMode);
  const folder = get(outputFolder);
  if (mode === "ask" || (mode === "folder" && !folder)) {
    const ext = /\.([^.\\/]+)$/.exec(defaultPath)?.[1];
    const picked = await save({ defaultPath, filters: ext ? [{ name: ext.toUpperCase(), extensions: [ext] }] : undefined });
    if (!picked) return null;
    // O resultado leva sempre a extensión do formato proposto: se se escribiu o nome sen ela, ou con outra cousa («foto.v2»), engádese.
    // (Os sinónimos jpg/jpeg, tif/tiff e mpg/mpeg valen.)
    if (!ext) return picked;
    const got = /\.([^.\\/]+)$/.exec(picked)?.[1]?.toLowerCase();
    const same = (x: string, y: string) => x === y || [["jpg", "jpeg"], ["tif", "tiff"], ["mpg", "mpeg"]].some(([p, q]) => (x === p && y === q) || (x === q && y === p));
    return got && same(got, ext.toLowerCase()) ? picked : `${picked}.${ext}`;
  }
  const target = mode === "folder" ? await join(folder, baseName(defaultPath)) : defaultPath;
  return engine.uniquePath(target);
}

/** O mesmo para lotes: devolve o cartafol onde se gardan todos os resultados. */
export async function askDir(anchorPath: string, startAt?: string): Promise<string | null> {
  const mode = get(outputMode);
  const folder = get(outputFolder);
  if (mode === "beside") return dirName(anchorPath);
  if (mode === "folder" && folder) return folder;
  const chosen = await open({ directory: true, defaultPath: startAt });
  return typeof chosen === "string" ? chosen : null;
}

/** Pide onde gardar o resultado. Nunca devolve a ruta do orixinal. */
export async function askOutput(f: FileEntry, suffix: string, ext: string = f.ext): Promise<string | null> {
  const stem = f.path.replace(/\.[^.\\/]+$/, "");
  const out = await askPath(withExtension(`${stem}${suffix}`, ext));
  if (!out) return null;
  if (samePath(out, f.path)) {
    throw new Error(tr("Non vou sobrescribir o ficheiro orixinal. Escolle outro nome."));
  }
  return out;
}

/** «1,3,5-7» → [1,3,5,6,7]. Texto baleiro → null (= todas as páxinas). */
export function parsePageSpec(spec: string, total?: number): number[] | null {
  if (!spec.trim()) return null;
  const pages: number[] = [];
  for (const part of spec.split(",")) {
    const p = part.trim();
    if (!p) continue;
    const m = p.match(/^(\d+)-(\d+)$/);
    if (m) {
      const a = Number(m[1]);
      const b = Number(m[2]);
      for (let n = a; a <= b ? n <= b : n >= b; n += a <= b ? 1 : -1) pages.push(n);
    } else if (/^\d+$/.test(p)) pages.push(Number(p));
    else throw new Error(tr("«{p}» non é unha páxina válida", { p }));
  }
  const bad = total ? pages.find((n) => n < 1 || n > total) : undefined;
  if (bad !== undefined) throw new Error(tr("A páxina {page} non existe: o PDF só ten {total}.", { page: bad, total: total! }));
  return pages;
}

/** Igual que `parsePageSpec`, pero sen lanzar erros (para vistas previas). */
export function safePages(spec: string, total?: number): number[] | null {
  try {
    return parsePageSpec(spec, total);
  } catch {
    return null;
  }
}

/** Nome (sen extensión) dun ficheiro dun lote a partir da plantilla: `{nome}` é o nome orixinal e `{n}`, o número de orde (01, 02…). Sen ningún dos dous, engádese o número para que non se pisen. */
export function batchName(template: string, f: { name: string }, i: number, total: number): string {
  const dot = f.name.lastIndexOf(".");
  const base = dot > 0 ? f.name.slice(0, dot) : f.name;
  let tpl = template.trim() || "{nome}";
  if (total > 1 && !/\{(nome|n)\}/.test(tpl)) tpl += " {n}";
  const n = String(i + 1).padStart(String(total).length, "0");
  // Fóra o que Windows non admite nun nome.
  return tpl.replace(/\{nome\}/g, base).replace(/\{n\}/g, n).replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").replace(/[. ]+$/, "") || base;
}
