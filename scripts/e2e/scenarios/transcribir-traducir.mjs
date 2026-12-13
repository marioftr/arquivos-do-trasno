// Transcribir → traducir os subtítulos nun só paso: o selector «Traducir os subtítulos a» só sae con subtítulos (SRT/VTT).
// A cadea completa (voz → SRT → SRT traducido) precisa Whisper e rede: só corre con TRASNO_E2E_TOOLS e TRASNO_E2E_NET=1.
import fs from "node:fs";
import path from "node:path";

export default {
  about: "Transcribir con tradución dos subtítulos: selector, formatos e cadea completa (con extensións e rede)",
  async run(app, c) {
    const voz = app.speech("voz-tr.wav", "Good morning. How are you today? I would like a cup of coffee, please.");
    await app.open(voz);
    await app.click("Transcribir");
    await app.sleep(500);
    const has = () => app.ev(`!![...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Traducir os subtítulos a')`);
    c.ok(await has(), "con subtítulos como resultado hai «Traducir os subtítulos a»");
    const opts = await app.ev(`[...[...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Traducir os subtítulos a').options].map(o=>o.textContent.trim())`);
    c.ok(opts.join("|") === "Non traducir|Galego|Español|English|Català", "ofrece Galego, Español, English e Català", opts.join("|"));
    c.ok((await app.ev(`[...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Traducir os subtítulos a').value`)) === "", "por defecto non traduce");
    await app.select("Resultado", "txt");
    c.ok(!(await has()), "con texto simple (TXT) non sae");
    await app.select("Resultado", "vtt");
    c.ok(await has(), "con VTT volve saír");
    await app.select("Resultado", "srt");

    if (!app.useTools() || !process.env.TRASNO_E2E_NET) {
      c.ok(true, "sen TRASNO_E2E_TOOLS e TRASNO_E2E_NET=1: a cadea completa non se proba");
      return;
    }
    await app.reload();
    await app.open(voz);
    await app.click("Transcribir");
    await app.ev(`[...document.querySelectorAll('.stack [role=radio]')].find(b=>b.innerText.startsWith('Rápida'))?.click()`);
    await app.select("Idioma da voz", "en");
    await app.select("Traducir os subtítulos a", "es");
    await app.ev(`[...document.querySelectorAll('.btn.primary.block')].find(b=>b.textContent.trim()==='Transcribir')?.click()`);
    const en = path.join(app.media, "voz-tr.srt");
    const es = path.join(app.media, "voz-tr-es.srt");
    await app.waitFor(`/Tradución automática/.test(document.body.innerText)`, "a transcrición e a tradución", 600000);
    c.ok(fs.existsSync(en) && fs.existsSync(es), "saen o SRT en inglés e o traducido (-es)");
    const txt = fs.existsSync(es) ? fs.readFileSync(es, "utf8") : "";
    c.ok(/caf[ée]/i.test(txt) && /-->/.test(txt), "o traducido ten tempos e está en español", txt.replace(/\n/g, " | ").slice(0, 200));
  },
};
