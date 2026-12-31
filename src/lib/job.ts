// Estado dun traballo longo (converter, comprimir...): ocupado, texto do
// trasno, progreso e mensaxe final. Os erros levan unha frase do trasno e despois o erro real.
// Cada traballo queda rexistrado na lista de procesos.

import { writable, get, type Writable } from "svelte/store";
import { tr } from "./i18n";
import { errText, isCancelled, missingToolOf, outputHook } from "./errors";
import { requestTool } from "./toolinstall";
import { beginJob, cancelJob } from "./engine";
import { ask } from "@tauri-apps/plugin-dialog";
import { track, refreshProcs, type Tracker, type BatchItem } from "./procs";
import { files, activePath, checked, removeGuard } from "./files";
import { noteAction, liveProgress, trasnoSay, jobEnd, trasnoDone } from "./agent";

export interface Job {
  busy: Writable<boolean>;
  text: Writable<string>;
  /** Avance real (0 a 1) cando o motor o dá; `null` se non se sabe. */
  progress: Writable<number | null>;
  /**
   * `title`: nome co que queda o traballo nos procesos e no historial (por defecto, o ficheiro aberto).
   * `paths`: ficheiros que usa o traballo (por defecto, os marcados ou, se non hai, o aberto): se se quitan da lista, avísase e cancélase.
   */
  run: (working: string, fail: string, job: () => Promise<string | void>, title?: string, paths?: string[]) => Promise<void>;
  say: (ok: boolean, text: string) => void;
  clear: () => void;
}

let active: { tracker: Tracker; progress: Writable<number | null>; items: BatchItem[] | null } | null = null;

// ---- cola: o motor só leva un traballo da app á vez (a cancelación, a pausa e o avance son únicos), así que os demais agardan a súa vez
export interface Queued {
  id: string;
  title: string;
  subtitle: string;
}
/** Os traballos que agardan, na orde en que van ir. */
export const queue = writable<Queued[]>([]);
interface Waiting extends Queued {
  go: () => void;
  drop: () => void;
}
const waiting: Waiting[] = [];
let running = false;
const publish = () => queue.set(waiting.map(({ id, title, subtitle }) => ({ id, title, subtitle })));

/** Quita un traballo da cola antes de que empece. */
export function dequeue(id: string): boolean {
  const i = waiting.findIndex((w) => w.id === id);
  if (i < 0) return false;
  const [w] = waiting.splice(i, 1);
  publish();
  w.drop();
  return true;
}
/** Move un traballo da cola: -1 adiántao, 1 atrásao. */
export function moveQueued(id: string, by: -1 | 1) {
  const i = waiting.findIndex((w) => w.id === id);
  const j = i + by;
  if (i < 0 || j < 0 || j >= waiting.length) return;
  [waiting[i], waiting[j]] = [waiting[j], waiting[i]];
  publish();
}
const nextInQueue = () => {
  running = false;
  waiting.shift()?.go();
  publish();
};

// ---- que ficheiros está a usar cada traballo (en marcha ou na cola): para non quitar da lista, sen avisar, un ficheiro co que se está traballando
const usage = new Map<string, { title: string; paths: string[]; running: boolean }>();
const norm = (p: string) => p.replace(/\//g, "\\").toLowerCase();

removeGuard.fn = async (paths) => {
  const gone = new Set(paths.map(norm));
  const hits = [...usage.entries()].filter(([, u]) => u.paths.some((p) => gone.has(norm(p))));
  if (!hits.length) return true;
  const inUse = new Set(hits.flatMap(([, u]) => u.paths.map(norm)).filter((p) => gone.has(p)));
  const ok = await ask(
    tr("{n} {n:ficheiro está|ficheiros están} a usarse en traballos en marcha («{job}»). Se {n:o|os} quitas da lista, {n:o traballo cancélase|os traballos cancélanse} e non quedará ningún ficheiro a medias.", { n: inUse.size, job: hits[0][1].title }),
    { title: tr("Quitar da lista?"), kind: "warning", okLabel: tr("Quitar e cancelar"), cancelLabel: tr("Seguir") },
  ).catch(() => false);
  if (!ok) return false;
  for (const [id, u] of hits) if (!u.running) dequeue(id);
  if (hits.some(([, u]) => u.running)) await cancelJob().catch(() => false);
  // Agárdase a que o traballo solte os ficheiros (rematar a súa limpeza leva un instante).
  for (let i = 0; i < 50 && hits.some(([id]) => usage.has(id)); i++) await new Promise((r) => setTimeout(r, 100));
  return true;
};

/** Traballos que rematan mal ou se cancelaron, para volver tentalos (só mentres a app está aberta). */
export interface Retryable {
  id: string;
  title: string;
  state: "error" | "cancelled";
  again: () => Promise<void>;
}
export const retryable = writable<Retryable[]>([]);
export const forgetRetry = (id: string) => retryable.update((l) => l.filter((r) => r.id !== id));
export function retry(id: string) {
  const r = get(retryable).find((x) => x.id === id);
  if (!r) return;
  forgetRetry(id);
  void r.again();
}

/** Lote en marcha: o avance do motor (que é do ficheiro actual) repártese entre todos os ficheiros. */
let batch: { total: number; done: number; top: number; items: BatchItem[] | null } | null = null;

/** Garda o estado dos ficheiros do lote no proceso (e polo tanto en Procesos e no historial). */
function publishItems() {
  if (!active || !batch?.items) return;
  active.items = batch.items.map((i) => ({ ...i }));
  active.tracker.update({ items: active.items });
}

/** Chámase cando chega un aviso de progreso do motor: vai ao traballo da app que estea en marcha. */
export function reportProgress(f: number) {
  if (!active) return;
  const own = Math.min(1, Math.max(0, f));
  if (batch) {
    // Con varios ficheiros á vez os avisos mestúranse: o total só sobe, nunca vai para atrás.
    const v = Math.min(0.999, (batch.done + own) / batch.total);
    batch.top = Math.max(batch.top, v);
    f = batch.top;
    // Se o lote vai de un en un, o avance do motor é o dese ficheiro; con varios á vez mestúranse e non se amosa.
    const working = batch.items?.filter((i) => i.state === "working");
    if (working?.length === 1) working[0].progress = own;
  }
  active.progress.set(f);
  liveProgress.set(f);
  active.tracker.update(batch?.items ? { progress: f, items: batch.items.map((i) => ({ ...i })) } : { progress: f });
}

/** Avance dun traballo de varios pasos que o motor non mide (p. ex. páxina a páxina): de 0 a 1. */
export const stepProgress = (f: number) => reportProgress(f);

/**
 * Reparte `total` ficheiros entre `workers` obreiros (para dentro de `Job.run`, así o lote sae nos procesos, na cola, na barra de tarefas e se pode
 * cancelar). `step` fai un ficheiro e lanza se falla: `failed` anota o erro e o lote segue cos demais. Se se cancela, non empeza ningún máis e
 * lanza o erro de cancelación para que `run` o trate como tal.
 */
export async function runPool(
  total: number,
  workers: number,
  step: (i: number) => Promise<string | void>,
  failed: (i: number, e: unknown) => void,
  names?: string[],
): Promise<void> {
  let cursor = 0;
  let cancelled: unknown = null;
  const items: BatchItem[] | null = names ? names.slice(0, total).map((name) => ({ name, state: "waiting" })) : null;
  batch = { total, done: 0, top: 0, items };
  publishItems();
  try {
    const worker = async () => {
      while (!cancelled && cursor < total) {
        const i = cursor++;
        if (items?.[i]) {
          items[i] = { ...items[i], state: "working", progress: 0 };
          publishItems();
        }
        try {
          const text = await step(i);
          if (items?.[i]) items[i] = { name: items[i].name, state: "done", text: typeof text === "string" ? text.slice(0, 200) : undefined };
        } catch (e) {
          if (isCancelled(e)) {
            cancelled = e;
            if (items?.[i]) items[i] = { name: items[i].name, state: "cancelled" };
          } else {
            failed(i, e);
            if (items?.[i]) items[i] = { name: items[i].name, state: "error", text: errText(e).slice(0, 300) };
          }
        }
        if (batch) batch.done++;
        publishItems();
      }
    };
    await Promise.all(Array.from({ length: Math.max(1, Math.min(workers, total)) }, worker));
  } finally {
    // Os que quedaron sen empezar tras cancelar contan como cancelados, non como «agardando».
    if (cancelled && items) for (let i = 0; i < items.length; i++) if (items[i].state === "waiting" || items[i].state === "working") items[i] = { name: items[i].name, state: "cancelled" };
    publishItems();
    batch = null;
  }
  if (cancelled) throw cancelled;
}

function addRetry(id: string, title: string, state: "error" | "cancelled", again: () => Promise<void>) {
  retryable.update((l) => [{ id, title, state, again }, ...l].slice(0, 8));
}

export function createJob(): Job {
  const busy = writable(false);
  const text = writable("");
  const progress = writable<number | null>(null);
  return {
    busy,
    text,
    progress,
    async run(working, fail, job, title, paths) {
      busy.set(true);
      progress.set(null);
      const current = get(files).find((f) => f.path === get(activePath));
      const name = title ?? current?.name;
      const queuedFirst = running;
      const tracker = track({ title: name ?? tr("Traballo"), subtitle: tr(working), source: "app", state: queuedFirst ? "queued" : "running" });
      const marked = [...get(checked)];
      usage.set(tracker.id, { title: name ?? tr("Traballo"), paths: paths ?? (marked.length ? marked : current ? [current.path] : []), running: !queuedFirst });
      if (queuedFirst) {
        // Outro traballo está en marcha: este agarda a súa vez, sen pisarlle a cancelación nin o avance.
        text.set(tr("Na cola: agardando a súa vez…"));
        const turn = await new Promise<boolean>((resolve) => {
          waiting.push({ id: tracker.id, title: name ?? tr("Traballo"), subtitle: tr(working), go: () => resolve(true), drop: () => resolve(false) });
          publish();
          setTimeout(refreshProcs, 250);
        });
        if (!turn) {
          noteAction("O trasno quitou da cola o traballo de «{name}»", { name: name ?? "" });
          trasnoSay(tr("Quitei «{name}» da cola.", { name: name ?? "" }), "info", 6000);
          tracker.finish("cancelled");
          usage.delete(tracker.id);
          busy.set(false);
          setTimeout(refreshProcs, 250);
          return;
        }
        tracker.start();
        const u = usage.get(tracker.id);
        if (u) u.running = true;
      }
      running = true;
      text.set(tr(working));
      await beginJob().catch(() => {});
      active = { tracker, progress, items: null };
      setTimeout(refreshProcs, 250);
      noteAction("O trasno comezou o traballo de «{name}»", { name: name ?? "" });
      const outs: string[] = [];
      outputHook.fn = (p) => {
        if (!outs.includes(p)) outs.push(p);
        tracker.update({ outputs: [...outs] });
      };
      try {
        const done = await job();
        // O resultado (tamaño, aforro...) di o trasno e queda no historial, cos botóns dos ficheiros que deixou.
        const info = done ? String(done) : "";
        const items = active?.items ?? undefined;
        if (info) noteAction(info, undefined, undefined, undefined, outs.length ? [...outs] : undefined, false, items);
        else noteAction("O trasno rematou o traballo de «{name}»", { name: name ?? "" }, undefined, undefined, outs.length ? [...outs] : undefined, false, items);
        tracker.finish("done", { detail: done ? String(done).slice(0, 200) : undefined });
        jobEnd.set({ kind: "done", title: name ?? tr("Traballo"), at: Date.now() });
        if (info) trasnoSay(info, "info", 16000);
        else trasnoDone(name ?? tr("Traballo"));
      } catch (e) {
        // Cancelar non é un fallo: sen frase de «tropezou».
        if (isCancelled(e)) {
          trasnoSay(tr("Traballo cancelado. Deixei todo ordenado, sen ficheiros a medias."), "info", 8000);
          noteAction("O trasno cancelou o traballo de «{name}»", { name: name ?? "" }, undefined, undefined, undefined, false, active?.items ?? undefined);
          tracker.finish("cancelled");
          addRetry(tracker.id, name ?? tr("Traballo"), "cancelled", () => this.run(working, fail, job, title, paths));
          jobEnd.set({ kind: "cancelled", title: name ?? tr("Traballo"), at: Date.now() });
        } else {
          const missing = missingToolOf(e);
          if (missing) requestTool(missing, undefined, () => void this.run(working, fail, job));
          const full = `${tr(fail)}\n${errText(e)}`;
          trasnoSay(full, "warn", 45000, undefined, { copy: full, notify: true });
          noteAction("O trasno tropezou co traballo de «{name}»", { name: name ?? "" }, undefined, `${tr(fail)}\n${errText(e)}`, undefined, false, active?.items ?? undefined);
          tracker.finish("error", { detail: errText(e).slice(0, 200) });
          if (!missing) addRetry(tracker.id, name ?? tr("Traballo"), "error", () => this.run(working, fail, job, title, paths));
          jobEnd.set({ kind: "error", title: name ?? tr("Traballo"), at: Date.now() });
        }
      } finally {
        usage.delete(tracker.id);
        active = null;
        outputHook.fn = null;
        progress.set(null);
        liveProgress.set(null);
        busy.set(false);
        setTimeout(refreshProcs, 250);
        nextInQueue();
      }
    },
    say(ok, t) {
      if (ok) {
        trasnoSay(t, "info", 16000);
        noteAction(t);
      } else {
        trasnoSay(t, "warn", 45000, undefined, { copy: t, notify: true });
        noteAction(t.split("\n")[0].slice(0, 120), undefined, undefined, t);
      }
    },
    clear() {},
  };
}
