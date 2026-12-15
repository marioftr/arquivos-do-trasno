// Libros e cómics: EPUB (visor, información, metadatos, conversión a Markdown, extraer a portada, comprimir) e CBZ (visor, páxinas a PDF).
import fs from "node:fs";
import path from "node:path";
import { writeZip } from "../zip.mjs";

const OPF = `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:isbn:9781234567897</dc:identifier>
    <dc:title>Libro de proba</dc:title>
    <dc:creator>Ana Pena</dc:creator>
    <dc:language>gl</dc:language>
    <dc:publisher>Editorial Trasno</dc:publisher>
    <meta name="cover" content="cover"/>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover" href="cover.png" media-type="image/png" properties="cover-image"/>
    <item id="fig1" href="fig1.png" media-type="image/png"/>
  </manifest>
  <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>`;
const page = (t, body) => `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>${t}</title></head><body>${body}</body></html>`;
const NAV = page("Índice", `<nav xmlns:epub="http://www.idpf.org/2007/ops" epub:type="toc"><ol><li><a href="c1.xhtml">A noite</a></li><li><a href="c2.xhtml">O día</a></li></ol></nav>`);
// Co enchemento, o primeiro capítulo ocupa varias páxinas no visor.
const FILL = Array.from({ length: 80 }, (_, i) => `<p>Parágrafo de enchemento ${i + 1}: o trasno escribe unha liña máis para que o capítulo ocupe varias páxinas.</p>`).join("");
const C1 = page("c1", `<h1>A noite</h1><p>Era unha noite <em>moi</em> escura.</p><p>O trasno agardaba.</p>${FILL}`);
const C2 = page("c2", `<h1>O día</h1><p>Chegou o <strong>sol</strong>.</p>`);

const field = (app, label) => app.ev(`document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]')?.value ?? null`);
const setField = (app, label, v) =>
  app.ev(`(()=>{const i=document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true})); return 'ok'})()`);
// O texto oculto de cada pestana (o `title` pode estar quitado polo tooltip se o rato pasa por riba).
const tabNames = (app) => app.ev(`[...document.querySelectorAll('[role=tab] .sr')].map(x=>x.textContent.trim())`);
const listed = (app, re) => fs.readdirSync(app.media).filter((f) => re.test(f)).sort();

export default {
  about: "Libros e cómics: EPUB (visor continuo e por páxinas, datos, metadatos, Markdown, imaxes elixidas, comprimir) e CBZ (visor, páxinas elixidas, PDF)",
  async run(app, c) {
    const cover = await app.textImage("portada-proba.png", ["Portada"]);
    const epub = path.join(app.media, "libro.epub");
    writeZip(epub, [
      ["mimetype", "application/epub+zip"],
      ["META-INF/container.xml", `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`],
      ["OEBPS/content.opf", OPF],
      ["OEBPS/nav.xhtml", NAV],
      ["OEBPS/c1.xhtml", C1],
      ["OEBPS/c2.xhtml", C2],
      ["OEBPS/cover.png", fs.readFileSync(cover)],
      ["OEBPS/fig1.png", fs.readFileSync(await app.textImage("figura-proba.png", ["Figura"]))],
    ]);
    const cbz = path.join(app.media, "tebeo.cbz");
    const pages = [];
    for (let i = 1; i <= 3; i++) pages.push([`pax${i}.png`, fs.readFileSync(await app.textImage(`pax-proba-${i}.png`, [`Páxina ${i}`]))]);
    writeZip(cbz, [...pages, ["ComicInfo.xml", `<ComicInfo><Title>Un tebeo</Title><Series>Serie</Series><Number>4</Number></ComicInfo>`]]);

    const original = fs.readFileSync(epub);
    // ---- EPUB: visor e pestanas
    await app.open(epub);
    await app.waitFor(`!!document.querySelector('.book article h1')`, "o visor do libro", 20000);
    const title = await app.ev(`document.querySelector('.book article h1')?.textContent`);
    c.ok(title === "Libro de proba", "o visor amosa o título do libro", String(title));
    const text = await app.ev(`document.querySelector('.book article')?.innerText`);
    c.ok(/A noite/.test(text) && /moi escura/.test(text), "e o texto do primeiro capítulo", text);
    const chapters = await app.ev(`[...document.querySelectorAll('.book .bar select:not(.font) option')].map(o=>o.textContent.trim())`);
    c.ok(chapters.length === 2 && /A noite/.test(chapters[0]) && /O día/.test(chapters[1]), "o selector leva os capítulos do índice", chapters.join(" | "));
    const pickChapter = (i) => app.ev(`(()=>{const s=document.querySelector('.book .bar select:not(.font)'); s.value='${i}'; s.dispatchEvent(new Event('change',{bubbles:true}))})()`);
    const key = (k) => app.ev(`window.dispatchEvent(new KeyboardEvent('keydown',{key:${JSON.stringify(k)},bubbles:true}))`);
    const pct = () => app.ev(`document.querySelector('.book .pct')?.textContent.trim()`);
    const pageNo = () => app.ev(`document.querySelector('.book .pgbox input')?.value`);
    const pageCount = () => app.ev(`Number((document.querySelector('.book .pgbox .muted')?.textContent||'').replace(/\\D/g,''))||0`);
    c.ok((await app.ev(`document.querySelectorAll('.book article').length`)) === 1, "no modo continuo só se carga o capítulo aberto ata que se chega ao final");
    await app.ev(`(()=>{const b=document.querySelector('.book .page'); b.scrollTop=b.scrollHeight})()`);
    await app.waitFor(`document.querySelectorAll('.book article').length>=2`, "o segundo capítulo cargado ao chegar ao final", 15000);
    c.ok(true, "ao chegar ao final do capítulo cárgase o seguinte, sen cortes");
    await pickChapter(1);
    await app.waitFor(`document.querySelector('.book .bar select:not(.font)').value==='1' && [...document.querySelectorAll('.book article')].some(a=>/Chegou o sol/.test(a.innerText))`, "o segundo capítulo", 10000);
    c.ok(true, "cambiar de capítulo leva ao seguinte");

    // ---- Visor: tamaño do texto
    c.ok((await pct()) === "100 %", "o texto empeza ao 100 %");
    await key("+");
    await app.waitFor(`document.querySelector('.book .pct')?.textContent.trim()==='110 %'`, "o 110 %", 5000);
    const fs110 = await app.ev(`getComputedStyle(document.querySelector('.book article')).fontSize`);
    await key("0");
    await app.waitFor(`document.querySelector('.book .pct')?.textContent.trim()==='100 %'`, "o 100 %", 5000);
    const fs100 = await app.ev(`getComputedStyle(document.querySelector('.book article')).fontSize`);
    c.ok(parseFloat(fs110) > parseFloat(fs100), "«+» agranda a letra e «0» volve ao 100 %", `${fs110} > ${fs100}`);

    // ---- Visor: modo páxinas
    await app.ev(`[...document.querySelectorAll('.book .foot button')].find(b=>b.textContent.trim()==='Páxinas').click()`);
    await app.waitFor(`!!document.querySelector('.book .page.paged') && !!document.querySelector('.book .pgbox')`, "o modo páxinas", 10000);
    await pickChapter(0);
    await app.waitFor(`document.querySelector('.book .bar select:not(.font)').value==='0'`, "o primeiro capítulo", 10000);
    await app.waitFor(`Number((document.querySelector('.book .pgbox .muted')?.textContent||'').replace(/\\D/g,''))>1`, "varias páxinas", 10000);
    const total = await pageCount();
    c.ok(total > 1 && (await pageNo()) === "1", "o capítulo reparte en varias páxinas e empeza na 1", `${await pageNo()} / ${total}`);
    await key("ArrowRight");
    await app.waitFor(`document.querySelector('.book .pgbox input')?.value==='2'`, "a páxina 2", 5000);
    c.ok((await app.ev(`document.querySelector('.book .page').scrollLeft`)) > 0, "a frecha dereita pasa de páxina");
    await app.ev(`document.querySelector('.book .edge.left').click()`);
    await app.waitFor(`document.querySelector('.book .pgbox input')?.value==='1'`, "volver á páxina 1", 5000);
    c.ok(true, "a beira esquerda volve á páxina anterior");
    for (let i = 0; i < total + 1 && (await app.ev(`document.querySelector('.book .bar select:not(.font)').value`)) === "0"; i++) await key("ArrowRight");
    await app.waitFor(`document.querySelector('.book .bar select:not(.font)').value==='1'`, "o capítulo seguinte ao pasar a última páxina", 10000);
    c.ok(true, "ao rematar o capítulo pasa ao seguinte");
    await key("ArrowLeft");
    await app.waitFor(`document.querySelector('.book .bar select:not(.font)').value==='0'`, "o capítulo anterior", 10000);
    await app.waitFor(`document.querySelector('.book .pgbox input')?.value==='${total}'`, "a última páxina do capítulo anterior", 10000);
    c.ok(true, "ao volver atrás cae na última páxina do capítulo anterior");
    await app.ev(`[...document.querySelectorAll('.book .foot button')].find(b=>b.textContent.trim()==='Continuo').click()`);
    await app.waitFor(`!document.querySelector('.book .page.paged')`, "o modo continuo", 10000);
    const tabs = await tabNames(app);
    c.ok(tabs.join(",") === "Converter,Comprimir,Extraer,Metadatos,Información", "o EPUB ten as pestanas en orde, con Metadatos antes de Información", tabs.join(","));

    // ---- Información
    await app.click("Información");
    await app.waitFor(`/Libro de proba/.test(document.querySelector('.stack')?.innerText||'')`, "a información do libro", 20000);
    const info = await app.panel();
    c.ok(/Ana Pena/.test(info) && /Capítulos \| 2/.test(info) && /Idioma \| gl/.test(info), "Información: título, autoría, idioma e capítulos", info);

    // ---- Converter a Markdown
    await app.click("Converter");
    await app.select("Formato de saída", "md");
    await app.click("Converter a MD");
    await app.waitFor(`true`, "a conversión", 1000);
    const t0 = Date.now();
    while (!listed(app, /^libro\.md$/).length && Date.now() - t0 < 30000) await app.sleep(500);
    const md = listed(app, /^libro\.md$/)[0] ? fs.readFileSync(path.join(app.media, "libro.md"), "utf8") : "";
    c.ok(/# Libro de proba/.test(md) && /Era unha noite \*moi\* escura\./.test(md) && /\*\*sol\*\*/.test(md), "o Markdown leva título, cursiva e negra", md.slice(0, 200));

    // ---- Metadatos
    await app.click("Metadatos");
    await app.waitFor(`!!document.querySelector('.stack input[aria-label="Título"]')`, "o formulario de metadatos", 20000);
    c.ok((await field(app, "Título")) === "Libro de proba" && (await field(app, "Autoría")) === "Ana Pena" && (await field(app, "Editorial")) === "Editorial Trasno", "o formulario carga os datos do libro");
    c.ok(await app.ev(`!!document.querySelector('.stack img.cover')`), "e amosa a portada");
    await setField(app, "Título", "Outro título");
    await setField(app, "Idioma", "es");
    await app.click("Gardar metadatos");
    const t1 = Date.now();
    while (!listed(app, /^libro-etiquetado\.epub$/).length && Date.now() - t1 < 30000) await app.sleep(500);
    c.ok(listed(app, /^libro-etiquetado\.epub$/).length === 1, "gárdase unha copia «-etiquetado»");
    c.ok(fs.readFileSync(epub).equals(original), "o orixinal non cambia");

    // ---- Extraer a portada
    await app.click("Extraer");
    await app.waitFor(`!!document.querySelector('.stack img.cover')`, "a miniatura da portada", 20000);
    c.ok(true, "no modo «Portada» vese a miniatura da portada");
    await app.click("Sacar a portada");
    const t2 = Date.now();
    while (!listed(app, /^portada\.png$/).length && Date.now() - t2 < 30000) await app.sleep(500);
    c.ok(listed(app, /^portada\.png$/).length === 1, "saca a portada a un PNG");

    // ---- Extraer só as imaxes elixidas
    await app.click("Imaxes");
    await app.waitFor(`document.querySelectorAll('.stack .tile').length===2`, "a lista de imaxes do libro", 20000);
    const labels = await app.ev(`[...document.querySelectorAll('.stack .tile .num')].map(x=>x.textContent.trim())`);
    c.ok(labels[0] === "Portada" && labels[1] === "fig1.png", "a lista leva a portada primeiro e o resto despois", labels.join(" | "));
    c.ok(await app.ev(`[...document.querySelectorAll('.stack .tile')].every(t=>t.getAttribute('aria-pressed')==='true')`), "todas veñen elixidas");
    await app.waitFor(`[...document.querySelectorAll('.stack .tile img')].length===2`, "as miniaturas", 20000);
    c.ok(true, "cada imaxe leva a súa miniatura");
    await app.ev(`document.querySelector('.stack .tile').click()`);
    await app.waitFor(`/Sacar 1 imaxe$/.test([...document.querySelectorAll('.stack .btn.primary')].map(b=>b.textContent.trim()).join('|'))`, "o botón co número elixido", 5000);
    c.ok(true, "o botón di cantas se sacan («Sacar 1 imaxe»)");
    await app.click("Sacar 1 imaxe");
    const t2b = Date.now();
    const imgDir = () => (fs.existsSync(path.join(app.media, "libro-imaxes")) ? fs.readdirSync(path.join(app.media, "libro-imaxes")) : []);
    while (!imgDir().length && Date.now() - t2b < 30000) await app.sleep(500);
    c.ok(imgDir().join() === "fig1.png", "só se garda a imaxe elixida, sen a portada", imgDir().join());

    // ---- Comprimir
    await app.click("Comprimir");
    await app.click("Comprimir imaxes");
    const t3 = Date.now();
    while (!listed(app, /^libro-lixeiro\.epub$/).length && Date.now() - t3 < 30000) await app.sleep(500);
    c.ok(listed(app, /^libro-lixeiro\.epub$/).length === 1, "gárdase unha copia «-lixeiro»");

    // ---- CBZ
    await app.open(cbz);
    await app.waitFor(`!!document.querySelector('.comic img')`, "o visor do cómic", 20000);
    c.ok((await app.ev(`document.querySelector('.comic .n')?.textContent`)) === "1 / 3", "o visor do cómic amosa «1 / 3»");
    await app.ev(`window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}))`);
    await app.waitFor(`document.querySelector('.comic .n')?.textContent==='2 / 3'`, "a páxina 2", 10000);
    c.ok(true, "a frecha dereita pasa de páxina");
    const ctabs = await tabNames(app);
    c.ok(ctabs.join(",") === "Converter,Comprimir,Extraer,Información", "o CBZ ten as pestanas en orde: Converter, Comprimir, Extraer e Información", ctabs.join(","));
    await app.click("Extraer");
    await app.waitFor(`document.querySelectorAll('.stack .tile').length===3`, "a lista de páxinas do cómic", 20000);
    await app.ev(`document.querySelector('.stack .tile').click()`);
    await app.waitFor(`/Sacar 2 páxinas$/.test([...document.querySelectorAll('.stack .btn.primary')].map(b=>b.textContent.trim()).join('|'))`, "«Sacar 2 páxinas»", 5000);
    await app.click("Sacar 2 páxinas");
    const t5 = Date.now();
    const pagDir = () => (fs.existsSync(path.join(app.media, "tebeo-paxinas")) ? fs.readdirSync(path.join(app.media, "tebeo-paxinas")).sort() : []);
    while (pagDir().length < 2 && Date.now() - t5 < 30000) await app.sleep(500);
    c.ok(pagDir().join() === "0002.png,0003.png", "o cómic saca só as páxinas elixidas, co seu número", pagDir().join());
    await app.click("Información");
    await app.waitFor(`/Páxinas/.test(document.querySelector('.stack')?.innerText||'')`, "a información do cómic", 20000);
    const cinfo = await app.panel();
    c.ok(/Páxinas \| 3/.test(cinfo), "Información: 3 páxinas", cinfo);
    await app.click("Converter");
    await app.click("Converter a PDF");
    const t4 = Date.now();
    while (!listed(app, /^tebeo\.pdf$/).length && Date.now() - t4 < 40000) await app.sleep(500);
    c.ok(listed(app, /^tebeo\.pdf$/).length === 1 && fs.readFileSync(path.join(app.media, "tebeo.pdf")).subarray(0, 4).toString() === "%PDF", "o CBZ pasa a un PDF");
  },
};
