// Editar o texto de PDF na app real, con PDF de verdade: Word (Calibri, Times, Arial e Courier New incrustadas), Edge (Skia),
// pdf-lib (Helvetica sen anchos, páxinas de varios tamaños e xirada) e unha dixitalización (só imaxe).
// O resultado lese con pdf.js, que é outra implementación distinta da do motor.
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import * as pdfjs from "pdfjs-dist/legacy/build/pdf.mjs";
import { repo } from "../harness.mjs";

const FIX = path.join(repo, "crates", "trasno-engine", "tests", "fixtures", "pdf");
/** PDF feito á man: `objs` son os corpos dos obxectos desde o 1; o último é o catálogo. */
function build(objs) {
  let out = "%PDF-1.5\n";
  const off = [];
  objs.forEach((o, i) => {
    off.push(out.length);
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${off.map((x) => String(x).padStart(10, "0") + " 00000 n \n").join("")}`;
  return out + `trailer\n<< /Size ${objs.length + 1} /Root ${objs.length} 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
}
const stream = (s) => `<< /Length ${s.length} >>\nstream\n${s}\nendstream`;
const sha = (f) => crypto.createHash("sha256").update(fs.readFileSync(f)).digest("hex");

/** Texto de cada páxina (as pezas unidas por un espazo), lido con pdf.js. */
async function pagesText(file) {
  const doc = await pdfjs.getDocument({ data: new Uint8Array(fs.readFileSync(file)), verbosity: 0 }).promise;
  const out = [];
  for (let n = 1; n <= doc.numPages; n++) {
    const tc = await (await doc.getPage(n)).getTextContent();
    out.push(tc.items.map((i) => i.str).join(" ").replace(/\s+/g, " ").trim());
  }
  await doc.destroy();
  return out;
}

/** A letra (nome do obxecto de tipografía do PDF: «ABCDEF+Calibri» se vai subconxuntada e incrustada) do texto que contén `needle`. */
async function fontOfText(file, needle, pageNo = 1) {
  const doc = await pdfjs.getDocument({ data: new Uint8Array(fs.readFileSync(file)), verbosity: 0 }).promise;
  const page = await doc.getPage(pageNo);
  const tc = await page.getTextContent();
  await page.getOperatorList();
  const it = tc.items.find((i) => i.str.includes(needle));
  const name = it ? page.commonObjs.get(it.fontName)?.name : null;
  await doc.destroy();
  return name ?? null;
}
/** Letras e posicións (x, y en puntos) do texto que contén `needle`. */
async function itemOf(file, needle, pageNo = 1) {
  const doc = await pdfjs.getDocument({ data: new Uint8Array(fs.readFileSync(file)), verbosity: 0 }).promise;
  const tc = await (await doc.getPage(pageNo)).getTextContent();
  const it = tc.items.find((i) => i.str.includes(needle));
  await doc.destroy();
  return it ? { x: it.transform[4], y: it.transform[5], w: it.width, size: Math.hypot(it.transform[2], it.transform[3]) } : null;
}

export default {
  about: "Editar texto de PDF no sitio: Word, Edge, pdf-lib, páxinas xiradas e dixitalizacións, lido despois con pdf.js",
  async run(app, c) {
    for (const f of ["word", "edge", "pdflib", "scan"]) fs.copyFileSync(path.join(FIX, `${f}.pdf`), path.join(app.media, `${f}.pdf`));
    const exists = async (n) => {
      for (let i = 0; i < 80 && !fs.existsSync(path.join(app.media, n)); i++) await app.sleep(300);
      return fs.existsSync(path.join(app.media, n));
    };
    const go = async (re) => {
      await app.waitFor(`[...document.querySelectorAll('.stack button')].some(b=>/${re}/.test(b.textContent.trim())&&!b.disabled)`, "o botón de gardar", 20000);
      await app.ev(`[...document.querySelectorAll('.stack button')].find(b=>/${re}/.test(b.textContent.trim())&&!b.disabled).click()`);
    };
    const openEdit = async (name) => {
      await app.open(path.join(app.media, name));
      await app.ev(`document.querySelectorAll('li[role=option] input[type=checkbox]').forEach(x=>{ if(x.checked) x.click(); })`);
      await app.click("Editar texto");
      await app.waitFor(`[...document.querySelectorAll('.stack button')].some(b=>/Gardar copia co/.test(b.textContent))`, "o panel de editar texto", 20000);
    };
    /** Preme (co rato de verdade) o texto que contén `needle` na páxina `page`. */
    const clickText = async (needle, page = 1) => {
      await app.ev(`document.querySelector('.pages .pg:nth-child(${page})')?.scrollIntoView()`);
      await app.waitFor(`[...document.querySelectorAll('.pages .pg:nth-child(${page}) .textLayer span')].some(s=>s.textContent.includes(${JSON.stringify(needle)}))`, `o texto «${needle}» no visor`, 30000);
      const r = await app.ev(`(()=>{const s=[...document.querySelectorAll('.pages .pg:nth-child(${page}) .textLayer span')].find(s=>s.textContent.includes(${JSON.stringify(needle)})); s.scrollIntoView({block:'center'}); const b=s.getBoundingClientRect(); return [b.left,b.top,b.width,b.height]})()`);
      await app.sleep(300);
      const r2 = await app.ev(`(()=>{const s=[...document.querySelectorAll('.pages .pg:nth-child(${page}) .textLayer span')].find(s=>s.textContent.includes(${JSON.stringify(needle)})); const b=s.getBoundingClientRect(); return [b.left,b.top,b.width,b.height]})()`);
      const x = r2[0] + Math.min(r2[2] / 2, 30);
      const y = r2[1] + r2[3] / 2;
      void r;
      await app.drag([x, y], [x, y], 1);
    };
    const area = () => app.ev(`document.querySelector('.stack textarea')?.value ?? null`);
    const setText = (v) => app.ev(`(()=>{const t=document.querySelector('.stack textarea'); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(t,${JSON.stringify(v)}); t.dispatchEvent(new Event('input',{bubbles:true})); return 'ok'})()`);
    const note = () => app.ev(`document.querySelector('.stack .note')?.textContent ?? ''`);
    const waitNote = (re, what) => app.waitFor(`/${re}/.test(document.querySelector('.stack .note')?.textContent ?? '')`, what, 20000);
    const preview = (page = 1) => app.ev(`[...document.querySelectorAll('.pages .pg:nth-child(${page}) svg text')].map(t=>t.textContent).join('|')`);
    const view = async (name, shot) => {
      await app.open(path.join(app.media, name));
      await app.sleep(2500);
      if (process.env.TRASNO_SHOTS) await app.shot(shot);
    };
    const reset = async () => {
      await app.reload();
    };

    // ============================================================ Word: Calibri, Times, Arial e Courier New subconxuntadas
    const word = path.join(app.media, "word.pdf");
    const wordSha = sha(word);
    await openEdit("word.pdf");
    const tabs = await app.tabs();
    c.ok(tabs.includes("Editar texto") && tabs.indexOf("Completar") < tabs.indexOf("Editar texto") && tabs.indexOf("Editar texto") < tabs.indexOf("Marcas"), "«Editar texto» vai despois de Completar e antes de Marcas", tabs.join(","));
    await clickText("Contrato de servizos");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Contrato de servizos'`, "o texto escollido co clic", 20000);
    c.ok(true, "un clic nun título escolle esa liña e enche o campo co texto");
    await waitNote("Escríbese coa letra do PDF \\(Calibri-Bold, 20 pt\\)", "a letra do PDF");
    c.ok(true, "le a letra do texto antigo do propio PDF (Calibri-Bold, 20 pt) e di que escribirá con ela");
    c.ok(await app.ev(`!document.querySelector('.stack select[aria-label="Letra"]')`), "con «Do PDF» non se pide escoller letra");
    c.ok(await app.ev(`(document.querySelector('[role=tab][title="Editar texto"] svg')?.innerHTML ?? '').includes('M15.5 8.5h5')`), "a pestana ten a súa icona (texto e cursor), non a de axustes");
    await app.waitFor(`document.querySelector('.stack input[aria-label="Tamaño"]')?.value`, "o tamaño");
    c.ok(Number(await app.ev(`document.querySelector('.stack input[aria-label="Tamaño"]').value`)) === 20, "adiviña o tamaño (20 pt)");
    await app.waitFor(`[...document.querySelectorAll('.pages .pg:nth-child(1) .ov')].filter(e=>e.style.zIndex==='4').length >= 15`, "a proba do que se quita (as letras do título)", 20000);
    c.ok(true, "o visor amosa as letras que desaparecen de verdade");
    await setText("Acordo de servizos ñ €");
    await waitNote("non ten todas as letras novas", "o aviso de que a letra do PDF non ten todas as letras");
    c.ok(true, "con letras que o subconxunto do PDF non ten, avisa de que usará a máis parecida");
    await app.waitFor(`[...document.querySelectorAll('.pages .pg:nth-child(1) svg text')].some(t=>t.textContent==='Acordo de servizos ñ €')`, "o texto novo no visor");
    c.ok(true, "o texto novo vese no visor mentres se escribe");
    if (process.env.TRASNO_SHOTS) await app.shot("editar-word.png");
    // Unha segunda edición na mesma páxina: a cela «900» da táboa (a de «Servizo» non se toca).
    await clickText("900");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === '900'`, "a cela da táboa", 20000);
    await setText("1.200");
    // Varias liñas dun golpe: unha zona arrastrada sobre dúas liñas dá un texto de dúas liñas, que se cambia por tres.
    {
      const g = await app.ev(`(()=>{const r=document.querySelector('.pages .pg:nth-child(1)').getBoundingClientRect(); return [r.left,r.top,r.width,r.height];})()`);
      const f = (xs, ys) => [g[0] + (g[2] * xs) / 595.32, g[1] + (g[3] * ys) / 841.92];
      await app.drag(f(80, 154), f(215, 192));
      await app.waitFor(`document.querySelectorAll('.stack .list .li').length === 3 && /\\n/.test(document.querySelector('.stack textarea').value)`, "a zona de varias liñas", 20000);
      const two = await area();
      c.ok(two.split("\n").length === 2 && /Primeira/.test(two) && /Segunda/.test(two), "arrastrar sobre dúas liñas dá un texto de dúas liñas", JSON.stringify(two));
      await setText("Un\nDous\nTres");
    }
    // Un texto con letras que o PDF non pode escribir impide gardar.
    await setText("Привет");
    await app.waitFor(`/A letra non pode escribir/.test(document.querySelector('.stack')?.innerText||'')`, "o aviso de letras que non se poden escribir");
    c.ok(await app.ev(`[...document.querySelectorAll('.stack button')].find(b=>/Gardar copia/.test(b.textContent)).disabled`), "con letras que o PDF non escribe, non deixa gardar");
    await setText("Un\nDous\nTres");
    await app.waitFor(`![...document.querySelectorAll('.stack button')].find(b=>/Gardar copia/.test(b.textContent)).disabled`, "o botón volve a valer");
    await go("Gardar copia con 3 edicións");
    c.ok(await exists("word-editado.pdf"), "gardouse word-editado.pdf");
    await app.sleep(500);
    const w = (await pagesText(path.join(app.media, "word-editado.pdf")))[0];
    c.ok(w.includes("Acordo de servizos ñ €") && !w.includes("Contrato de servizos"), "o título novo está e o antigo non", w);
    c.ok(w.includes("1.200") && !/\b900\b/.test(w), "a cela da táboa cambiou", w);
    c.ok(w.includes("Concepto") && w.includes("Importe") && w.includes("Servizo"), "o resto da táboa segue igual", w);
    {
      const [un, dous, tres] = [await itemOf(path.join(app.media, "word-editado.pdf"), "Un"), await itemOf(path.join(app.media, "word-editado.pdf"), "Dous"), await itemOf(path.join(app.media, "word-editado.pdf"), "Tres")];
      c.ok(un && dous && tres && !/bloque/.test(w), "as dúas liñas arrastradas pasaron a tres (Un, Dous, Tres)", w);
      c.ok(un && dous && tres && Math.abs(un.x - 85.1) < 1 && Math.abs(dous.x - 85.1) < 1 && Math.abs(tres.x - 85.1) < 1 && un.y > dous.y && dous.y > tres.y, "as tres liñas van unha debaixo da outra, aliñadas á esquerda", JSON.stringify([un, dous, tres]));
    }
    c.ok(w.includes("O prezo total e de 1.250 € e a data de entrega e o 12 de marzo.") && w.includes("Compañía pagará en tres prazos"), "o resto das liñas (Calibri, Times) seguen intactas", w);
    c.ok(sha(word) === wordSha, "o Word orixinal queda igual, byte a byte");
    {
      const f = await fontOfText(path.join(app.media, "word-editado.pdf"), "Concepto");
      c.ok(/^[A-Z]{6}\+/.test(f ?? ""), "o texto que non se tocou segue coa súa letra incrustada orixinal", String(f));
    }
    await view("word-editado.pdf", "editar-word-resultado.png");
    c.ok(/Gardei|word-editado/.test(await app.ev(`document.body.innerText`)) && !/só o tapei/.test(await app.ev(`document.body.innerText`)), "di que quedou feito, sen avisos de «só tapado»");

    // ============================================================ Edge/Skia: acentos, € e comiñas; zona arrastrada para unha parte da liña
    await reset();
    await openEdit("edge.pdf");
    await clickText("Cliente:");
    await app.waitFor(`/María Pérez Núñez/.test(document.querySelector('.stack textarea')?.value||'')`, "a liña con acentos", 20000);
    const edgeTxt = await area();
    c.ok(edgeTxt === "Cliente: María Pérez Núñez — Total: 420,50 €", "le a liña con acentos, raia e €", edgeTxt);
    await setText("Cliente: Xoán Álvarez — Total: 99,90 € “IVE incluído”");
    await clickText("Código: AB-12345");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Código: AB-12345'`, "o código en monoespazada", 20000);
    await waitNote("Consolas", "a letra do código");
    c.ok(true, "le a letra monoespazada do propio PDF (Consolas)", await note());
    await setText("Código: 45-BA-123");
    await waitNote("Escríbese coa letra do PDF", "que escribe coa letra do PDF");
    c.ok(true, "con letras que o PDF xa ten (A, B, cifras…) escribe coa letra do propio PDF");
    await app.click("Dereita");
    await go("Gardar copia con 2 edicións");
    c.ok(await exists("edge-editado.pdf"), "gardouse edge-editado.pdf");
    await app.sleep(500);
    const e = (await pagesText(path.join(app.media, "edge-editado.pdf")))[0];
    c.ok(e.includes("Cliente: Xoán Álvarez — Total: 99,90 € “IVE incluído”") && !e.includes("María Pérez"), "Edge: a liña nova ten acentos, raia, € e comiñas", e);
    c.ok(e.includes("Código: 45-BA-123") && !e.includes("AB-12345"), "Edge: o código cambiou", e);
    {
      const f = await fontOfText(path.join(app.media, "edge-editado.pdf"), "Código: 45-BA-123");
      c.ok(/^[A-Z]{6}\+Consolas/.test(f ?? ""), "Edge: o código segue na Consolas incrustada orixinal (cambiouse no sitio, non por riba)", String(f));
      const g = await fontOfText(path.join(app.media, "edge-editado.pdf"), "Cliente: Xoán");
      c.ok(g && !/^[A-Z]{6}\+/.test(g), "Edge: a liña con letras novas usa unha letra de reserva completa", String(g));
    }
    {
      // Aliñado á dereita: o texto novo remata onde rematava o antigo (57,7 + 105,6 = 163,3 pt).
      const doc = await pdfjs.getDocument({ data: new Uint8Array(fs.readFileSync(path.join(app.media, "edge-editado.pdf"))), verbosity: 0 }).promise;
      const tc = await (await doc.getPage(1)).getTextContent();
      const it = tc.items.find((i) => i.str.includes("45-BA-123"));
      c.ok(it && Math.abs(it.transform[4] + it.width - 163.3) < 1.5, "aliñado á dereita: o texto novo remata onde acababa o antigo", it ? String(it.transform[4] + it.width) : "sen texto");
      await doc.destroy();
    }
    c.ok(e.includes("Factura nº 2024-001") && e.includes("pagamento recibido") && e.includes("Negriña"), "Edge: o resto segue igual", e);
    await view("edge-editado.pdf", "editar-edge-resultado.png");

    // ============================================================ pdf-lib: Helvetica sen anchos, fondo de cor, outra páxina e páxina xirada
    await reset();
    await openEdit("pdflib.pdf");
    await clickText("Texto sobre fondo azul claro");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Texto sobre fondo azul claro'`, "o texto sobre fondo azul", 20000);
    await app.waitFor(`[...document.querySelectorAll('.pages .pg:nth-child(1) .ov')].filter(e=>e.style.zIndex==='4').length >= 20`, "a proba na Helvetica sen anchos", 20000);
    c.ok(true, "con Helvetica sen anchos tamén se sabe o que se quita (medidas estándar)");
    const bg = await app.ev(`[...document.querySelectorAll('.pages .pg:nth-child(1) .ov')].find(e=>e.style.zIndex==='4').style.background`);
    c.ok(/rgb\((2[0-9][0-9]), (2[0-9][0-9]), (2[0-9][0-9])\)/.test(bg) && !/rgb\(255, 255, 255\)/.test(bg), "o fondo escollido sae do azul claro da páxina", bg);
    await setText("Fondo azul con texto novo");
    // A páxina 2 (A5) e a 3 (xirada 90°).
    await clickText("Liña dous", 2);
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Liña dous da segunda páxina'`, "o texto da páxina 2", 20000);
    await setText("Segunda liña cambiada");
    await clickText("Páxina xirada", 3);
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Páxina xirada 90 graos con texto'`, "o texto da páxina xirada", 20000);
    await setText("Xirada e editada");
    await app.waitFor(`[...document.querySelectorAll('.pages .pg:nth-child(3) svg text')].some(t=>t.textContent==='Xirada e editada')`, "o texto novo na páxina xirada");
    await go("Gardar copia con 3 edicións");
    c.ok(await exists("pdflib-editado.pdf"), "gardouse pdflib-editado.pdf");
    await app.sleep(500);
    const pl = await pagesText(path.join(app.media, "pdflib-editado.pdf"));
    c.ok(pl[0].includes("Fondo azul con texto novo") && !pl[0].includes("Texto sobre fondo azul claro"), "pdf-lib páxina 1: cambiou o texto sobre o fondo azul", pl[0]);
    c.ok(pl[0].includes("Informe trimestral") && pl[0].includes("Antonio Vazquez") && pl[0].includes("ID-0099-XZ"), "pdf-lib páxina 1: o resto segue igual", pl[0]);
    c.ok(pl[1].includes("Segunda liña cambiada") && pl[1].includes("Segunda páxina, formato A5") && !pl[1].includes("Liña dous"), "pdf-lib páxina 2 (A5): cambiou só a liña escollida", pl[1]);
    c.ok(pl[2].includes("Xirada e editada") && !pl[2].includes("Páxina xirada"), "pdf-lib páxina xirada: o texto novo sae dereito", pl[2]);
    // O resultado abre no visor da app e a páxina xirada segue xirada.
    await app.open(path.join(app.media, "pdflib-editado.pdf"));
    await app.sleep(2000);
    c.ok(/pdflib-editado/.test(await app.ev(`document.body.innerText`)), "o PDF editado abre na app");
    if (process.env.TRASNO_SHOTS) {
      await app.shot("editar-pdflib-resultado.png");
      await app.ev(`document.querySelector('.pages .pg:nth-child(3)')?.scrollIntoView()`);
      await app.sleep(1500);
      await app.shot("editar-pdflib-p3.png");
    }

    // ============================================================ onde hai texto non hai fondo que escoller: o fondo da páxina queda como está
    await reset();
    await openEdit("pdflib.pdf");
    await clickText("Texto sobre fondo azul claro");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Texto sobre fondo azul claro'`, "o texto sobre o fondo azul", 20000);
    await waitNote("Escríbese coa letra do PDF \\(Helvetica", "a letra Helvetica");
    c.ok(await app.ev(`![...document.querySelectorAll('.stack label, .stack .lab, .stack legend, .stack span')].some(e=>e.textContent.trim()==='Fondo')`), "con texto no sitio non se pide fondo");
    await setText("Fondo azul intacto");
    await go("Gardar copia con 1 edición");
    c.ok(await exists("pdflib-editado (2).pdf"), "gardouse pdflib-editado (2).pdf (o primeiro xa existía: o « (2)» vai ao final)");
    await app.sleep(800);
    const tr = (await pagesText(path.join(app.media, "pdflib-editado (2).pdf")))[0];
    c.ok(tr.includes("Fondo azul intacto") && !tr.includes("Texto sobre fondo azul claro") && tr.includes("Antonio Vazquez"), "cambia o texto sobre o fondo e o resto queda igual", tr);
    {
      const fo = await fontOfText(path.join(app.media, "pdflib-editado (2).pdf"), "Fondo azul intacto");
      c.ok(fo === "Helvetica", "queda na Helvetica orixinal do PDF, sen letra nova", String(fo));
    }
    await app.open(path.join(app.media, "pdflib-editado (2).pdf"));
    await app.waitFor(`document.querySelector('.pages .pg:nth-child(1) canvas')?.width > 300`, "a páxina editada", 20000);
    await app.sleep(2000);
    // O azul claro da páxina segue aí, ao redor do texto novo: non se pintou ningún rectángulo por riba.
    const px = await app.ev(`(()=>{const c=document.querySelector('.pages .pg:nth-child(1) canvas'); const g=c.getContext('2d'); const x=Math.floor(c.width*0.075), y=Math.floor(c.height*0.30), w=Math.max(2,Math.floor(c.width*0.02)), h=Math.max(2,Math.floor(c.height*0.01)); const d=g.getImageData(x,y,w,h).data; let r=0,b=0,n=0; for(let i=0;i<d.length;i+=4){r+=d[i];b+=d[i+2];n++;} return [r/n,b/n];})()`);
    c.ok(px[1] > px[0] + 15, "o fondo azul claro da páxina segue aí ao redor do texto", JSON.stringify(px));

    // ============================================================ unha páxina que non se pode limpar: cobre e avisa
    await reset();
    const odd = path.join(app.media, "antigo.pdf");
    fs.writeFileSync(odd, build([
      "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
      "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
      "<< /Type /Page /Parent 1 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 2 0 R >> >> >>",
      stream("BT /F1 14 Tf 60 700 Td (Cifra secreta 4455) Tj ET"),
      "<< /Type /Catalog /Pages 1 0 R >>",
    ]), "latin1");
    await openEdit("antigo.pdf");
    await clickText("Cifra secreta");
    await app.waitFor(`document.querySelector('.stack textarea')?.value === 'Cifra secreta 4455'`, "a liña do PDF antigo", 20000);
    await app.waitFor(`/só se pode tapar/.test(document.querySelector('.stack')?.innerText||'')`, "o aviso de que só se pode tapar", 20000);
    c.ok(true, "se a páxina non permite quitar o texto, o panel avisa de que só se tapa");
    await setText("Cifra publica 0000");
    await go("Gardar copia con 1 edición");
    c.ok(await exists("antigo-editado.pdf"), "gardouse antigo-editado.pdf");
    await app.waitFor(`/só o tapei/.test(document.body.innerText)`, "o trasno di que só tapou", 15000);
    c.ok(true, "ao gardar, o trasno di que só tapou e que o texto antigo segue no ficheiro");
    const oddText = (await pagesText(path.join(app.media, "antigo-editado.pdf")))[0];
    c.ok(oddText.includes("Cifra publica 0000"), "o texto novo está", oddText);

    // ============================================================ dixitalización: só imaxe; zona arrastrada e texto novo
    await reset();
    await openEdit("scan.pdf");
    await app.waitFor(`document.querySelectorAll('.pages .pg canvas').length >= 1`, "a páxina da dixitalización", 20000);
    await app.sleep(800);
    const pg = await app.ev(`(()=>{const r=document.querySelector('.pages .pg:nth-child(1)').getBoundingClientRect(); return [r.left,r.top,r.width,r.height];})()`);
    // As liñas están (en % da altura) ao 16 % («Recibo nº 778»), ao 31 % («Importe: 85,00 €») e ao 47 % («Asinado en Lugo»).
    const zone = (x0, y0, x1, y1) => app.drag([pg[0] + pg[2] * x0, pg[1] + pg[3] * y0], [pg[0] + pg[2] * x1, pg[1] + pg[3] * y1]);
    await zone(0.04, 0.25, 0.72, 0.38);
    await app.waitFor(`document.querySelector('.stack textarea') !== null`, "a edición da zona arrastrada", 20000);
    c.ok((await area()) === "", "sen texto no PDF (imaxe), o campo empeza baleiro");
    await setText("Importe: 95,00 €");
    // Unha segunda zona só para borrar «Recibo nº 778» (texto baleiro).
    await zone(0.04, 0.09, 0.5, 0.23);
    await app.waitFor(`document.querySelectorAll('.stack .list .li').length === 2`, "a segunda zona", 20000);
    c.ok((await area()) === "", "a segunda zona tamén empeza baleira");
    await app.sleep(800);
    await go("Gardar copia con 2 edicións");
    c.ok(await exists("scan-editado.pdf"), "gardouse scan-editado.pdf");
    await app.sleep(500);
    const sc = await pagesText(path.join(app.media, "scan-editado.pdf"));
    c.ok(sc[0].includes("Importe: 95,00 €"), "a dixitalización ten o texto novo", sc[0]);
    // Aberta na app, mídense os píxeles: onde estaba «Recibo nº 778» só queda o fondo; «Asinado en Lugo» segue.
    await app.open(path.join(app.media, "scan-editado.pdf"));
    await app.waitFor(`document.querySelector('.pages .pg:nth-child(1) canvas')?.width > 300`, "a páxina editada", 20000);
    await app.sleep(2000);
    const dark = (x0, y0, x1, y1) =>
      app.ev(`(()=>{const c=document.querySelector('.pages .pg:nth-child(1) canvas'); const g=c.getContext('2d'); const x=Math.floor(c.width*${x0}), y=Math.floor(c.height*${y0}), w=Math.floor(c.width*${x1 - x0}), h=Math.floor(c.height*${y1 - y0}); const d=g.getImageData(x,y,w,h).data; let n=0; for(let i=0;i<d.length;i+=4) if(d[i]+d[i+1]+d[i+2] < 450) n++; return n;})()`);
    c.ok((await dark(0.05, 0.1, 0.5, 0.22)) === 0, "onde estaba «Recibo nº 778» xa non hai nin un píxel escuro");
    c.ok((await dark(0.05, 0.42, 0.6, 0.55)) > 100, "«Asinado en Lugo» non se tocou");
    c.ok((await dark(0.05, 0.25, 0.72, 0.38)) > 100, "e o texto novo vese onde estaba o importe");
    if (process.env.TRASNO_SHOTS) await app.shot("editar-scan-resultado.png");
    c.ok(sha(path.join(app.media, "scan.pdf")) === sha(path.join(FIX, "scan.pdf")), "a dixitalización orixinal queda igual");
  },
};
