// Documentos de Office só con texto (sen Office): DOCX → Markdown e EPUB, XLSX → CSV e Markdown, PPTX → TXT; e o visor de texto.
import fs from "node:fs";
import path from "node:path";
import { writeZip } from "../zip.mjs";

const W = `xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"`;
const DOCX = `<w:document ${W}><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>A noite</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Era unha </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>moi</w:t></w:r><w:r><w:t xml:space="preserve"> escura.</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>O día</w:t></w:r></w:p>
<w:p><w:r><w:t>Chegou o sol.</w:t></w:r></w:p></w:body></w:document>`;
const XLSX_BOOK = `<workbook xmlns:r="r"><sheets><sheet name="Datos" sheetId="1" r:id="rId1"/></sheets></workbook>`;
const XLSX_SHEET = `<worksheet><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Nome</t></is></c><c r="B1" t="inlineStr"><is><t>Cidade</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Ana, a de Lugo</t></is></c><c r="B2"><v>27</v></c></row></sheetData></worksheet>`;
const slide = (title, body) => `<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>${title}</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>${body}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>`;

const read = (f) => fs.readFileSync(f, "utf8");
const waitFile = async (app, name, ms = 20000) => {
  const f = path.join(app.media, name);
  const t0 = Date.now();
  while (!fs.existsSync(f) && Date.now() - t0 < ms) await app.sleep(300);
  return fs.existsSync(f) ? f : null;
};
const clear = (app, ...names) => names.forEach((n) => fs.rmSync(path.join(app.media, n), { force: true }));

export default {
  noOffice: true,
  about: "Office só texto: DOCX a Markdown e EPUB, XLSX a CSV e Markdown, PPTX a TXT, e o visor de texto sen Office",
  async run(app, c) {
    const docx = path.join(app.media, "informe.docx");
    writeZip(docx, [["word/document.xml", DOCX], ["word/styles.xml", `<w:styles ${W}><w:style w:styleId="Heading1"><w:name w:val="heading 1"/></w:style></w:styles>`], ["docProps/core.xml", `<cp:coreProperties xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:cp="x"><dc:title>O informe</dc:title><dc:creator>Ana Pena</dc:creator></cp:coreProperties>`]]);
    const xlsx = path.join(app.media, "datos.xlsx");
    writeZip(xlsx, [["xl/workbook.xml", XLSX_BOOK], ["xl/_rels/workbook.xml.rels", `<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>`], ["xl/worksheets/sheet1.xml", XLSX_SHEET]]);
    const pptx = path.join(app.media, "charla.pptx");
    writeZip(pptx, [
      ["ppt/presentation.xml", `<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="1" r:id="rId1"/><p:sldId id="2" r:id="rId2"/></p:sldIdLst></p:presentation>`],
      ["ppt/_rels/presentation.xml.rels", `<Relationships><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId2" Target="slides/slide2.xml"/></Relationships>`],
      ["ppt/slides/slide1.xml", slide("Benvida", "Hola a todos")],
      ["ppt/slides/slide2.xml", slide("Peche", "Grazas")],
    ]);
    const originals = [docx, xlsx, pptx].map((f) => fs.readFileSync(f));

    // ---- DOCX: Markdown e EPUB (non fai falta Office)
    await app.open(docx);
    await app.waitFor(`document.querySelector('.stack') && /Converter a/.test(document.querySelector('.stack').innerText)`, "o panel de conversión do DOCX", 20000);
    const opts = await app.ev(`[...document.querySelectorAll('select[aria-label="Formato de saída"] option')].map(o=>o.value)`);
    c.ok(["txt", "md", "epub"].every((x) => opts.includes(x)), "o DOCX ofrece TXT, Markdown e EPUB", opts.join());
    await app.select("Formato de saída", "md");
    await app.click("Converter a MD");
    const md = await waitFile(app, "informe.md");
    c.ok(!!md, "gárdase informe.md");
    const m = md ? read(md) : "";
    c.ok(m.includes("# O informe") && m.includes("## A noite") && m.includes("Era unha *moi* escura.") && m.includes("## O día"), "o Markdown leva o título, os capítulos e a cursiva", m);
    await app.select("Formato de saída", "epub");
    await app.click("Converter a EPUB");
    const epub = await waitFile(app, "informe.epub");
    c.ok(!!epub && fs.readFileSync(epub).subarray(0, 2).toString() === "PK", "gárdase un EPUB de verdade");

    // ---- XLSX: CSV e Markdown
    await app.open(xlsx);
    await app.waitFor(`document.querySelector('select[aria-label="Formato de saída"]') && [...document.querySelectorAll('select[aria-label="Formato de saída"] option')].some(o=>o.value==='csv')`, "o CSV nas saídas do XLSX", 20000);
    await app.select("Formato de saída", "csv");
    await app.click("Converter a CSV");
    const csv = await waitFile(app, "datos.csv");
    c.ok(!!csv && read(csv) === 'Nome,Cidade\r\n"Ana, a de Lugo",27\r\n', "o CSV pecha entre comiñas o que leva coma", csv ? JSON.stringify(read(csv)) : "sen ficheiro");

    // ---- PPTX: TXT
    await app.open(pptx);
    await app.waitFor(`[...document.querySelectorAll('select[aria-label="Formato de saída"] option')].some(o=>o.value==='txt')`, "o TXT nas saídas do PPTX", 20000);
    await app.select("Formato de saída", "txt");
    await app.click("Converter a TXT");
    const txt = await waitFile(app, "charla.txt");
    const t = txt ? read(txt) : "";
    c.ok(t.indexOf("Benvida") >= 0 && t.indexOf("Hola a todos") > t.indexOf("Benvida") && t.indexOf("Peche") > t.indexOf("Hola a todos") && t.includes("Grazas"), "o TXT leva as diapositivas na orde", t);

    // ---- Visor: sen Office, só texto
    await app.waitFor(`document.querySelector('.book')`, "o visor de texto do PPTX", 20000);
    const shown = await app.ev(`document.querySelector('.wrap')?.innerText||'sen'`);
    c.ok(/Benvida/.test(shown) && /Hola a todos/.test(shown) && /Vista só de texto/.test(shown), "o visor amosa as diapositivas e avisa de que é só texto", shown.slice(0, 160));
    await app.open(xlsx);
    await app.waitFor(`document.querySelector('.book')`, "o visor de texto do XLSX", 20000);
    c.ok(/Ana, a de Lugo \| 27/.test(await app.ev(`document.querySelector('.book')?.innerText||''`)), "o visor amosa as celas do XLSX en filas");
    c.ok([docx, xlsx, pptx].every((f, i) => fs.readFileSync(f).equals(originals[i])), "os orixinais non cambian");
    clear(app, "informe.md", "informe.epub", "datos.csv", "charla.txt");
  },
};
