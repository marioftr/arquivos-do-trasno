// Perfís de saída de vídeo: os que trae a app (Comprimir) e os que gardou o usuario. Un fluxo tamén os usa.

import { get } from "svelte/store";
import { savedProfiles } from "./settings";

// Os perfís fixos usan H.264 co procesador e velocidade lenta (o que abre en todas partes); Personalizado deixa cambialo todo.
export const ENC = { codec: "h264", preset: "slow", encoder: "cpu", twoPass: false };
export const PROFILES: Record<string, { label: string; hint?: string; v: { crf: number; maxHeight: number; audioKbps: number; deinterlace: number; compat: boolean; codec: string; preset: string; encoder: string; twoPass: boolean } }> = {
  universal: { label: "Universal optimizado", hint: "MP4 H.264 que abre en móbiles, televisións e navegadores.", v: { crf: 20, maxHeight: 0, audioKbps: 160, deinterlace: 1, compat: true, ...ENC } },
  minidv: { label: "Mini DV a MP4 (sen perda visible)", hint: "Para cintas dixitalizadas en AVI/DV: desentrelaza e dá calidade moi alta.", v: { crf: 18, maxHeight: 0, audioKbps: 192, deinterlace: 2, compat: true, ...ENC } },
  youtube: { label: "Para subir a YouTube", hint: "Calidade alta e MP4 con «faststart», o que recomenda YouTube. Non reduce a resolución.", v: { crf: 18, maxHeight: 0, audioKbps: 192, deinterlace: 1, compat: true, ...ENC } },
  movil: { label: "Móbil e mensaxería", hint: "720p e calidade equilibrada, para WhatsApp ou correo.", v: { crf: 26, maxHeight: 720, audioKbps: 128, deinterlace: 1, compat: true, ...ENC } },
  custom: { label: "Personalizado", v: { crf: 28, maxHeight: 0, audioKbps: 128, deinterlace: 0, compat: false, ...ENC, preset: "medium" } },
};

export type ProfileV = (typeof PROFILES)["custom"]["v"] & { mode?: string; videoKbps?: number; dar?: string };

/** Os valores dun perfil (fixo ou gardado polo usuario, `user:id`), ou `null` se xa non existe. Os gardados antes dos códecs levan H.264 co procesador. */
export function profileValues(id: string): Record<string, any> | null {
  if (id.startsWith("user:")) {
    const mine = get(savedProfiles).find((x) => `user:${x.id}` === id);
    return mine ? { codec: "h264", preset: mine.v.compat ? "slow" : "medium", encoder: "cpu", twoPass: false, ...mine.v } : null;
  }
  return PROFILES[id] && id !== "custom" ? { mode: "quality", dar: "", ...PROFILES[id].v } : null;
}
