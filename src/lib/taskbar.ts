// Progreso do traballo actual na icona da barra de tarefas de Windows (verde co avance, amarelo en pausa, indeterminado se aínda non hai dato).

import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";

export type TaskbarState = "none" | "indeterminate" | "normal" | "paused";

let last = "";

/** `pct` vai de 0 a 1. Só fala co sistema cando algo cambia (un cambio de porcentaxe enteiro). */
export function setTaskbar(state: TaskbarState, pct = 0) {
  const progress = Math.round(Math.max(0, Math.min(1, pct)) * 100);
  const key = `${state}|${state === "normal" || state === "paused" ? progress : 0}`;
  if (key === last) return;
  last = key;
  const status = { none: ProgressBarStatus.None, indeterminate: ProgressBarStatus.Indeterminate, normal: ProgressBarStatus.Normal, paused: ProgressBarStatus.Paused }[state];
  try {
    getCurrentWindow().setProgressBar({ status, progress }).catch(() => {});
  } catch {
    // fóra da app (na web) non hai barra de tarefas
  }
}
