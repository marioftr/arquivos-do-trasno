// Estado dun traballo longo (converter, comprimir...): ocupado, texto do
// trasno, progreso e mensaxe final. Os erros levan unha frase do trasno e despois o erro real.
// Cada traballo queda rexistrado na lista de procesos.

import { writable, get, type Writable } from "svelte/store";
import { tr } from "./i18n";
import { errText, isCancelled, missingToolOf, outputHook } from "./errors";
import { requestTool } from "./toolinstall";
import { beginJob } from "./engine";
import { track, refreshProcs, type Tracker } from "./procs";
import { files, activePath } from "./files";
import { noteAction, liveProgress, trasnoSay, jobEnd, trasnoDone } from "./agent";

export interface Job {
  busy: Writable<boolean>;
  text: Writable<string>;
  /** Avance real (0 a 1) cando o motor o dá; `null` se non se sabe. */
  progress: Writable<number | null>;
  /** `title`: nome co que queda o traballo nos procesos e no historial (por defecto, o ficheiro aberto). */
  run: (working: string, fail: string, job: () => Promise<string | void>, title?: string) => Promise<void>;
  say: (ok: boolean, text: string) => void;
  clear: () => void;
}

let active: { tracker: Tracker; progress: Writable<number | null> } | null = null;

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

/** Chámase cando chega un aviso de progreso do motor: vai ao traballo da app que estea en marcha. */
export function reportProgress(f: number) {
  if (!active) return;
  active.progress.set(f);
  liveProgress.set(f);
  active.tracker.update({ progress: f });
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
    async run(working, fail, job, title) {
      busy.set(true);
      progress.set(null);
      const current = get(files).find((f) => f.path === get(activePath));
      const name = title ?? current?.name;
      const queuedFirst = running;
      const tracker = track({ title: name ?? tr("Traballo"), subtitle: tr(working), source: "app", state: queuedFirst ? "queued" : "running" });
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
          busy.set(false);
          setTimeout(refreshProcs, 250);
          return;
        }
        tracker.start();
      }
      running = true;
      text.set(tr(working));
      await beginJob().catch(() => {});
      active = { tracker, progress };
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
        if (info) noteAction(info, undefined, undefined, undefined, outs.length ? [...outs] : undefined);
        else noteAction("O trasno rematou o traballo de «{name}»", { name: name ?? "" }, undefined, undefined, outs.length ? [...outs] : undefined);
        tracker.finish("done", { detail: done ? String(done).slice(0, 200) : undefined });
        jobEnd.set({ kind: "done", title: name ?? tr("Traballo"), at: Date.now() });
        if (info) trasnoSay(info, "info", 16000);
        else trasnoDone(name ?? tr("Traballo"));
      } catch (e) {
        // Cancelar non é un fallo: sen frase de «tropezou».
        if (isCancelled(e)) {
          trasnoSay(tr("Traballo cancelado. Deixei todo ordenado, sen ficheiros a medias."), "info", 8000);
          noteAction("O trasno cancelou o traballo de «{name}»", { name: name ?? "" });
          tracker.finish("cancelled");
          addRetry(tracker.id, name ?? tr("Traballo"), "cancelled", () => this.run(working, fail, job, title));
          jobEnd.set({ kind: "cancelled", title: name ?? tr("Traballo"), at: Date.now() });
        } else {
          const missing = missingToolOf(e);
          if (missing) requestTool(missing, undefined, () => void this.run(working, fail, job));
          const full = `${tr(fail)}\n${errText(e)}`;
          trasnoSay(full, "warn", 45000, undefined, { copy: full, notify: true });
          noteAction("O trasno tropezou co traballo de «{name}»", { name: name ?? "" }, undefined, `${tr(fail)}\n${errText(e)}`);
          tracker.finish("error", { detail: errText(e).slice(0, 200) });
          if (!missing) addRetry(tracker.id, name ?? tr("Traballo"), "error", () => this.run(working, fail, job, title));
          jobEnd.set({ kind: "error", title: name ?? tr("Traballo"), at: Date.now() });
        }
      } finally {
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
