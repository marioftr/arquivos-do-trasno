// DVD gravado en casa: un cartafol VIDEO_TS de verdade (feito con FFmpeg) con imaxe, un negro con pausa no medio e imaxe outra vez.
// A xanela non o toma por protexido, ofrece MP4 por defecto e a copia sae enteira (sen cortarse no negro), xa lista para ver.
import fs from "node:fs";
import path from "node:path";
import { ffmpegBin, ffprobeDuration } from "../harness.mjs";
import { buildDvd } from "../dvd.mjs";

const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));

export default {
  about: "DVD caseiro con negro e pausa: non sae protexido, MP4 por defecto e a copia sae enteira",
  async run(app, c) {
    await app.reload();
    const root = path.join(app.media, "dvd-caseiro");
    fs.rmSync(root, { recursive: true, force: true });
    fs.mkdirSync(root, { recursive: true });
    buildDvd(ffmpegBin(), root, { cells: true, segments: [{ seconds: 4 }, { seconds: 5, black: true, still: 255 }, { seconds: 4 }] });

    await app.open(root);
    await app.waitFor(`document.querySelector('[data-testid=disc-info]')`, "ler o disco", 60000);
    await app.sleep(800);
    const txt = await app.ev(`document.querySelector('[data-testid=disc-info]').innerText.replace(/\\s+/g,' ')`);
    c.ok(/DVD de vídeo/.test(txt) && /1 título/.test(txt), "le o disco: DVD de vídeo cun título", txt);
    c.ok(!(await app.ev(`!!document.querySelector('[data-testid=disc-css]')`)), "un DVD gravado en casa non sae como protexido");
    const fmt = await app.ev(`[...document.querySelectorAll('[data-testid=disc-dialog] [role=radio][aria-checked=true]')].map(b=>b.textContent.trim().split('\\n')[0]).join(',')`);
    c.ok(/MP4/.test(fmt), "o formato por defecto é MP4", fmt);
    const go = await app.ev(`document.querySelector('[data-testid=disc-go]')?.innerText.trim() ?? ''`);
    c.ok(go === "Pasar 1 título", "o botón de copiar está á man", go);
    await app.shot("discos-dvd.png");

    const before = new Set(walk(app.media));
    await app.ev(`document.querySelector('[data-testid=disc-go]').click()`);
    let mp4 = null;
    for (let i = 0; i < 180 && !mp4; i++) {
      await app.sleep(1000);
      mp4 = walk(app.media).find((f) => !before.has(f) && /\.mp4$/i.test(f) && !/\.part\./.test(f));
    }
    c.ok(!!mp4, "sae un MP4", mp4 ?? "nada");
    if (mp4) {
      const d = ffprobeDuration(mp4);
      c.ok(d > 12, "o MP4 dura o que o disco (13 s), sen cortarse no negro", String(d));
      c.ok(await app.ev(`document.body.innerText.includes(${JSON.stringify(path.basename(mp4))})`).catch(() => true), "entra na lista de ficheiros");
    }
    c.ok(!walk(app.media).some((f) => /\.part\./.test(f)), "sen restos temporais");
  },
};
