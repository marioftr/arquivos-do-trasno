// Fluxos: varios pasos seguidos sobre cada ficheiro dun lote (p. ex. redimensionar, comprimir e pasar a WebP), gardados co seu nome.
// Cada paso le o resultado do anterior; os ficheiros intermedios bórranse ao rematar e só queda o final, con «-fluxo» no nome.

import { writable, get } from "svelte/store";
import { join } from "@tauri-apps/api/path";
import * as engine from "./engine";
import { tr } from "./i18n";
import { sameFormat } from "./formats";

export type FlowKind = "imaxe" | "video";

export type Step =
  | { t: "resize"; side: number }
  | { t: "compress"; quality: number }
  | { t: "convert"; to: string; quality: number }
  /** Vídeo: comprimir cos axustes dun perfil de saída (copiados ao engadir o paso, para que o fluxo non cambie se se borra o perfil). */
  | { t: "profile"; id: string; label: string; v: Record<string, any>; /** Con «limit», o resultado nunca pasa de `maxGb` GB. */ limit: boolean; maxGb: number }
  /** Vídeo: xunta todos os vídeos do lote nun só (en orde) antes dos demais pasos. Só vai ao principio.
   * Con «recode» recodifícanse (vale con formatos ou tamaños distintos e sae un MP4); se non, cópiase tal cal (rápido, mesmo formato). */
  | { t: "join"; recode?: boolean }
  | { t: "mute" }
  | { t: "audio"; to: "mp3" | "m4a" };

export interface Flow {
  id: string;
  name: string;
  kind: FlowKind;
  steps: Step[];
}

/** Os pasos que pode ter un fluxo de cada tipo de ficheiro. */
export const STEPS_OF: Record<FlowKind, Step["t"][]> = {
  imaxe: ["resize", "compress", "convert"],
  video: ["join", "profile", "mute", "audio"],
};

/** O paso «unir» só pode ir ao principio e unha vez: xunta o lote antes de nada. */
export const isFirstOnly = (t: Step["t"]) => t === "join";

/** O paso «audio» só pode ir ao final: o que vén despois non sería un vídeo. */
export const isLastOnly = (t: Step["t"]) => t === "audio";

export const newStep = (t: Step["t"]): Step => {
  switch (t) {
    case "resize":
      return { t, side: 1920 };
    case "compress":
      return { t, quality: 80 };
    case "convert":
      return { t, to: "webp", quality: 80 };
    case "profile":
      return { t, id: "universal", label: "", v: {}, limit: false, maxGb: 2 };
    case "mute":
      return { t };
    case "join":
      return { t, recode: false };
    default:
      return { t: "audio", to: "mp3" };
  }
};

/** Un fluxo lido do almacenamento pode estar roto ou ser dunha versión vella: só pasan os ben formados. */
function valid(x: any): x is Flow {
  return x && typeof x.id === "string" && typeof x.name === "string" && (x.kind === "imaxe" || x.kind === "video") && Array.isArray(x.steps) && x.steps.every((s: any) => s && typeof s.t === "string" && (STEPS_OF[x.kind as FlowKind] as string[]).includes(s.t));
}

const KEY = "arquivos-do-trasno.fluxos";
function load(): Flow[] {
  try {
    const l = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(l) ? l.filter(valid) : [];
  } catch {
    return [];
  }
}
export const flows = writable<Flow[]>(load());
flows.subscribe((l) => {
  try {
    localStorage.setItem(KEY, JSON.stringify(l));
  } catch {
    // sen almacenamento: vale mentres a app está aberta
  }
});

/** A extensión que queda despois do paso. */
export function extAfter(step: Step, ext: string): string {
  switch (step.t) {
    case "compress":
      return engine.compressExt(ext);
    case "convert":
      return step.to;
    case "profile":
      return "mp4";
    case "audio":
      return step.to;
    default:
      return ext;
  }
}

const rand = () => Math.random().toString(36).slice(2, 8);

async function apply(step: Step, input: string, output: string, ext: string): Promise<void> {
  switch (step.t) {
    case "resize": {
      if (!sameFormat(ext)) throw new Error(tr("O {fmt} só se pode ler, non gardar: pon «Converter» como primeiro paso.", { fmt: ext.toUpperCase() }));
      await engine.resizeImage(input, output, { mode: "within", width: step.side, height: step.side, no_upscale: true }, {}, false);
      return;
    }
    case "compress":
      await engine.compressImage(input, output, { quality: step.quality }, false);
      return;
    case "convert":
      await engine.convertFile(input, output, { quality: step.quality });
      return;
    case "profile": {
      const v = step.v;
      const base = {
        crf: v.crf ?? 23,
        maxHeight: v.maxHeight || undefined,
        audioKbps: v.audioKbps ?? 128,
        videoKbps: v.mode === "bitrate" ? v.videoKbps : undefined,
        deinterlace: (v.deinterlace ?? 0) as 0 | 1 | 2,
        compat: !!v.compat,
        dar: v.dar || undefined,
        codec: v.codec,
        preset: v.preset,
        encoder: v.encoder,
        twoPass: v.twoPass,
      };
      const limit = step.limit ? Math.floor((step.maxGb || 2) * 1024 ** 3) : 0;
      if (!limit) {
        await engine.compressVideo(input, output, base, false);
        return;
      }
      // Con límite de tamaño: se o orixinal xa o pasa, vai directo a ese tamaño; se non, usa o perfil e, se aínda así pasa, repite a ese tamaño.
      const toLimit = () => engine.compressVideo(input, output, { ...base, videoKbps: undefined, targetBytes: limit }, false);
      if ((await engine.fileSize(input)) > limit) {
        await toLimit();
        return;
      }
      await engine.compressVideo(input, output, base, false);
      if ((await engine.fileSize(output)) > limit) {
        await engine.discardOutput(output);
        await toLimit();
      }
      return;
    }
    case "join":
      return;
    case "mute":
      await engine.mediaEdit(input, output, "mute", 0, true, false);
      return;
    case "audio":
      await engine.convertFile(input, output, { bitrateKbps: 192 });
      return;
  }
}

/** Pasos que se executan un a un (o «unir» faise antes, sobre o lote). */
async function runSteps(steps: Step[], start: string, startExt: string, base: string, dir: string): Promise<{ path: string; bytes: number }> {
  const temps: string[] = [];
  let cur = start;
  let ext = startExt;
  const tag = rand();
  const todo = steps.filter((s) => s.t !== "join");
  try {
    if (!todo.length) throw new Error(tr("Unir precisa polo menos dous ficheiros."));
    for (let i = 0; i < todo.length; i++) {
      const step = todo[i];
      const last = i === todo.length - 1;
      const outExt = extAfter(step, ext);
      const out = last ? await engine.uniquePath(await join(dir, `${base}-fluxo.${outExt}`)) : await join(dir, `.trasno-fluxo-${tag}-${i}.${outExt}`);
      await apply(step, cur, out, ext);
      if (!last) temps.push(out);
      cur = out;
      ext = outExt;
    }
    return { path: cur, bytes: await engine.fileSize(cur) };
  } finally {
    for (const t of temps) await engine.discardOutput(t).catch(() => false);
  }
}

const baseOf = (name: string) => {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
};

/**
 * Pasa un ficheiro polos pasos do fluxo e deixa o resultado en `dir` (co nome do orixinal e «-fluxo»; nunca pisa nada).
 * Devolve o camiño do resultado. Se un paso falla ou se cancela, non queda ningún intermedio.
 */
export async function runFlowOn(flow: Flow, file: { path: string; name: string; ext: string }, dir: string): Promise<{ path: string; bytes: number }> {
  if (!flow.steps.length) throw new Error(tr("O fluxo non ten ningún paso."));
  return runSteps(flow.steps, file.path, file.ext.toLowerCase(), baseOf(file.name), dir);
}

/** Un fluxo que empeza por «unir» traballa co lote enteiro como un só traballo. */
export const joinsBatch = (flow: Flow) => flow.steps[0]?.t === "join";

/**
 * Fluxo con «unir»: xunta os ficheiros (na orde do lote) nun temporal e pasa o resultado polos demais pasos.
 * Sen recodificar han ser do mesmo formato; recodificando valen calquera (sae un MP4 co tamaño do primeiro).
 * O resultado leva o nome do primeiro ficheiro.
 */
export async function runFlowJoined(flow: Flow, files: { path: string; name: string; ext: string }[], dir: string): Promise<{ path: string; bytes: number }> {
  if (!flow.steps.length) throw new Error(tr("O fluxo non ten ningún paso."));
  if (files.length < 2) return runFlowOn(flow, files[0], dir);
  const recode = !!(flow.steps[0] as { recode?: boolean }).recode;
  const first = files[0].ext.toLowerCase();
  const ext = recode ? "mp4" : first;
  if (!recode && files.some((f) => f.ext.toLowerCase() !== first)) throw new Error(tr("Para unir sen recodificar, os vídeos teñen que ser do mesmo formato. Elixe «Recodificando» no paso de unir."));
  const paths = files.map((f) => f.path);
  const doJoin = (out: string) => (recode ? engine.concatMediaReencode(paths, out, false) : engine.concatMedia(paths, out, false));
  // Só «unir»: o resultado é o propio ficheiro xuntado, co seu nome final.
  if (flow.steps.every((x) => x.t === "join")) {
    const out = await engine.uniquePath(await join(dir, `${baseOf(files[0].name)}-fluxo.${ext}`));
    await doJoin(out);
    return { path: out, bytes: await engine.fileSize(out) };
  }
  const joined = await join(dir, `.trasno-fluxo-${rand()}-unido.${ext}`);
  try {
    await doJoin(joined);
    return await runSteps(flow.steps, joined, ext, baseOf(files[0].name), dir);
  } finally {
    await engine.discardOutput(joined).catch(() => false);
  }
}

/** Resumo curto dun paso, para listas. */
export function stepText(s: Step): string {
  switch (s.t) {
    case "resize":
      return tr("Redimensionar a {n} px", { n: s.side });
    case "compress":
      return tr("Comprimir ao {n} %", { n: s.quality });
    case "convert":
      return tr("Converter a {fmt}", { fmt: s.to.toUpperCase() });
    case "profile": {
      const txt = s.label ? tr("Comprimir co perfil «{name}»", { name: s.label }) : tr("Comprimir vídeo");
      return s.limit ? `${txt} · ${tr("máx. {n} GB", { n: s.maxGb || 2 })}` : txt;
    }
    case "join":
      return s.recode ? tr("Unir os vídeos recodificando") : tr("Unir os vídeos");
    case "mute":
      return tr("Quitar o son");
    default:
      return tr("Quedar só co son ({fmt})", { fmt: s.to.toUpperCase() });
  }
}

/** Fluxos dun tipo de ficheiro. */
export const flowsOf = (kind: FlowKind) => get(flows).filter((f) => f.kind === kind);
