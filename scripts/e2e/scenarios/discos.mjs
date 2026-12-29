// Discos: unha imaxe BIN/CUE de verdade (tres pistas) soltada na ventá abre «Copiar un disco»; elíxense pistas, copia a FLAC con etiquetas
// e o resultado entra na lista. Non precisa unidade óptica: a imaxe pasa polo mesmo camiño de lectura que un CD.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { ffmpegBin } from "../harness.mjs";

const SECTOR = 2352;

function makeDisc(dir) {
  const secs = [2, 3, 1];
  const parts = secs.map((s, i) => {
    const out = path.join(dir, `pista${i + 1}.raw`);
    const r = spawnSync(ffmpegBin(), ["-v", "error", "-y", "-f", "lavfi", "-i", `sine=f=${300 + i * 200}:r=44100:d=${s}`, "-ac", "2", "-ar", "44100", "-f", "s16le", out]);
    if (r.status !== 0) throw new Error("non puiden crear o disco de proba");
    return fs.readFileSync(out).subarray(0, s * 75 * SECTOR);
  });
  fs.writeFileSync(path.join(dir, "disco-proba.bin"), Buffer.concat(parts));
  let at = 0;
  const lines = ['FILE "disco-proba.bin" BINARY'];
  secs.forEach((s, i) => {
    const mm = String(Math.floor(at / 75 / 60)).padStart(2, "0");
    const ss = String(Math.floor(at / 75) % 60).padStart(2, "0");
    const ff = String(at % 75).padStart(2, "0");
    lines.push(`  TRACK ${String(i + 1).padStart(2, "0")} AUDIO`, `    INDEX 01 ${mm}:${ss}:${ff}`);
    at += s * 75;
  });
  const cue = path.join(dir, "disco-proba.cue");
  fs.writeFileSync(cue, lines.join("\n") + "\n");
  return cue;
}

export default {
  about: "Discos: imaxe BIN/CUE soltada na ventá, escoller pistas, copiar a FLAC e que entre na lista",
  async run(app, c) {
    await app.reload();
    const dir = path.join(app.media, "disco");
    fs.mkdirSync(dir, { recursive: true });
    const cue = makeDisc(dir);

    // O menú do trasno ten a entrada e abre a xanela sen disco.
    await app.radial("Copiar un disco");
    c.ok(await app.ev(`!!document.querySelector('[data-testid=disc-dialog]')`), "o menú do trasno abre Copiar un disco");
    c.ok(await app.ev(`document.querySelector('[data-testid=download-tabs] [aria-checked=true]')?.getAttribute('aria-label')`) === "Discos", "é a pestana Discos da xanela de descargas");
    await app.ev(`document.querySelector('[data-testid=download-tabs] [aria-label="Torrents"]').click()`);
    await app.sleep(300);
    c.ok(!(await app.ev(`!!document.querySelector('[data-testid=disc-dialog]')`)), "co selector, Torrents leva á súa pestana");
    await app.ev(`document.querySelector('[data-testid=download-tabs] [aria-label="Discos"]').click()`);
    await app.sleep(500);
    c.ok(await app.ev(`!!document.querySelector('[data-testid=disc-dialog]')`), "e Discos volve ao disco");
    await app.click("Pechar");

    // Soltar o CUE na ventá non o engade como ficheiro: abre a xanela xa co disco lido.
    const before = await app.ev(`document.querySelectorAll('li[role=option]').length`);
    await app.open(cue);
    await app.waitFor(`document.querySelector('[data-testid=disc-info]')`, "ler o disco", 30000);
    const txt = await app.ev(`document.querySelector('[data-testid=disc-info]').innerText.replace(/\\s+/g,' ')`);
    c.ok(/CD de audio/.test(txt) && /3 pistas/.test(txt), "le o disco: CD de audio con 3 pistas", txt);
    c.ok((await app.ev(`document.querySelectorAll('[data-testid=disc-list] li').length`)) === 3, "e amosa as tres pistas");
    c.ok((await app.ev(`document.querySelectorAll('li[role=option]').length`)) === before, "o CUE non entra na lista de ficheiros");
    await app.shot("discos.png");

    // Escribir títulos e artista, e deixar só dúas pistas.
    const set = (sel, v) => app.ev(`(()=>{const i=document.querySelector(${JSON.stringify(sel)}); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i, ${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
    await set('[data-testid=disc-dialog] input[aria-label="Álbum"]', "Álbum de Proba");
    await set('[data-testid=disc-dialog] input[aria-label="Artista"]', "Os Trasnos");
    await set('[data-testid=disc-list] li:nth-child(1) input.name', "Primeira");
    await set('[data-testid=disc-list] li:nth-child(2) input.name', "Segunda");
    await app.ev(`document.querySelector('[data-testid=disc-list] li:nth-child(3) input[type=checkbox]').click()`);
    await app.sleep(200);
    const go = await app.ev(`document.querySelector('[data-testid=disc-go]').innerText.trim()`);
    c.ok(go === "Copiar 2 pistas", "o botón di cantas pistas copia", go);

    await app.ev(`document.querySelector('[data-testid=disc-go]').click()`);
    const folder = () => (fs.existsSync(dir) ? fs.readdirSync(dir).find((n) => /Os Trasnos - Álbum de Proba/.test(n)) : undefined);
    await app.waitFor(`document.body.innerText.includes('Primeira')`, "entrar na lista", 90000).catch(() => {});
    const out = folder();
    c.ok(!!out, "crea o cartafol «Artista - Álbum» ao carón da imaxe", out ?? fs.readdirSync(dir).join(", "));
    const files = out ? fs.readdirSync(path.join(dir, out)) : [];
    c.ok(files.filter((n) => n.endsWith(".flac")).length === 2, "e garda só as dúas pistas elixidas en FLAC", files.join(", "));
    c.ok(files.some((n) => /Primeira/.test(n)) && files.some((n) => /Segunda/.test(n)), "co título de cada pista no nome");
    c.ok(!fs.readdirSync(dir).some((n) => /\.tmp|\.part/.test(n)) && !files.some((n) => /\.tmp|\.part/.test(n)), "sen restos temporais");
    c.ok((await app.ev(`document.body.innerText.includes('Primeira') || document.body.innerText.includes('Segunda')`)) === true, "as pistas entran na lista de ficheiros");
  },
};
