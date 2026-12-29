// Perfís de saída de vídeo: os que trae a app (Comprimir) e os que gardou o usuario. Un fluxo tamén os usa.

import { get } from "svelte/store";
import { savedProfiles } from "./settings";
import { videoEncoders, type VideoEncoder } from "./engine";

// Os perfís fixos usan H.264 (o que abre en todas partes) e a GPU se o equipo ten unha que o saiba facer: «auto» é a mellor que haxa e,
// sen ela, o procesador. Personalizado deixa cambialo todo e arranca co procesador.
export const ENC = { codec: "h264", preset: "slow", encoder: "auto", twoPass: false };

let known: VideoEncoder[] = [];
/** Proba (unha vez) que codificadores ten o equipo, para que «auto» se resolva ao instante. Chámase ao arrancar a app. */
export const primeEncoders = () => videoEncoders().then((l) => ((known = l), l));
/** O codificador que vale «auto» para un códec: GPU se hai (NVIDIA, Intel, AMD, por esta orde), se non o procesador. */
export function bestEncoder(codec: string): string {
  for (const e of ["nvenc", "qsv", "amf"]) if (known.some((k) => k.codec === codec && k.encoder === e)) return e;
  return "cpu";
}
export const PROFILES: Record<string, { label: string; hint?: string; v: { crf: number; maxHeight: number; audioKbps: number; deinterlace: number; compat: boolean; codec: string; preset: string; encoder: string; twoPass: boolean } }> = {
  universal: { label: "Universal optimizado", hint: "MP4 H.264 que abre en móbiles, televisións e navegadores.", v: { crf: 20, maxHeight: 0, audioKbps: 160, deinterlace: 1, compat: true, ...ENC } },
  minidv: { label: "Mini DV a MP4 (sen perda visible)", hint: "Para cintas dixitalizadas en AVI/DV: desentrelaza e dá calidade moi alta.", v: { crf: 18, maxHeight: 0, audioKbps: 192, deinterlace: 2, compat: true, ...ENC } },
  youtube: { label: "Para subir a YouTube", hint: "Calidade alta e MP4 con «faststart», o que recomenda YouTube. Non reduce a resolución.", v: { crf: 18, maxHeight: 0, audioKbps: 192, deinterlace: 1, compat: true, ...ENC } },
  movil: { label: "Móbil e mensaxería", hint: "720p e calidade equilibrada, para WhatsApp ou correo.", v: { crf: 26, maxHeight: 720, audioKbps: 128, deinterlace: 1, compat: true, ...ENC } },
  custom: { label: "Personalizado", v: { crf: 28, maxHeight: 0, audioKbps: 128, deinterlace: 0, compat: false, ...ENC, encoder: "cpu", preset: "medium" } },
};

export type ProfileV = (typeof PROFILES)["custom"]["v"] & { mode?: string; videoKbps?: number; dar?: string };

/** Os valores dun perfil (fixo ou gardado polo usuario, `user:id`), ou `null` se xa non existe. Os gardados antes dos códecs levan H.264 co procesador. */
export function profileValues(id: string): Record<string, any> | null {
  if (id.startsWith("user:")) {
    const mine = get(savedProfiles).find((x) => `user:${x.id}` === id);
    return mine ? { codec: "h264", preset: mine.v.compat ? "slow" : "medium", encoder: "cpu", twoPass: false, ...mine.v } : null;
  }
  if (!PROFILES[id] || id === "custom") return null;
  const v = PROFILES[id].v;
  return { mode: "quality", dar: "", ...v, encoder: v.encoder === "auto" ? bestEncoder(v.codec) : v.encoder };
}
