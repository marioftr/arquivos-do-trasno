// Regras de texto da interface (ver docs/texto.md): se alguén as rompe, falla.
// Uso: npm run check:copy
//   1. Sen recheo: frases que o usuario xa dá por sabidas.
//   2. O trasno fala en primeira persoa nas mensaxes, avisos e erros («Non puiden…», non «O trasno non puido…»).
//      O historial de accións (noteAction) e a páxina «Sobre o trasno» están en terceira por deseño.
//   3. «Subtítulos», nunca «lexendas».
//   4. Unha «i» vai ao grano: máximo 140 caracteres, e é impersoal (nunca en primeira persoa).
//   5. Nin «Personalizado» con texto, nin explicacións en hover (`title`) que repitan o botón.
//   6. Axustes, Novidades e demais paneis fixos: todo o texto é impersoal (nada en primeira persoa).
//   7. Novidades: unha liña por función, de ata 90 caracteres e un máximo de 6 por versión (desde a 0.2.2).
//   8. Pestanas: Converter primeiro, Comprimir antes de Extraer, os metadatos (Metadatos, Etiquetas) xusto antes de «Información» e esta sempre a última.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const root = path.join(repo, "src");
const MAX_INFO = 140;
// Unha «i» é impersoal: nunca en primeira persoa («busco», «convirto», «só sei»…).
const FIRST_PERSON = /\b(busco|convirto|quito|axusto|comento|teño|preparo|parto|detecto|deixo|gardo|descargo|fago|vexo|estou|podo|atopo|intento|calculo|escribo|ignoro|elimino|engado|recoñezo|miro|só sei|non sei|uso (unha|a|o|un))\b/i;

const BANNED = [
  [/orixina(l|is) non se toca/i, "«o orixinal non se toca» sobreentendese: todo resultado é un ficheiro novo"],
  [/orixinal (queda intacto|queda como estaba|non cambia|non se modifica)/i, "«o orixinal non cambia» sobreentendese"],
  [/(son|audio|imaxe|vídeo|video) (non se toca|non se recodifica|cópiase sen tocar|queda igual)/i, "«o son non se toca» e semellantes sobreentendense"],
  [/recodifícase con calidade alta/i, "«recodifícase con calidade alta» é un detalle técnico que non axuda a quen usa a ferramenta"],
  [/crea un ficheiro novo/i, "«crea un ficheiro novo» sobreentendese"],
  [/m[áa]is informaci[óo]n/i, "liñas xenéricas de «Máis información»: a «i» vai ao carón do que explica"],
  [/recodif[íi]case con moita calidade/i, "recheo sobre a recodificación da imaxe"],
  [/Valores propios/, "«Personalizado» xa se entende sen texto de máis"],
  [/value: "custom", label: \$t\("Personalizado"\), hint/, "«Personalizado» non leva explicación"],
  [/title=\{\$t\(HINTS\[/, "as explicacións van nunha «i», non en hover"],
  [/lexenda/i, "en galego, «subtítulos» (nunca «lexendas»)"],
  [/\b[Oo] trasno (non|só|está|ten|vai|usa|garda|busca|precisa|descarg\w+|comprim\w+|convirt\w+|prepara|ajusta|quita|atopa|atopou|leu|ve|fai|di|pregunta|comenta|volve|rebuscou|deixou|rematou)\b/, "o trasno fala en primeira persoa («Non atopo…», «Deixei…»)"],
];

const files = [];
(function walk(d, ext) {
  if (!fs.existsSync(d)) return;
  for (const f of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, f.name);
    if (f.isDirectory()) {
      if (f.name !== "locales" && f.name !== "node_modules") walk(p, ext);
    } else if (ext.test(f.name) && !/(legal|changelog)[.]ts$/.test(f.name)) files.push(p);
  }
})(root, /[.](svelte|ts)$/);
// A versión web (web/src) cumpre as mesmas regras.
(function walk(d) {
  if (!fs.existsSync(d)) return;
  for (const f of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, f.name);
    if (f.isDirectory()) walk(p);
    else if (/[.](svelte|ts)$/.test(f.name)) files.push(p);
  }
})(path.join(repo, "web", "src"));
for (const d of ["crates/trasno-engine/src", "crates/trasno-engine/tests", "src-tauri/src"]) {
  const dir = path.join(repo, d);
  if (fs.existsSync(dir)) for (const f of fs.readdirSync(dir)) if (f.endsWith(".rs")) files.push(path.join(dir, f));
}

// Paneis fixos de Axustes: a primeira persoa só vale nas mensaxes do trasno, nunca nun texto que sempre está aí.
const SETTINGS_FILE = /(General|News|Profiles|Shortcuts|Tools|Processes)Panel[.]svelte$|HubDialog[.]svelte$/;

// A terceira persoa é correcta no historial de accións, na descrición do trasno (Créditos) e nos consellos que o nomean.
const THIRD_OK = /noteAction\(|\bnote:|^\s*(\/\/|\*|\/\*)|faga o trasno|fai o trasno ao premelo|sobre o trasno|O trasno é un duende|Consellos do trasno|Comentario do trasno|Descargado polo trasno/i;
const ALLOW_FILE = /CreditsPanel[.]svelte$/;

let bad = 0;
const report = (f, i, why) => {
  console.log(`✗ ${path.relative(repo, f)}:${i + 1}  ${why}`);
  bad++;
};
for (const f of files) {
  const rs = f.endsWith(".rs");
  fs.readFileSync(f, "utf8")
    .split("\n")
    .forEach((l, i) => {
      const comment = /^\s*(\/\/|\*|\/\*)/.test(l);
      for (const [re, why] of BANNED) {
        if (!re.test(l)) continue;
        const voice = why.startsWith("o trasno fala");
        const lex = why.startsWith("en galego");
        if (voice && (THIRD_OK.test(l) || ALLOW_FILE.test(f))) continue;
        if (comment && !lex) continue; // os comentarios do código só se controlan polo vocabulario
        if (rs && !lex && !voice) continue;
        report(f, i, why);
      }
    });
}

// Unha «i» curta: hint/info/text das compoñentes e as entradas de hints.ts.
const INFO_RE = /(?:\bhint|\binfo|\btip)(?:=\{|: ?)\$?t?\(?\s*"((?:[^"\\]|\\.)*)"|<GroupNote[^>]*\btext=\{\$t\(\s*"((?:[^"\\]|\\.)*)"/g;
for (const f of files.filter((x) => !x.endsWith(".rs"))) {
  const s = fs.readFileSync(f, "utf8");
  const lines = s.split("\n");
  for (const m of s.matchAll(INFO_RE)) {
    const text = m[1] ?? m[2];
    const at = s.slice(0, m.index).split("\n").length - 1;
    if (text.length > MAX_INFO) report(f, at, `«i» de ${text.length} caracteres (máximo ${MAX_INFO}): «${text.slice(0, 50)}…»`);
    if (FIRST_PERSON.test(text)) report(f, at, `«i» en primeira persoa: «${text.slice(0, 50)}…»`);
  }
  if (f.endsWith("hints.ts")) {
    lines.forEach((l, i) => {
      const m = l.match(/^\s+"[^"]+":\s+"((?:[^"\\]|\\.)*)"/);
      if (m && m[1].length > MAX_INFO) report(f, i, `«i» de ${m[1].length} caracteres (máximo ${MAX_INFO}): «${m[1].slice(0, 50)}…»`);
      if (m && FIRST_PERSON.test(m[1])) report(f, i, `«i» en primeira persoa: «${m[1].slice(0, 50)}…»`);
    });
  }
}
for (const f of files.filter((x) => SETTINGS_FILE.test(x))) {
  fs.readFileSync(f, "utf8")
    .split("\n")
    .forEach((l, i) => {
      for (const m of l.matchAll(/\$t\(\s*"((?:[^"\\]|\\.)*)"/g)) {
        if (FIRST_PERSON.test(m[1])) report(f, i, `texto fixo en primeira persoa: «${m[1].slice(0, 50)}…»`);
      }
    });
}

// Novidades (changelog.ts): curtas e xerais. As versións anteriores á 0.2.2 quedan como estaban.
{
  const src = fs.readFileSync(path.join(root, "lib", "changelog.ts"), "utf8");
  const list = new Function(src.slice(src.indexOf("export const CHANGELOG")).replace(/^export const CHANGELOG[^=]*=/, "return "))();
  const num = (v) => v.split(".").map(Number);
  const older = (v) => {
    const [a, b, c] = num(v);
    return a === 0 && (b < 2 || (b === 2 && c < 2));
  };
  const at = src.split("\n").findIndex((l) => l.includes("export const CHANGELOG"));
  for (const r of list.filter((x) => !older(x.version))) {
    if (r.changes.length > 6) report(path.join(root, "lib", "changelog.ts"), at, `a ${r.version} ten ${r.changes.length} liñas (máximo 6): agrupa ou quita detalles`);
    for (const c of r.changes) {
      for (const k of ["gl", "es", "en"]) {
        if (c[k].length > 90) report(path.join(root, "lib", "changelog.ts"), at, `${r.version}: liña de ${c[k].length} caracteres (máximo 90), demasiado específica: «${c[k].slice(0, 50)}…»`);
      }
    }
  }
}

// Pestanas das ferramentas: «Información» ao final e os metadatos xusto antes.
{
  const f = path.join(root, "lib", "components", "Tools.svelte");
  const s = fs.readFileSync(f, "utf8");
  const from = s.indexOf("function tabsFor");
  const body = s.slice(from, s.indexOf("\n  }\n", from));
  const META = ["bookmeta", "pdfmeta", "tags"];
  for (let i = 0; i < body.length; i++) {
    if (body[i] !== "[") continue;
    let d = 0, j = i;
    for (; j < body.length; j++) {
      if (body[j] === "[") d++;
      else if (body[j] === "]" && --d === 0) break;
    }
    const ids = [...body.slice(i, j).matchAll(/\btab\("([a-z]+)"/g)].map((m) => m[1]);
    if (!ids.includes("info")) continue;
    const line = s.slice(0, from + i).split("\n").length - 1;
    if (ids[ids.length - 1] !== "info") report(f, line, "«Información» ten que ser a última pestana");
    if (ids.includes("convert") && ids[0] !== "convert") report(f, line, "«Converter» ten que ser a primeira pestana");
    const compress = ids.findIndex((x) => ["compress", "bookcompress", "optimize"].includes(x));
    const extract = ids.findIndex((x) => ["extract", "bookimg"].includes(x));
    if (compress >= 0 && extract >= 0 && compress > extract) report(f, line, "«Comprimir» vai antes de «Extraer»");
    const meta = ids.findIndex((x) => META.includes(x));
    if (meta >= 0 && meta !== ids.length - 2) report(f, line, "os metadatos van xusto antes de «Información»");
    i = j;
  }
}
console.log(bad ? `${bad} problema(s) de texto.` : "Textos en regra.");
process.exit(bad ? 1 : 0);
