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
  | { t: "profile"; id: string; label: string; v: Record<string, any> }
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
  video: ["profile", "mute", "audio"],
};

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
      return { t, id: "universal", label: "", v: {} };
    case "mute":
      return { t };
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
      await engine.compressVideo(
        input,
        output,
        {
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
        },
        false,
      );
      return;
    }
    case "mute":
      await engine.mediaEdit(input, output, "mute", 0, true, false);
      return;
    case "audio":
      await engine.convertFile(input, output, { bitrateKbps: 192 });
      return;
  }
}

/**
 * Pasa un ficheiro polos pasos do fluxo e deixa o resultado en `dir` (co nome do orixinal e «-fluxo»; nunca pisa nada).
 * Devolve o camiño do resultado. Se un paso falla ou se cancela, non queda ningún intermedio.
 */
export async function runFlowOn(flow: Flow, file: { path: string; name: string; ext: string }, dir: string): Promise<{ path: string; bytes: number }> {
  if (!flow.steps.length) throw new Error(tr("O fluxo non ten ningún paso."));
  const dot = file.name.lastIndexOf(".");
  const base = dot > 0 ? file.name.slice(0, dot) : file.name;
  const temps: string[] = [];
  let cur = file.path;
  let ext = file.ext.toLowerCase();
  const tag = rand();
  try {
    for (let i = 0; i < flow.steps.length; i++) {
      const step = flow.steps[i];
      const last = i === flow.steps.length - 1;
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

/** Resumo curto dun paso, para listas. */
export function stepText(s: Step): string {
  switch (s.t) {
    case "resize":
      return tr("Redimensionar a {n} px", { n: s.side });
    case "compress":
      return tr("Comprimir ao {n} %", { n: s.quality });
    case "convert":
      return tr("Converter a {fmt}", { fmt: s.to.toUpperCase() });
    case "profile":
      return s.label ? tr("Comprimir co perfil «{name}»", { name: s.label }) : tr("Comprimir vídeo");
    case "mute":
      return tr("Quitar o son");
    default:
      return tr("Quedar só co son ({fmt})", { fmt: s.to.toUpperCase() });
  }
}

/** Fluxos dun tipo de ficheiro. */
export const flowsOf = (kind: FlowKind) => get(flows).filter((f) => f.kind === kind);
