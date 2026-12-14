// PDF → Información e Metadatos: título do documento (Info), idioma do catálogo e paquete XMP (o que escribe Canva), con edición.
import fs from "node:fs";
import path from "node:path";

/** PDF mínimo (unha páxina baleira) co Info, o /Lang e un XMP como o de Canva, con referencias e xref correctos. */
function canvaPdf(file, { lang, xmpLang, xmpTitle, title }) {
  const xmp = `<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>\n<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" dc:language="${xmpLang}" dc:format="application/pdf" pdf:Producer="Canva" xmp:CreatorTool="Canva"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">${xmpTitle}</rdf:li></rdf:Alt></dc:title><dc:creator><rdf:Seq><rdf:li>Mario Villanueva Torres</rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF>\n<?xpacket end="w"?>`;
  const xmpBytes = Buffer.from(xmp, "utf8");
  const objs = [
    `<< /Type /Catalog /Pages 2 0 R /Metadata 4 0 R /Lang (${lang}) >>`,
    `<< /Type /Pages /Kids [3 0 R] /Count 1 >>`,
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>`,
    null, // XMP (stream)
    `<< /Title (${title}) /Author (Mario Villanueva Torres) /Producer (Canva) >>`,
  ];
  const parts = [Buffer.from("%PDF-1.7\n")];
  const offsets = [];
  let pos = parts[0].length;
  const add = (b) => {
    parts.push(b);
    pos += b.length;
  };
  objs.forEach((o, i) => {
    offsets.push(pos);
    if (o === null) {
      add(Buffer.from(`${i + 1} 0 obj\n<< /Type /Metadata /Subtype /XML /Length ${xmpBytes.length} >>\nstream\n`));
      add(xmpBytes);
      add(Buffer.from("\nendstream\nendobj\n"));
    } else add(Buffer.from(`${i + 1} 0 obj\n${o}\nendobj\n`));
  });
  const xref = pos;
  let t = `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  for (const o of offsets) t += `${String(o).padStart(10, "0")} 00000 n \n`;
  t += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R /Info 5 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  add(Buffer.from(t));
  fs.writeFileSync(file, Buffer.concat(parts));
}

const field = (app, label) => app.ev(`document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]')?.value ?? null`);
const setField = (app, label, v) =>
  app.ev(`(()=>{const i=document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true})); return 'ok'})()`);

export default {
  about: "PDF: Información e pestana Metadatos co título, o idioma do catálogo e o XMP de Canva, editables",
  async run(app, c) {
    const pdf = path.join(app.media, "cv-canva.pdf");
    canvaPdf(pdf, { lang: "en-GB", xmpLang: "es-ES", xmpTitle: "CV (en) - jul26", title: "Mario Villanueva Torres - CV" });
    const original = fs.readFileSync(pdf);
    await app.open(pdf);

    // ---- Información: ve o que antes non vía
    await app.click("Información");
    await app.waitFor(`/Idioma/.test(document.body.innerText)`, "o resumo do PDF", 15000);
    const resumo = await app.ev(`document.body.innerText`);
    c.ok(/Título\s+Mario Villanueva Torres - CV/.test(resumo) && /Idioma\s+en-GB/.test(resumo), "o Resumo xa amosa o título e o idioma");
    await app.click("Avanzada");
    await app.waitFor(`/Idioma \\(XMP\\)/.test(document.body.innerText)`, "a información avanzada do PDF", 15000);
    const info = await app.ev(`document.body.innerText`);
    c.ok(/Título \(XMP\)\s+CV \(en\) - jul26/.test(info), "Información amosa o título interno do XMP");
    c.ok(/Idioma \(XMP\)\s+es-ES/.test(info), "Información amosa o idioma do XMP (es-ES)");
    c.ok(/Idioma \(catálogo\)\s+en-GB/.test(info), "e o idioma do catálogo (en-GB), que non coincide");

    // ---- Metadatos
    await app.click("Metadatos");
    await app.waitFor(`document.querySelector('.stack input[aria-label="Título (XMP)"]')`, "o formulario", 15000);
    c.ok((await field(app, "Título")) === "Mario Villanueva Torres - CV", "Documento: o título vén do Info");
    c.ok((await field(app, "Título (XMP)")) === "CV (en) - jul26", "XMP: o título interno");
    c.ok((await field(app, "Idioma (XMP)")) === "es-ES" && (await field(app, "Idioma do documento")) === "en-GB", "os dous idiomas, cada un no seu campo");
    c.ok(await app.ev(`document.querySelector('.btn.primary.block')?.disabled`), "sen cambios non se pode gardar");

    await setField(app, "Idioma (XMP)", "en-GB");
    await setField(app, "Título (XMP)", "CV (en) - xul26");
    await setField(app, "Palabras clave", "3D, Maya");
    await app.sleep(300);
    c.ok(!(await app.ev(`document.querySelector('.btn.primary.block')?.disabled`)), "ao cambiar algo xa se pode gardar");
    await app.click("Gardar metadatos");
    const out = path.join(app.media, "cv-canva-etiquetado.pdf");
    await app.waitFor(`/Feito|Listo|cv-canva-etiquetado/.test(document.body.innerText)`, "o remate", 30000);
    c.ok(fs.existsSync(out), "gárdase unha copia nova (-etiquetado)");
    const text = fs.existsSync(out) ? fs.readFileSync(out).toString("latin1") : "";
    c.ok(/<dc:language>\s*<rdf:Bag>\s*<rdf:li>en-GB<\/rdf:li>/.test(text) && !/es-ES/.test(text), "o XMP leva en-GB e xa non queda es-ES", text.match(/<dc:language>.{0,80}/)?.[0]);
    c.ok(text.includes("CV (en) - xul26"), "o título do XMP cambiou");
    c.ok(/Palabras clave|\/Keywords\s*\(3D, Maya\)/.test(text) || text.includes("3D, Maya"), "as palabras clave van ao Info");
    c.ok(text.includes("Canva"), "o resto do XMP (Canva) segue");
    c.ok(Buffer.compare(fs.readFileSync(pdf), original) === 0, "o orixinal queda igual");
  },
};
