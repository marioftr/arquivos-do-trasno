// Proba da versión web con Edge sen ventá (CDP): constrúe, serve dist-web e fai o que faría unha persoa nun móbil (390 px) e nun
// ordenador (1280 px): abrir ferramentas, elixir ficheiros, converter, xuntar PDF, comprobar que non hai desprazamento lateral, que
// os controis miden polo menos 44 px e que o texto chega ao contraste AA nos dous temas.
// Uso: npm run test:web
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const EDGE = ["C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"].find((p) => fs.existsSync(p));
if (!EDGE) throw new Error("Non atopo Edge nin Chrome.");

const build = spawnSync(process.platform === "win32" ? "npm.cmd" : "npm", ["run", "build:web"], { cwd: repo, stdio: "ignore", shell: process.platform === "win32" });
if (build.status !== 0) throw new Error("Non compila a versión web.");
const preview = spawn(process.platform === "win32" ? "npx.cmd" : "npx", ["vite", "preview", "-c", "vite.web.config.ts", "--port", "1422", "--strictPort"], { cwd: repo, stdio: "ignore", shell: process.platform === "win32" });
for (let i = 0; i < 40; i++) {
  try {
    if ((await fetch("http://localhost:1422/")).ok) break;
  } catch {
    await sleep(250);
  }
}
// Perfís de execucións anteriores que quedaron sen borrar (pechadas a medias, ou con Edge aínda soltándoos).
for (const d of fs.readdirSync(os.tmpdir())) {
  if (!d.startsWith("trasno-web-")) continue;
  try {
    fs.rmSync(path.join(os.tmpdir(), d), { recursive: true, force: true, maxRetries: 3, retryDelay: 300 });
  } catch {
    // aínda en uso: queda para a próxima
  }
}
const profile = fs.mkdtempSync(path.join(os.tmpdir(), "trasno-web-"));
const edge = spawn(EDGE, ["--headless=new", "--remote-debugging-port=9333", `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu", "about:blank"], { stdio: "ignore" });
let page = null;
for (let i = 0; i < 60 && !page; i++) {
  await sleep(300);
  try {
    page = (await (await fetch("http://127.0.0.1:9333/json")).json()).find((t) => t.type === "page");
  } catch {
    // aínda non arrancou
  }
}
if (!page) throw new Error("Edge non abriu.");
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pend = new Map();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && pend.has(d.id)) (pend.get(d.id)(d), pend.delete(d.id));
};
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expr) => {
  const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.result?.exceptionDetails) throw new Error("JS: " + (r.result.exceptionDetails.exception?.description ?? "erro"));
  return r.result?.result?.value;
};
const view = (w, h, mobile) => send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: mobile ? 2 : 1, mobile });
const go = async (hash) => (await ev(`location.hash=${JSON.stringify(hash)}`), await sleep(500));

const TOOLS = ["converter", "redimensionar", "comprimir", "restaurar", "xirar", "ocr", "quitar-fondo", "unir-pdf", "dividir-pdf", "xirar-pdf", "imaxes-a-pdf", "pdf-imaxes", "pdf-texto", "comprimir-pdf", "audio", "cortar", "gif", "transcribir", "traducir", "recortar", "dividir-imaxe", "xuntar-imaxes", "iconas", "info-imaxe", "ordenar-pdf", "recortar-pdf", "marca-pdf", "numeros-pdf", "limpar-pdf", "info-pdf", "video", "axustar", "unir-audios", "fotograma", "converter-subs", "resincronizar", "svg", "doc-texto"];
const NET = !!process.env.TRASNO_WEB_NET; // as probas que descargan motores e modelos (uns cantos centos de MB) só se piden
let fails = 0;
const ok = (cond, what, detail = "") => {
  if (!cond) fails++;
  console.log(`  ${cond ? "✓" : "✗"} ${what}${!cond && detail ? " → " + detail : ""}`);
};

// ---- axudas dentro da páxina
const HELP = `window.__t = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  png: (w, h, c, name) => new Promise((r) => { const k = document.createElement('canvas'); k.width = w; k.height = h; const g = k.getContext('2d'); g.fillStyle = '#2a6fd0'; g.fillRect(0, 0, w, h); g.fillStyle = c; g.beginPath(); g.arc(w / 2, h / 2, h / 3, 0, 7); g.fill(); k.toBlob((b) => r(new File([b], name, { type: 'image/png' })), 'image/png'); }),
  feed: async (files) => { const dt = new DataTransfer(); files.forEach((f) => dt.items.add(f)); const i = document.querySelector('input[type=file]'); i.files = dt.files; i.dispatchEvent(new Event('change', { bubbles: true })); await window.__t.sleep(600); },
  go: async () => { document.querySelector('[data-testid=go]').click(); await window.__t.sleep(2200); },
  results: () => [...document.querySelectorAll('.results li')].map((l) => l.innerText.replace(/\\s+/g, ' ')),
};`;
const MEASURE = fs.readFileSync(path.join(repo, "scripts", "e2e", "scenarios", "contraste.mjs"), "utf8").match(/const MEASURE = `([\s\S]*?)`;/)[1].replace(/\\\\/g, "\\");

try {
  await send("Page.enable");
  await send("Page.navigate", { url: "http://localhost:1422/" });
  await sleep(1500);
  // O idioma do navegador de proba pode non ser o galego: fíxase antes de empezar.
  await ev("localStorage.setItem('arquivos-do-trasno.lang', 'gl'); location.reload()");
  await sleep(1500);
  await ev(HELP);

  for (const [label, w, h, mobile] of [["móbil 390 px", 390, 844, true], ["móbil estreito 320 px", 320, 640, true], ["ordenador 1280 px", 1280, 800, false]]) {
    console.log(`\n▶ ${label}`);
    await view(w, h, mobile);
    await go("");
    await ev("localStorage.clear(); document.documentElement.lang='gl'");
    await sleep(200);
    ok((await ev(`document.querySelectorAll('a.card').length`)) === 0 && (await ev(`!!document.querySelector('.hero')`)), "o inicio presenta a web (sen a lista de ferramentas)");
    await go("#/ferramentas");
    const cards = await ev(`document.querySelectorAll('a.card').length`);
    ok(cards === TOOLS.length, `a páxina de ferramentas ten as ${TOOLS.length}`, String(cards));
    await ev(`(() => { const i = document.querySelector('input[type=search]'); i.value = 'subt'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await sleep(150);
    ok((await ev(`document.querySelectorAll('a.card').length`)) === 4, "a busca filtra («subt» deixa as 4 que falan de subtítulos)");
    await ev(`(() => { const i = document.querySelector('input[type=search]'); i.value = ''; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await go("#/ferramentas/pdf");
    ok((await ev(`[...document.querySelectorAll('a.card')].length`)) === 13, "o filtro de grupo deixa as de PDF");
    for (const hash of ["", "#/ferramentas", "#/descarga", "#/privacidade", ...TOOLS.map((t) => `#/${t}`)]) {
      await go(hash);
      const m = await ev(`({ over: document.documentElement.scrollWidth - innerWidth, small: [...document.querySelectorAll('button:not(:disabled):not(.sr-only), a.card, a.chip, a.btn, .nav a, .round, select, input[type=text], input[type=search]')].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.height < 43.5 || r.width < 43.5) }).map((e) => (e.getAttribute('aria-label') || e.textContent).trim().slice(0, 24)) })`);
      ok(m.over <= 0, `${hash || "inicio"}: sen desprazamento lateral`, `${m.over}px`);
      ok(m.small.length === 0, `${hash || "inicio"}: controis de 44 px ou máis`, m.small.join(", "));
    }
  }

  console.log("\n▶ converter imaxes (móbil)");
  await view(390, 844, true);
  await go("#/converter");
  await ev(`(async () => { await __t.feed([await __t.png(1200, 800, '#d01818', 'foto.png'), await __t.png(800, 1000, '#e8c020', 'retrato.png')]); })()`);
  ok((await ev(`document.querySelectorAll('.files .list li').length`)) === 2, "elixe dúas imaxes");
  await sleep(600);
  ok((await ev(`[...document.querySelectorAll('.files .thumb')].filter((i) => i.tagName === 'IMG' && i.naturalWidth > 0).length`)) === 2, "cada unha ten a súa miniatura");
  ok((await ev(`document.querySelector('[data-testid=go]').innerText.trim()`)) === "Converter 2 imaxes", "o botón di cantas converte");
  await ev(`__t.go()`);
  const res = await ev(`__t.results()`);
  ok(res.length === 2 && res[0].startsWith("foto.jpg") && res[1].startsWith("retrato.jpg"), "saen dous JPG cos nomes novos", res.join(" | "));
  ok(/→/.test(res[0] ?? ""), "cada resultado di canto pesaba e canto pesa agora", res[0]);

  console.log("\n▶ imaxes a PDF, dividir e unir");
  await go("#/imaxes-a-pdf");
  await ev(`(async () => { await __t.feed([await __t.png(1200, 800, '#d01818', 'a.png'), await __t.png(800, 1000, '#e8c020', 'b.png'), await __t.png(900, 900, '#20c040', 'c.png')]); })()`);
  ok((await ev(`document.querySelectorAll('.files .list li').length`)) === 3, "tres imaxes na lista");
  await ev(`document.querySelector('.files .list li:last-child .ib:nth-last-child(3)')?.click()`);
  await sleep(150);
  ok((await ev(`document.querySelector('.files .list li:nth-child(2) .name').textContent`)) === "c.png", "subir unha imaxe cambia a orde");
  await ev(`__t.go()`);
  const pdf = await ev(`__t.results()`);
  ok(pdf.length === 1 && /3 páxinas/.test(pdf[0]), "sae un PDF de 3 páxinas", pdf.join(" | "));
  await ev(`(async () => { window.__grab = []; HTMLAnchorElement.prototype.click = function () { if (this.download) window.__grab.push(this.href); }; document.querySelector('.results .save').click(); await __t.sleep(200); window.__pdf = new File([await (await fetch(window.__grab[0])).blob()], 'tres.pdf', { type: 'application/pdf' }); })()`);
  ok((await ev(`window.__pdf.size`)) > 1000, "o botón Gardar entrega o ficheiro");
  await go("#/dividir-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf]); const t = document.querySelector('input[type=text]'); t.value = '2-3'; t.dispatchEvent(new Event('input', { bubbles: true })); await __t.go(); })()`);
  const sp = await ev(`__t.results()`);
  ok(sp.length === 1 && /2 páxinas/.test(sp[0]), "dividir 2-3 deixa un PDF de 2 páxinas", sp.join(" | "));
  await ev(`(async () => { const t = document.querySelector('input[type=text]'); t.value = '9'; t.dispatchEvent(new Event('input', { bubbles: true })); await __t.go(); })()`);
  ok(/sae do documento/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "un intervalo fóra do documento di o motivo");
  await go("#/pdf-imaxes");
  await ev(`(async () => { await __t.feed([window.__pdf]); await __t.go(); })()`);
  const pi = await ev(`__t.results()`);
  ok(pi.length === 3 && pi[0].startsWith("tres-p1.jpg"), "PDF a imaxes deixa unha por páxina", pi.join(" | "));
  await go("#/comprimir-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf]); await __t.go(); })()`);
  ok((await ev(`__t.results()`)).length === 1, "comprimir PDF devolve un ficheiro (menor ou igual)");
  await go("#/unir-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf, window.__pdf]); await __t.go(); })()`);
  ok(/6 páxinas/.test((await ev(`__t.results()`)).join()), "unir dous PDF de 3 páxinas dá 6");

  console.log("\n▶ restaurar imaxes e PDF a texto");
  await go("#/restaurar");
  await ev(`(async () => { await __t.feed([await __t.png(600, 400, '#808080', 'escura.png')]); await __t.go(); })()`);
  const me = await ev(`__t.results()`);
  ok(me.length === 1 && me[0].startsWith("escura-restaurado.png"), "restaurar (automático) dá un ficheiro novo", me.join(" | "));
  for (const mode of ["light", "doc", "bw", "denoise", "sharp"]) {
    await ev(`(async () => { document.querySelector('input[name=restaurar-mode][value=${mode}]').click(); await __t.sleep(100); await __t.go(); })()`);
    const r = await ev(`__t.results()`);
    ok(r.length === 1 && /×/.test(r[0]), `restaurar: ${mode}`, r.join(" | "));
  }
  await go("#/pdf-texto");
  await ev(`(async () => { await __t.feed([window.__pdf]); await __t.go(); })()`);
  ok(/Non atopei texto/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "PDF a texto avisa se o PDF só ten imaxes");

  console.log("\n▶ máis ferramentas de imaxe");
  const txt = `(document.querySelector('.results textarea')?.value ?? '')`;
  await go("#/recortar");
  await ev(`(async () => { await __t.feed([await __t.png(1200, 800, '#d01818', 'foto.png')]); await __t.go(); })()`);
  let rr = await ev(`__t.results()`);
  ok(rr.length === 1 && /800 × 800/.test(rr[0]), "recortar a 1:1 dá 800 × 800", rr.join(" | "));
  await go("#/dividir-imaxe");
  await ev(`(async () => { await __t.feed([await __t.png(900, 600, '#d01818', 'tira.png')]); await __t.go(); })()`);
  rr = await ev(`__t.results()`);
  ok(rr.length === 3 && /300 × 600/.test(rr[0]) && rr[0].startsWith("tira-1.png"), "dividir en 3 × 1 dá tres partes de 300 × 600", rr.join(" | "));
  await go("#/xuntar-imaxes");
  await ev(`(async () => { await __t.feed([await __t.png(400, 300, '#d01818', 'a.png'), await __t.png(400, 200, '#20c040', 'b.png')]); await __t.go(); })()`);
  rr = await ev(`__t.results()`);
  ok(rr.length === 1 && /400 × 500/.test(rr[0]), "xuntar dúas imaxes en vertical dá 400 × 500", rr.join(" | "));
  await go("#/iconas");
  await ev(`(async () => { await __t.feed([await __t.png(600, 600, '#d01818', 'logo.png')]); await __t.go(); })()`);
  rr = await ev(`__t.results()`);
  ok(rr.length === 5 && rr[0].startsWith("logo.ico") && rr.some((x) => x.startsWith("logo-512.png")), "iconas: un .ico e catro PNG", rr.join(" | "));
  await go("#/info-imaxe");
  await ev(`(async () => { await __t.feed([await __t.png(600, 400, '#d01818', 'dato.png')]); await __t.go(); })()`);
  ok(/Dimensións: 600 × 400 px/.test(await ev(txt)), "información da imaxe: dimensións", await ev(txt));

  console.log("\n▶ máis ferramentas de PDF");
  const setText = (v) => ev(`(() => { const t = document.querySelector('input[type=text]'); t.value = ${JSON.stringify(v)}; t.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const pick = (name, value) => ev(`(async () => { document.querySelector('input[name=${name}][value="${value}"]').click(); await __t.sleep(100); })()`);
  await go("#/ordenar-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf]); })()`);
  await setText("1");
  await ev(`__t.go()`);
  ok(/2 páxinas/.test((await ev(`__t.results()`)).join()), "ordenar: quitar a páxina 1 deixa 2 páxinas");
  await pick("ordenar-pdf-mode", "order");
  await setText("3, 1, 1");
  await ev(`__t.go()`);
  ok(/3 páxinas/.test((await ev(`__t.results()`)).join()), "ordenar: unha orde nova con repetición dá 3 páxinas");
  await pick("ordenar-pdf-mode", "reverse");
  await ev(`__t.go()`);
  ok(/3 páxinas/.test((await ev(`__t.results()`)).join()), "ordenar: dar a volta mantén 3 páxinas");
  for (const [id, what] of [["recortar-pdf", "recortar márxenes"], ["marca-pdf", "marca de auga"], ["numeros-pdf", "numerar páxinas"], ["limpar-pdf", "limpar metadatos"]]) {
    await go(`#/${id}`);
    await ev(`(async () => { await __t.feed([window.__pdf]); await __t.go(); })()`);
    const o = await ev(`__t.results()`);
    ok(o.length === 1 && /\.pdf/.test(o[0]), `${what} devolve un PDF`, o.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
  }
  await go("#/marca-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf]); })()`);
  await setText("");
  await ev(`__t.go()`);
  ok(/Escribe o texto/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "a marca de auga baleira di o motivo");
  await go("#/info-pdf");
  await ev(`(async () => { await __t.feed([window.__pdf]); await __t.go(); })()`);
  ok(/Páxinas: 3/.test(await ev(txt)), "información do PDF: 3 páxinas", await ev(txt));

  console.log("\n▶ SVG a imaxe");
  const SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><circle cx="100" cy="50" r="40" fill="#ff0000"/></svg>';
  // Garda o resultado nº `i` e devolve (blob → bytes en base64) para mirar o que hai dentro.
  await ev(`window.__saved = async (i) => { window.__grab = []; HTMLAnchorElement.prototype.click = function () { if (this.download) window.__grab.push(this.href); }; document.querySelectorAll('.results li')[i].querySelector('.save:last-of-type').click(); await __t.sleep(250); return await (await fetch(window.__grab[0])).blob(); };
    window.__px = async (blob, x, y) => { const b = await createImageBitmap(blob); const c = document.createElement('canvas'); c.width = b.width; c.height = b.height; const g = c.getContext('2d'); g.drawImage(b, 0, 0); return { w: b.width, h: b.height, p: [...g.getImageData(x, y, 1, 1).data] }; };`);
  await go("#/svg");
  await ev(`(async () => { await __t.feed([new File([${JSON.stringify(SVG)}], 'forma.svg', { type: 'image/svg+xml' })]); await __t.go(); })()`);
  let sv = await ev(`__t.results()`);
  ok(sv.length === 1 && sv[0].startsWith("forma.png") && /200 × 100/.test(sv[0]), "SVG a PNG co tamaño do SVG (200 × 100)", sv.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
  let px = await ev(`(async () => { const r = await __px(await __saved(0), 100, 50); const c = await __px(await __saved(0), 2, 2); return { centre: r.p, corner: c.p, w: r.w, h: r.h }; })()`);
  ok(px.centre[0] > 240 && px.centre[1] < 15 && px.centre[3] === 255, "o círculo sae vermello no centro", px.centre.join());
  ok(px.corner[3] === 0, "o fondo sae transparente por defecto", px.corner.join());
  await setText("400");
  await ev(`__t.go()`);
  ok(/400 × 200/.test((await ev(`__t.results()`)).join()), "ao ancho 400 a altura segue a proporción (200)");
  await pick("svg-bg", "black");
  await ev(`__t.go()`);
  px = await ev(`(async () => (await __px(await __saved(0), 2, 2)).p)()`);
  ok(px.join() === "0,0,0,255", "co fondo negro, a esquina sae negra e opaca", px.join());
  await pick("svg-bg", "color");
  await ev(`(() => { const t = [...document.querySelectorAll('input[type=text]')].find((x) => x.id.endsWith('-color')); t.value = '#00ff00'; t.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await ev(`__t.go()`);
  px = await ev(`(async () => (await __px(await __saved(0), 2, 2)).p)()`);
  ok(px.join() === "0,255,0,255", "co fondo personalizado, a esquina sae da cor elixida", px.join());
  await ev(`(() => { const t = [...document.querySelectorAll('input[type=text]')].find((x) => x.id.endsWith('-color')); t.value = 'verde'; t.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await ev(`__t.go()`);
  ok(/hexadecimal/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "unha cor que non é hexadecimal di o motivo");
  await pick("svg-bg", "transparent");
  await pick("svg-format", "image/jpeg");
  await ev(`__t.go()`);
  px = await ev(`(async () => { const b = await __saved(0); return { t: b.type, p: (await __px(b, 2, 2)).p }; })()`);
  ok(px.t === "image/jpeg" && px.p[0] > 250 && px.p[1] > 250 && px.p[2] > 250, "o JPG co fondo transparente sae sobre branco", JSON.stringify(px));
  await ev(`(async () => { await __t.feed([new File(['isto non é un svg'], 'roto.svg', { type: 'image/svg+xml' })]); await __t.go(); })()`);
  ok(/non é un SVG válido/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "un SVG roto di o motivo");

  console.log("\n▶ documento a texto (Office de verdade, sen Office)");
  const fx = path.join(repo, "crates", "trasno-engine", "tests", "fixtures", "office");
  const b64 = (n) => fs.readFileSync(path.join(fx, n)).toString("base64");
  await ev(`window.__real = (n, b64) => new File([Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))], n, { type: 'application/octet-stream' }); window.__text = async (i) => await (await __saved(i)).text()`);
  const docs = {};
  for (const n of ["real.docx", "real.odt", "real.pptx", "real.odp", "real.xlsx", "real.ods"]) docs[n] = b64(n);
  const load = (names) => ev(`(async () => { await __t.feed([${names.map((n) => `__real(${JSON.stringify(n)}, ${JSON.stringify(docs[n])})`).join(",")}]); })()`);
  // Cada caso empeza dunha pantalla limpa (se non, os ficheiros anteriores seguen na lista).
  const doc = async (names, fmt) => {
    await go("");
    await go("#/doc-texto");
    await load(names);
    await pick("doc-texto-format", fmt);
    await ev(`__t.go()`);
  };
  const warn = () => ev(`document.querySelector('.results .warn')?.innerText ?? ''`);
  await doc(["real.docx"], "md");
  let dt = await ev(`__text(0)`);
  ok(dt.includes("## A noite") && dt.includes("Era unha *moi* **escura** noite, con acentos: ñ á ç.") && dt.includes("- Primeiro\n- Segundo") && dt.includes("Nome | Idade") && dt.includes("## O día"), "DOCX a Markdown: capítulos, énfase, listas e táboas", dt);
  await doc(["real.odt"], "md");
  dt = await ev(`__text(0)`);
  ok(/## A noite/.test(dt) && /Ana \| 31/.test(dt) && /\*moi\* \*\*escura\*\*/.test(dt), "ODT a Markdown", dt);
  await doc(["real.pptx"], "txt");
  dt = await ev(`__text(0)`);
  ok(dt.indexOf("Benvida") >= 0 && dt.indexOf("Benvida") < dt.indexOf("Nota do orador") && dt.indexOf("Nota do orador") < dt.indexOf("Peche") && dt.includes("Grazas"), "PPTX a TXT: diapositivas en orde e notas do orador", dt);
  await doc(["real.odp"], "txt");
  dt = await ev(`__text(0)`);
  ok(/Benvida[\s\S]*Primeiro punto[\s\S]*Peche/.test(dt), "ODP a TXT", dt);
  await doc(["real.xlsx"], "csv");
  dt = await ev(`__text(0)`);
  ok(dt === 'Nome,Cidade,Data,Total\r\n"Ana, a de Lugo",Ourense,2024-01-01,0.3\r\n\r\nFin,,2024-01-01 12:00,TRUE\r\n', "XLSX a CSV: comiñas, datas e cifras", JSON.stringify(dt));
  await doc(["real.ods"], "csv");
  ok(/^Nome,Cidade,Data,Total\r\n"Ana, a de Lugo",Ourense,/.test(await ev(`__text(0)`)), "ODS a CSV");
  await doc(["real.xlsx"], "md");
  dt = await ev(`__text(0)`);
  ok(dt.includes("## Outra") && dt.includes("| Nome | Cidade | Data | Total |") && dt.includes("| --- | --- | --- | --- |"), "XLSX a Markdown: unha táboa por folla", dt);
  await doc(["real.docx", "real.xlsx"], "epub");
  const epub = await ev(`(async () => { const b = await __saved(0); const u = new Uint8Array(await b.arrayBuffer()); return { head: new TextDecoder().decode(u.slice(30, 58)), res: __t.results() }; })()`);
  ok(/^mimetypeapplication\/epub\+zip/.test(epub.head) && /2 capítulos/.test(epub.res[0]), "DOCX a EPUB: ZIP co mimetype primeiro e dous capítulos", JSON.stringify(epub));
  ok(epub.res.length === 1 && /Só os documentos e as presentacións van a EPUB/.test(await warn()), "no mesmo lote, a folla de cálculo a EPUB di o motivo e o resto sae", await warn());
  await doc(["real.docx"], "csv");
  ok(/Só as follas de cálculo van a CSV/.test(await warn()), "un documento a CSV di o motivo", await warn());
  await go("");
  await go("#/doc-texto");
  await pick("doc-texto-format", "txt");
  await ev(`(async () => { await __t.feed([new File(['non son un zip'], 'roto.docx')]); await __t.go(); })()`);
  ok(/non é un paquete válido/.test(await warn()), "un DOCX estragado di o motivo", await warn());
  await go("");
  await go("#/doc-texto");
  await pick("doc-texto-format", "txt");
  await ev(`(async () => { const h = new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1, 0, 0]); await __t.feed([new File([h], 'cifrado.docx')]); await __t.go(); })()`);
  ok(/contrasinal/.test(await warn()), "un documento con contrasinal ou antigo di o motivo", await warn());

  console.log("\n▶ subtítulos");
  const SRT = "1\\n00:00:01,000 --> 00:00:03,000\\nOla\\n\\n2\\n00:00:04,000 --> 00:00:05,500\\nAdeus\\n";
  await go("#/converter-subs");
  await ev(`(async () => { await __t.feed([new File(['${SRT}'], 'a.srt', { type: 'application/x-subrip' })]); })()`);
  await pick("converter-subs-format", "vtt");
  await ev(`__t.go()`);
  ok(/^WEBVTT/.test(await ev(txt)), "converter subtítulos a VTT: o texto empeza por WEBVTT");
  const vttName = await ev(`__t.results()`);
  ok(vttName.length === 1 && vttName[0].startsWith("a.vtt"), "converter subtítulos: sae a.vtt", vttName.join(" | "));
  await go("#/resincronizar");
  await ev(`(async () => { await __t.feed([new File(['${SRT}'], 'a.srt', { type: 'application/x-subrip' })]); })()`);
  await setText("2,5");
  await ev(`__t.go()`);
  ok(/Ola/.test(await ev(txt)) && /2 subtítulos/.test((await ev(`__t.results()`)).join()), "resincronizar desprazando 2,5 s", (await ev(`__t.results()`)).join(" | "));
  await setText("");
  await ev(`__t.go()`);
  ok(/Escribe canto/.test(await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)), "resincronizar sen cambios di o motivo");

  console.log("\n▶ modelos descargados");
  await ev(`(async () => { for (const n of await caches.keys()) if (!n.startsWith('trasno-web')) await caches.delete(n); })()`);
  await go("#/quitar-fondo");
  await sleep(400);
  ok(!/Descargado/.test(await ev(`document.querySelector('.seg label.on')?.innerText ?? ''`)), "sen modelo, a opción amosa o tamaño e non «Descargado»");
  ok(!/sen conexión|primeira vez/.test(await ev(`document.body.innerText`)), "a pantalla non repite frases baleiras sobre a conexión");
  await ev(`(async () => { const c = await caches.open('trasno-models'); await c.put('https://huggingface.co/BritishWerewolf/U-2-Netp/resolve/main/onnx/model.onnx', new Response('x')); })()`);
  await go("");
  await go("#/quitar-fondo");
  await sleep(500);
  ok(/Descargado/.test(await ev(`document.querySelector('.seg label.on')?.innerText ?? ''`)), "co modelo gardado, a opción elixida di «Descargado»");
  await ev(`(async () => { await caches.delete('trasno-models'); })()`);

  console.log("\n▶ recoñecer texto (OCR, sen rede)");
  await go("#/ocr");
  await ev(`(async () => { const f = await new Promise((r) => { const k = document.createElement('canvas'); k.width = 1000; k.height = 300; const g = k.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, 1000, 300); g.fillStyle = '#000'; g.font = '56px Arial'; g.fillText('Ola mundo, isto é unha proba', 40, 120); g.fillText('de recoñecemento de texto.', 40, 220); k.toBlob((b) => r(new File([b], 'proba.png', { type: 'image/png' }))); }); await __t.feed([f]); document.querySelector('[data-testid=go]').click(); })()`);
  await ev(`(async () => { for (let i = 0; i < 90 && !document.querySelector('.results textarea') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
  const ocr = await ev(`document.querySelector('.results textarea')?.value ?? document.querySelector('.results .warn')?.innerText ?? ''`);
  ok(/Ola mundo/.test(ocr) && /proba/.test(ocr), "le o texto en galego", ocr);
  ok((await ev(`document.querySelector('.results .sub')?.innerText`)).includes("palabras"), "di cantas palabras leu");

  if (NET) {
    console.log("\n▶ audio e tradución (con rede: motores e modelos de internet)");
    await go("#/audio");
    await ev(`(async () => { const sr = 16000, n = sr * 2, buf = new ArrayBuffer(44 + n * 2), dv = new DataView(buf); const w = (o, s) => [...s].forEach((c, i) => dv.setUint8(o + i, c.charCodeAt(0))); w(0, 'RIFF'); dv.setUint32(4, 36 + n * 2, true); w(8, 'WAVEfmt '); dv.setUint32(16, 16, true); dv.setUint16(20, 1, true); dv.setUint16(22, 1, true); dv.setUint32(24, sr, true); dv.setUint32(28, sr * 2, true); dv.setUint16(32, 2, true); dv.setUint16(34, 16, true); w(36, 'data'); dv.setUint32(40, n * 2, true); for (let i = 0; i < n; i++) dv.setInt16(44 + i * 2, Math.sin(i * 2 * Math.PI * 440 / sr) * 12000, true); await __t.feed([new File([buf], 'tono.wav', { type: 'audio/wav' })]); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 120 && !document.querySelector('.results li') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const au = await ev(`__t.results()`);
    ok(au.length === 1 && au[0].startsWith("tono.mp3"), "converte un WAV a MP3 co motor de FFmpeg", au.join(" | "));
    // Máis audio e vídeo con FFmpeg: un WAV curto e un vídeo gravado no propio navegador.
    await ev(`window.__wav = (name, secs, hz) => { const sr = 16000, n = sr * secs, buf = new ArrayBuffer(44 + n * 2), dv = new DataView(buf); const w = (o, s) => [...s].forEach((c, i) => dv.setUint8(o + i, c.charCodeAt(0))); w(0, 'RIFF'); dv.setUint32(4, 36 + n * 2, true); w(8, 'WAVEfmt '); dv.setUint32(16, 16, true); dv.setUint16(20, 1, true); dv.setUint16(22, 1, true); dv.setUint32(24, sr, true); dv.setUint32(28, sr * 2, true); dv.setUint16(32, 2, true); dv.setUint16(34, 16, true); w(36, 'data'); dv.setUint32(40, n * 2, true); for (let i = 0; i < n; i++) dv.setInt16(44 + i * 2, Math.sin(i * 2 * Math.PI * hz / sr) * 12000, true); return new File([buf], name, { type: 'audio/wav' }); }; window.__ok = true`);
    await go("#/unir-audios");
    await ev(`(async () => { await __t.feed([__wav('a.wav', 1, 440), __wav('b.wav', 1, 880)]); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 120 && !document.querySelector('.results li') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const un = await ev(`__t.results()`);
    ok(un.length === 1 && un[0].startsWith("a-unido.mp3"), "unir dous audios dá un MP3", un.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
    await go("#/axustar");
    await ev(`(async () => { await __t.feed([__wav('tono.wav', 2, 440)]); document.querySelector('input[name=axustar-mode][value=speed]').click(); await __t.sleep(100); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 120 && !document.querySelector('.results li') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const ax = await ev(`__t.results()`);
    ok(ax.length === 1 && ax[0].startsWith("tono-velocidade.mp3"), "velocidade: un audio máis rápido en MP3", ax.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
    await ev(`(async () => { window.__vid = await new Promise((res) => { const c = document.createElement('canvas'); c.width = 160; c.height = 120; const g = c.getContext('2d'); const rec = new MediaRecorder(c.captureStream(15), { mimeType: 'video/webm' }); const chunks = []; rec.ondataavailable = (e) => chunks.push(e.data); rec.onstop = () => res(new File(chunks, 'clip.webm', { type: 'video/webm' })); rec.start(); let n = 0; const t = setInterval(() => { g.fillStyle = 'hsl(' + n * 20 + ',70%,50%)'; g.fillRect(0, 0, 160, 120); n++; if (n > 20) { clearInterval(t); rec.stop(); } }, 66); }); })()`);
    await go("#/fotograma");
    await ev(`(async () => { await __t.feed([window.__vid]); const t = document.querySelector('input[type=text]'); t.value = '0.3'; t.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 120 && !document.querySelector('.results li') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const fo = await ev(`__t.results()`);
    ok(fo.length === 1 && fo[0].startsWith("clip-fotograma.jpg"), "fotograma: unha imaxe JPG do vídeo", fo.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
    await go("#/video");
    await ev(`(async () => { await __t.feed([window.__vid]); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 180 && !document.querySelector('.results li') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const vi = await ev(`__t.results()`);
    ok(vi.length === 1 && vi[0].startsWith("clip-comprimido.mp4"), "comprimir vídeo dá un MP4", vi.join(" | ") + (await ev(`document.querySelector('.results .warn')?.innerText ?? ''`)));
    await go("#/traducir");
    await ev(`(async () => { await __t.feed([new File(['1\\n00:00:01,000 --> 00:00:03,000\\nGood morning, how are you today?\\n'], 'a.srt', { type: 'application/x-subrip' })]); document.querySelector('input[name=traducir-to][value=spa]').click(); document.querySelector('[data-testid=go]').click(); for (let i = 0; i < 240 && !document.querySelector('.results textarea') && !document.querySelector('.results .warn'); i++) await __t.sleep(1000); })()`);
    const tr = await ev(`document.querySelector('.results textarea')?.value ?? document.querySelector('.results .warn')?.innerText ?? ''`);
    ok(/buenos d[ií]as/i.test(tr), "traduce subtítulos do inglés ao castelán", tr);
  }

  console.log("\n▶ contraste e idioma");
  for (const [hash, label] of [["", "inicio"], ["#/ferramentas", "ferramentas"], ["#/descarga", "descarga"], ["#/converter", "converter"], ["#/dividir-pdf", "dividir"]]) {
    await go(hash);
    for (const theme of ["dark", "light"]) {
      await ev(`document.documentElement.dataset.theme = ${JSON.stringify(theme)}`);
      await sleep(150);
      const bad = await ev(MEASURE);
      ok(bad.length === 0, `${label} (${theme === "dark" ? "escuro" : "claro"}): contraste AA`, bad.slice(0, 3).map((b) => `«${b.text}» ${b.ratio}:1`).join(" | "));
    }
  }
  await go("");
  await ev(`localStorage.setItem('arquivos-do-trasno.lang', 'en'); location.reload()`);
  await sleep(1500);
  await go("#/ferramentas");
  ok(/Convert images/.test(await ev(`document.body.innerText`)), "o inglés tradúcese");
} finally {
  try {
    ws.close();
  } catch {
    // xa pechado
  }
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/F", "/T", "/PID", String(edge.pid)]);
    spawnSync("taskkill", ["/F", "/T", "/PID", String(preview.pid)]);
  } else {
    edge.kill();
    preview.kill();
  }
  await sleep(500);
  try {
    // Windows ten o perfil bloqueado un instante despois de pechar Edge: reintenta ata soltalo.
    fs.rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });
  } catch {
    // Se segue bloqueado, a seguinte execución bórrao ao arrancar.
  }
}
console.log(fails ? `\n✗ ${fails} comprobación(s) fallaron.` : "\n✓ Todo en orde.");
process.exit(fails ? 1 : 0);
