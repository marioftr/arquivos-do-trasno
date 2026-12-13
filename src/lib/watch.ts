// Cartafol vixiado: mentres a app está aberta, cada ficheiro novo que cae no cartafol pásase por un fluxo gardado
// e o resultado vai ao subcartafol «Procesados». Os orixinais non se tocan e o que xa había ao activalo ignórase.
import { get, writable } from "svelte/store";
import { join } from "@tauri-apps/api/path";
import * as engine from "./engine";
import { flows, runFlowOn } from "./flows";
import { fallo, formatBytes, TRASNO, extensionOf } from "./formats";
import { createJob } from "./job";
import { tr } from "./i18n";

export interface Watch {
  on: boolean;
  dir: string;
  flowId: string;
}
const KEY = "arquivos-do-trasno.cartafol-vixiado";
export const WATCH_OUT = "Procesados";

function load(): Watch {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return { on: v.on === true && typeof v.dir === "string" && !!v.dir, dir: typeof v.dir === "string" ? v.dir : "", flowId: typeof v.flowId === "string" ? v.flowId : "" };
  } catch {
    return { on: false, dir: "", flowId: "" };
  }
}
export const watch = writable<Watch>(load());
watch.subscribe((w) => {
  try {
    localStorage.setItem(KEY, JSON.stringify(w));
  } catch {
    // sen almacenamento: vale mentres a app está aberta
  }
});

const EVERY = 3000;
const job = createJob();

let started = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let sig = "";
let seen = new Set<string>(); // o que xa había ao activar, e o que xa se tratou
let last = new Map<string, number>(); // peso na última volta: igual dúas voltas seguidas = rematou de escribirse
let busy = false;

async function tick() {
  timer = undefined;
  const w = get(watch);
  const flow = get(flows).find((f) => f.id === w.flowId);
  const now = w.on && w.dir && flow ? `${w.dir}|${w.flowId}` : "";
  try {
    if (!now) {
      sig = "";
      return;
    }
    const list = await engine.listFolder(w.dir);
    if (now !== sig) {
      // Primeira volta tras activar (ou cambiar de cartafol): o que hai agora non se toca.
      sig = now;
      seen = new Set(list.map((f) => f.path));
      last = new Map();
      return;
    }
    if (busy) return;
    const fresh = list.filter((f) => !seen.has(f.path));
    const ready = fresh.filter((f) => f.size > 0 && last.get(f.path) === f.size);
    last = new Map(fresh.map((f) => [f.path, f.size]));
    for (const f of ready) {
      let cat: string;
      try {
        cat = await engine.detectCategory(f.path);
      } catch {
        continue;
      }
      if (cat !== flow!.kind) {
        seen.add(f.path); // doutro tipo: non é para este fluxo
        continue;
      }
      seen.add(f.path);
      busy = true;
      try {
        const out = await join(w.dir, WATCH_OUT);
        await engine.ensureDir(out);
        const file = { path: f.path, name: f.name, ext: extensionOf(f.path) };
        await job.run(
          TRASNO.convertendo,
          fallo("convertendo"),
          async () => {
            const r = await runFlowOn(flow!, file, out);
            return tr("Feito! Pasei {name} polo fluxo «{flow}» en {dir}: de {from} a {to}.", { name: f.name, flow: flow!.name, dir: WATCH_OUT, from: formatBytes(f.size), to: formatBytes(r.bytes) });
          },
          f.name,
        );
      } finally {
        busy = false;
      }
    }
  } catch {
    // cartafol non lexible (borrado, desconectado…): volve intentar na seguinte volta
  } finally {
    timer = setTimeout(tick, EVERY);
  }
}

/** Arrinca a vixilancia (unha vez, ao abrir a app). */
export function startWatching() {
  if (started) return;
  started = true;
  timer = setTimeout(tick, EVERY);
}
