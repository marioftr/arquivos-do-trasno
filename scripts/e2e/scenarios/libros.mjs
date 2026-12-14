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
  </manifest>
  <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>`;
const page = (t, body) => `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>${t}</title></head><body>${body}</body></html>`;
const NAV = page("Índice", `<nav xmlns:epub="http://www.idpf.org/2007/ops" epub:type="toc"><ol><li><a href="c1.xhtml">A noite</a></li><li><a href="c2.xhtml">O día</a></li></ol></nav>`);
const C1 = page("c1", `<h1>A noite</h1><p>Era unha noite <em>moi</em> escura.</p><p>O trasno agardaba.</p>`);
const C2 = page("c2", `<h1>O día</h1><p>Chegou o <strong>sol</strong>.</p>`);

const field = (app, label) => app.ev(`document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]')?.value ?? null`);
const setField = (app, label, v) =>
  app.ev(`(()=>{const i=document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true})); return 'ok'})()`);
// O texto oculto de cada pestana (o `title` pode estar quitado polo tooltip se o rato pasa por riba).
const tabNames = (app) => app.ev(`[...document.querySelectorAll('[role=tab] .sr')].map(x=>x.textContent.trim())`);
const listed = (app, re) => fs.readdirSync(app.media).filter((f) => re.test(f)).sort();

export default {
  about: "Libros e cómics: EPUB (visor, datos, metadatos, Markdown, portada, comprimir) e CBZ (visor, PDF)",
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
    const chapters = await app.ev(`[...document.querySelectorAll('.book select option')].map(o=>o.textContent.trim())`);
    c.ok(chapters.length === 2 && /A noite/.test(chapters[0]) && /O día/.test(chapters[1]), "o selector leva os capítulos do índice", chapters.join(" | "));
    await app.ev(`(()=>{const s=document.querySelector('.book select'); s.value='1'; s.dispatchEvent(new Event('change',{bubbles:true}))})()`);
    await app.waitFor(`/Chegou o sol/.test(document.querySelector('.book article')?.innerText||'')`, "o segundo capítulo", 10000);
    c.ok(true, "cambiar de capítulo amosa o seguinte");
    const tabs = await tabNames(app);
    c.ok(["Converter", "Metadatos", "Extraer", "Comprimir", "Información"].every((x) => tabs.includes(x)), "o EPUB ten as pestanas Converter, Metadatos, Extraer, Comprimir e Información", tabs.join(","));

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
    await app.click("Sacar a portada");
    const t2 = Date.now();
    while (!listed(app, /^portada\.png$/).length && Date.now() - t2 < 30000) await app.sleep(500);
    c.ok(listed(app, /^portada\.png$/).length === 1, "saca a portada a un PNG");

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
    c.ok(["Converter", "Extraer", "Comprimir", "Información"].every((x) => ctabs.includes(x)), "o CBZ ten Converter, Extraer, Comprimir e Información", ctabs.join(","));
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
