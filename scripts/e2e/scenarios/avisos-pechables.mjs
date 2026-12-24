// Avisos pequenos: o da vista previa dun AVI péchase e non volve para ese ficheiro (si para un AVI novo); o botón central despraza os paneis.
import path from "node:path";
import { spawnSync } from "node:child_process";
import { ffmpegBin } from "../harness.mjs";

export default {
  about: "Aviso «Vista previa» pechable e lembrado por ficheiro; desprazamento co botón central",
  async run(app, c) {
    const avi = (name) => {
      const p = path.join(app.media, name);
      const r = spawnSync(ffmpegBin(), ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=320x240:r=15:d=2", "-c:v", "mpeg4", p]);
      if (r.status !== 0) throw new Error("Non se puido facer o AVI: " + r.stderr);
      return p;
    };
    const note = `document.querySelector('.under .note[role=note]')`;
    const a = avi("a.avi");
    await app.open(a);
    await app.waitFor(note, "o aviso da vista previa", 40000);
    c.ok(/Vista previa/.test(await app.ev(`${note}.innerText`)), "o aviso di «Vista previa»");
    c.ok(!(await app.ev(`${note}.innerText`)).includes("recodificada"), "sen a explicación longa de antes");
    await app.ev(`${note}.querySelector('.nclose').click()`);
    await app.sleep(200);
    c.ok(!(await app.ev(`!!${note}`)), "ao pechalo desaparece");

    // Volver abrir o mesmo AVI (tamén despois de reiniciar a interface): non sae.
    await app.reload();
    await app.open(a);
    await app.waitFor(`document.querySelector('.under')`, "o reprodutor", 40000);
    await app.sleep(2500);
    c.ok(!(await app.ev(`!!${note}`)), "o mesmo AVI non volve amosar o aviso");

    // Un AVI novo si.
    const b = avi("b.avi");
    await app.open(b);
    await app.waitFor(note, "o aviso nun AVI novo", 40000);
    c.ok(true, "un AVI novo amosa o aviso");

    // Botón central: premer, arrastrar e a lista desprázase; fóra de contedores que se desprazan non fai nada.
    await app.ev(`(() => { const d = document.createElement('div'); d.id = 'zz-scroll'; d.style.cssText = 'position:fixed;left:40px;top:80px;width:240px;height:160px;overflow:auto;z-index:99999;background:#222'; d.innerHTML = '<div style="height:3000px">x</div>'; document.body.appendChild(d); })()`);
    await app.middleDrag([160, 160], [160, 230], 500);
    const top = await app.ev(`document.getElementById('zz-scroll').scrollTop`);
    c.ok(top > 100, "o botón central arrastrado cara abaixo despraza o contido", String(top));
    await app.middleDrag([160, 160], [160, 90], 500);
    const up = await app.ev(`document.getElementById('zz-scroll').scrollTop`);
    c.ok(up < top, "e cara arriba volve", `${top} → ${up}`);
    const stopped = await app.ev(`(async () => { const d = document.getElementById('zz-scroll'); const s = d.scrollTop; await new Promise((r) => setTimeout(r, 400)); return d.scrollTop === s; })()`);
    c.ok(stopped, "ao soltar o botón páraa");
    await app.ev(`document.getElementById('zz-scroll').remove()`);
  },
};
