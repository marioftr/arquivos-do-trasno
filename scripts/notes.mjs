// Escribe as notas dunha versión a partir de src/lib/changelog.ts: node scripts/notes.mjs v0.1.3
// A publicación en GitHub usa isto como texto da release, e a app le a sección do seu idioma
// (marcadores <!-- gl -->, <!-- es --> e <!-- en -->) para amosar un resumo antes de actualizar.

import { readFileSync } from "node:fs";

const version = (process.argv[2] ?? "").replace(/^v/, "");
const src = readFileSync(new URL("../src/lib/changelog.ts", import.meta.url), "utf8");
const body = src.slice(src.indexOf("export const CHANGELOG"));
const list = new Function(body.replace(/^export const CHANGELOG[^=]*=/, "return "))();
const rel = list.find((r) => r.version === version);
if (!rel) {
  console.error(`Non hai entrada para ${version} en changelog.ts`);
  process.exit(1);
}
const names = { gl: "Galego", es: "Español", en: "English" };
// Descrición curta do programa: o primeiro que se le na páxina da release. Os cambios van debaixo, en pequeno.
const about = {
  gl: "**Arquivos do Trasno** converte, comprime e edita audio, vídeo, imaxes, PDF e libros no teu ordenador, sen subir nada a ningún servidor. Descarga o instalador para Windows máis abaixo.",
  es: "**Arquivos do Trasno** convierte, comprime y edita audio, vídeo, imágenes, PDF y libros en tu ordenador, sin subir nada a ningún servidor. Descarga el instalador para Windows más abajo.",
  en: "**Arquivos do Trasno** converts, compresses and edits audio, video, images, PDF and books on your computer, without uploading anything to a server. Download the Windows installer below.",
};
const out = [];
for (const lang of ["gl", "es", "en"]) {
  // Galego á vista; castelán e inglés pregados. A app só le as viñetas «- » de cada idioma (os marcadores <!-- gl --> etc.).
  const head = lang === "gl" ? [] : [`<details><summary>${names[lang]}</summary>`, ""];
  out.push(
    `<!-- ${lang} -->`,
    ...head,
    about[lang],
    "",
    `<sub>**${rel.title[lang]}**</sub>`,
    "",
    ...rel.changes.map((c) => `- <sub>${c[lang]}</sub>`),
    "",
    ...(lang === "gl" ? [] : ["</details>", ""]),
  );
}
console.log(out.join("\n"));
