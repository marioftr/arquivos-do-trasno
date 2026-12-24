// Avisos pequenos que o usuario pechou para un ficheiro concreto (por exemplo «Vista previa» dun AVI): non volven saír para ese
// ficheiro, e saen de novo cun ficheiro novo. Lémbranse entre execucións.

const KEY = "arquivos-do-trasno.avisos-pechados";
const MAX = 300;

function load(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/** `_ver` só serve para que Svelte volva avaliar despois de pechar un aviso. */
export const noteClosed = (kind: string, path: string, _ver = 0) => load().includes(`${kind}|${path}`);

export function closeNote(kind: string, path: string) {
  const list = load().filter((x) => x !== `${kind}|${path}`);
  list.push(`${kind}|${path}`);
  try {
    localStorage.setItem(KEY, JSON.stringify(list.slice(-MAX)));
  } catch {
    // sen almacenamento: o aviso só queda pechado nesta sesión
  }
}
