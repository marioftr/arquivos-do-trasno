// Comprimir vídeo: códec (H.264, H.265, AV1), velocidade, codificador (procesador ou GPU) e dúas pasadas; perfís gardados con eles.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";

const codecOf = (file) => {
  const r = spawnSync("ffprobe", ["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0", file], { encoding: "utf8" });
  return (r.stdout || "").trim();
};
const outputs = (app) => fs.readdirSync(app.media).filter((f) => /-comprimido.*\.mp4$/.test(f)).sort();
const options = (app, label) => app.ev(`[...(document.querySelector('select[aria-label=${JSON.stringify(label)}]')?.options||[])].map(o=>o.textContent.trim())`);
const value = (app, label) => app.ev(`document.querySelector('select[aria-label=${JSON.stringify(label)}]')?.value`);
const hasToggle = (app, label) => app.ev(`(()=>{const l=[...document.querySelectorAll('.toggle')].find(x=>x.querySelector('.lab')?.textContent.trim()===${JSON.stringify(label)}); return l? (l.classList.contains('disabled')?'off':'on') : 'sen'})()`);

async function runAndWait(app, c, what, expect) {
  const before = outputs(app).length;
  await app.click("Converter a MP4");
  await app.waitFor(`true`, "arranque", 1000);
  const t0 = Date.now();
  while (outputs(app).length === before && Date.now() - t0 < 90000) await app.sleep(500);
  const made = outputs(app);
  c.ok(made.length === before + 1, `${what}: sae o ficheiro`);
  if (made.length === before + 1) {
    const newest = made.map((f) => path.join(app.media, f)).sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];
    c.ok(codecOf(newest) === expect, `${what}: o vídeo queda en ${expect}`, codecOf(newest));
  }
  await app.waitFor(`!document.querySelector('.stack .btn.primary.block[disabled]')`, "o traballo remata", 60000);
}

export default {
  about: "Comprimir vídeo con H.265, AV1 e GPU: opcións segundo o equipo, perfís gardados e resultado co códec pedido",
  async run(app, c) {
    // Un perfil gardado antes dos códecs (sen os campos novos) que se lembra desde o almacenamento.
    await app.ev(`localStorage.setItem('arquivos-do-trasno.perfis', JSON.stringify([{id:'vella',name:'Vella',v:{mode:'quality',crf:30,videoKbps:2000,maxHeight:0,audioKbps:128,deinterlace:0,compat:false,dar:''}}]))`);
    await app.reload();
    await app.open(app.video("cod.mp4", 3, { size: "640x360" }));
    await app.click("Converter");

    // ---- o que o equipo sabe facer (a sonda corre ao abrir a pestana)
    // Cun perfil fixo os axustes finos están recollidos: ábrense para ver o códec.
    await app.waitFor(`!!document.querySelector('[data-testid=adv-toggle]')`, "o botón de axustes avanzados");
    await app.ev(`document.querySelector('[data-testid=adv-toggle]').click()`);
    await app.waitFor(`document.querySelector('select[aria-label="Códec"]')?.options.length>0`, "o selector de códec");
    await app.sleep(2500);
    const codecs = await options(app, "Códec");
    c.ok(codecs[0] === "H.264", "H.264 sempre está", codecs.join("|"));
    c.ok(codecs.includes("H.265"), "H.265 está (FFmpeg completo)", codecs.join("|"));
    const hasGpu = (await app.ev(`window.__TAURI_INTERNALS__.invoke('video_encoders')`)).some((e) => e.encoder === "nvenc" || e.encoder === "qsv" || e.encoder === "amf");
    const encs = await options(app, "Codificar con");
    c.ok(hasGpu ? encs.length > 1 && encs[0] === "Procesador" : encs.length === 0, hasGpu ? "co GPU, o selector de codificador amosa Procesador e a GPU" : "sen GPU non hai selector de codificador", encs.join("|"));
    const base = await app.panel();
    c.ok(!/Dúas pasadas/.test(base), "«Dúas pasadas» só aparece no modo por bitrate");

    // ---- cambiar o códec pasa o perfil a Personalizado
    await app.select("Códec", "h265");
    c.ok((await value(app, "Perfil de saída")) === "custom", "cambiar o códec deixa o perfil en Personalizado", await value(app, "Perfil de saída"));
    // Os perfís fixos usan a GPU se o equipo a ten: aquí elíxese o procesador de forma explícita.
    if (hasGpu) await app.select("Codificar con", "cpu");
    await runAndWait(app, c, "H.265 co procesador", "hevc");

    // ---- bitrate: dúas pasadas só co procesador e H.264/H.265
    await app.click("Por bitrate");
    c.ok((await hasToggle(app, "Dúas pasadas")) === "on", "en bitrate, H.265 co procesador deixa activar dúas pasadas");
    if (codecs.includes("AV1")) {
      await app.select("Códec", "av1");
      c.ok((await hasToggle(app, "Dúas pasadas")) === "off", "con AV1 «Dúas pasadas» queda en gris");
    }
    await app.select("Códec", "h264");
    await app.toggle("Dúas pasadas");
    await runAndWait(app, c, "H.264 a 2000 kbps en dúas pasadas", "h264");
    await app.click("Por calidade");

    // ---- GPU
    if (hasGpu) {
      const gpu = (await app.ev(`window.__TAURI_INTERNALS__.invoke('video_encoders')`)).find((e) => e.codec === "h264" && e.encoder !== "cpu");
      if (gpu) {
        await app.select("Codificar con", gpu.encoder);
        await runAndWait(app, c, `H.264 con ${gpu.encoder}`, "h264");
        await app.click("Por bitrate");
        c.ok((await hasToggle(app, "Dúas pasadas")) === "off", "con GPU «Dúas pasadas» queda en gris");
        await app.click("Por calidade");
        // Se o códec novo non existe co codificador elixido, volve ao procesador.
        const noGpu265 = !(await app.ev(`window.__TAURI_INTERNALS__.invoke('video_encoders')`)).some((e) => e.codec === "h265" && e.encoder === gpu.encoder);
        if (noGpu265) {
          await app.select("Códec", "h265");
          c.ok((await value(app, "Codificar con")) === "cpu" || (await options(app, "Codificar con")).length === 0, "se o códec novo non ten esa GPU, volve ao procesador");
        }
        await app.select("Códec", "h264");
        await app.select("Codificar con", "cpu");
      }
    }

    // ---- perfís gardados cos axustes novos
    await app.select("Códec", "h265");
    await app.select("Velocidade de compresión", "fast");
    await app.click("Gardar estes axustes como perfil…");
    await app.ev(`(()=>{const i=document.querySelector('input.nameinp'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,'Pequeno'); i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
    await app.click("Gardar");
    const saved = await app.ev(`JSON.parse(localStorage.getItem('arquivos-do-trasno.perfis')).find(p=>p.name==='Pequeno')?.v`);
    c.ok(saved && saved.codec === "h265" && saved.preset === "fast" && saved.encoder === "cpu", "o perfil gardado leva códec, velocidade e codificador", JSON.stringify(saved));
    await app.select("Perfil de saída", "universal");
    c.ok((await value(app, "Códec")) === "h264" && (await value(app, "Velocidade de compresión")) === "slow", "Universal volve a H.264 e velocidade lenta");
    const id = await app.ev(`JSON.parse(localStorage.getItem('arquivos-do-trasno.perfis')).find(p=>p.name==='Pequeno').id`);
    await app.select("Perfil de saída", `user:${id}`);
    c.ok((await value(app, "Códec")) === "h265" && (await value(app, "Velocidade de compresión")) === "fast", "o perfil gardado recupera H.265 e velocidade rápida");
    c.ok((await value(app, "Perfil de saída")) === `user:${id}`, "e queda elixido (non pasa a Personalizado)");

    // ---- un perfil de antes dos códecs segue sendo H.264 co procesador
    await app.select("Perfil de saída", "user:vella");
    c.ok((await value(app, "Códec")) === "h264" && (await value(app, "Velocidade de compresión")) === "medium", "un perfil antigo é H.264 e velocidade equilibrada", `${await value(app, "Códec")} ${await value(app, "Velocidade de compresión")}`);
    c.ok((await value(app, "Perfil de saída")) === "user:vella", "e non cae en Personalizado");
  },
};
