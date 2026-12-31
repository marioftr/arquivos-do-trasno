// Cola de traballos: un só traballo da app corre á vez e os demais agardan, reordénanse, quítanse e os que fallan ou se cancelan reinténtanse.
import fs from "node:fs";

const outs = (app) => fs.readdirSync(app.media).filter((f) => /^(larga|curta-[bd])-comprimido.*\.mp4$/.test(f)).sort();
const rows = (app) => app.ev(`[...document.querySelectorAll('.qrow')].map(r=>r.querySelector('.qt')?.firstChild?.textContent?.trim()+'|'+(r.querySelector('.qs')?.textContent||''))`);
const press = async (app, rowTitle, label) => {
  const r = await app.ev(`(()=>{const row=[...document.querySelectorAll('.qrow')].find(x=>x.querySelector('.qt')?.firstChild?.textContent?.trim()===${JSON.stringify(rowTitle)}); const b=row&&[...row.querySelectorAll('button')].find(x=>x.getAttribute('aria-label')===${JSON.stringify(label)}||x.textContent.trim()===${JSON.stringify(label)}); if(!b) return 'sen botón '+${JSON.stringify(label)}+' en '+${JSON.stringify(rowTitle)}; if(b.disabled) return 'desactivado'; b.click(); return 'ok'})()`);
  if (r !== "ok") throw new Error(r);
  await app.sleep(400);
};
// `slow`: H.265 con velocidade lenta, para que o traballo dure o bastante como para por outros detrás.
async function start(app, file, slow = false) {
  await app.open(file);
  await app.click("Converter");
  if (slow) {
    // Os axustes finos (códec…) están recollidos cos perfís fixos: ábrense.
    await app.waitFor(`!!document.querySelector('[data-testid=adv-toggle]') || !!document.querySelector('select[aria-label="Códec"]')`, "os axustes do vídeo");
    await app.ev(`document.querySelector('[data-testid=adv-toggle]')?.getAttribute('aria-expanded')==='false' && document.querySelector('[data-testid=adv-toggle]').click()`);
    await app.waitFor(`document.querySelector('select[aria-label="Códec"]')?.options.length>1`, "o selector de códec", 20000);
    await app.select("Códec", "h265");
  }
  await app.click("Converter a MP4");
}

export default {
  about: "Cola de procesos: agardar a vez, adiantar, quitar da cola, cancelar e reintentar; lotes á vez nos axustes",
  async run(app, c) {
    const a = app.video("larga.mp4", 200, { size: "1280x720" });
    const b = app.video("curta-b.mp4", 2);
    const d = app.video("curta-d.mp4", 2);

    // ---- A corre; B e D agardan
    await start(app, a, true);
    await start(app, b);
    await start(app, d);
    await app.radial("Procesos");
    await app.waitFor(`document.querySelectorAll('.qrow').length>=2`, "dous traballos na cola", 15000);
    let q = await rows(app);
    c.ok(q.length === 2 && q[0].startsWith("curta-b.mp4") && q[1].startsWith("curta-d.mp4"), "B e D agardan na cola, pola orde en que se pediron", q.join(" ; "));
    const panel = await app.ev(`document.body.innerText`);
    c.ok(/Na cola/.test(panel) && /En marcha/.test(panel), "o panel ten «En marcha» e «Na cola»");
    c.ok((await app.ev(`document.querySelectorAll('.jb.large').length`)) === 1, "só un traballo está en marcha");

    // ---- adiantar D e quitar B
    await press(app, "curta-d.mp4", "Adiantar");
    q = await rows(app);
    c.ok(q[0].startsWith("curta-d.mp4"), "adiantar pon D diante", q.join(" ; "));
    c.ok(await app.ev(`[...document.querySelectorAll('.qrow')][0].querySelector('button[aria-label="Adiantar"]').disabled`), "o primeiro da cola non se pode adiantar máis");
    await press(app, "curta-b.mp4", "Quitar da cola");
    q = await rows(app);
    c.ok(q.length === 1 && q[0].startsWith("curta-d.mp4"), "quitar B deixa só D", q.join(" ; "));

    // ---- A remata e D entra soo; B nunca sae
    await app.waitFor(`!document.querySelector('.qrow')`, "a cola baleira (D entrou)", 150000);
    const t0 = Date.now();
    while (outs(app).length < 2 && Date.now() - t0 < 150000) await app.sleep(500);
    const made = outs(app);
    c.ok(made.some((f) => f.startsWith("larga")) && made.some((f) => f.startsWith("curta-d")), "saen o vídeo longo e D", made.join(", "));
    c.ok(!made.some((f) => f.startsWith("curta-b")), "B, que se quitou da cola, non se fixo", made.join(", "));

    // ---- cancelar un traballo en marcha deixa reintentalo
    await app.ev(`document.querySelector('.hub, [role=dialog]')&&document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))`);
    await app.sleep(500);
    const e = app.video("longa-e.mp4", 200, { size: "1280x720" });
    await start(app, e, true);
    await app.radial("Procesos");
    await app.waitFor(`document.querySelector('.jb')`, "o traballo E en marcha", 15000);
    await app.ev(`document.querySelector('.jb button[aria-label="Cancelar"]').click()`);
    await app.sleep(400);
    await app.ev(`document.querySelector('.jb button[aria-label="Si, cancelar"]').click()`);
    await app.waitFor(`document.querySelectorAll('.qrow').length>=1`, "E en «Para reintentar»", 20000);
    q = await rows(app);
    c.ok(q.length === 1 && q[0].startsWith("longa-e.mp4") && /Cancelado/.test(q[0]), "o traballo cancelado queda para reintentar", q.join(" ; "));
    const before = outs(app).length;
    await press(app, "longa-e.mp4", "Reintentar");
    await app.waitFor(`document.querySelector('.jb')`, "E volve a correr", 15000);
    c.ok((await app.ev(`document.querySelectorAll('.qrow').length`)) === 0, "reintentar saca o traballo da lista de reintentos");
    await app.ev(`document.querySelector('.jb button[aria-label="Cancelar"]').click()`);
    await app.sleep(400);
    await app.ev(`document.querySelector('.jb button[aria-label="Si, cancelar"]').click()`);
    await app.waitFor(`!document.querySelector('.jb')`, "o traballo cancelado de novo", 20000);
    c.ok(outs(app).length === before, "un traballo cancelado non deixa ficheiros");

    // ---- axuste de lotes
    await app.ev(`document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))`);
    await app.sleep(300);
    await app.radial("Axustes");
    const grp = (name) => app.ev(`[...document.querySelectorAll('[role=radiogroup]')].find(g=>g.getAttribute('aria-label')===${JSON.stringify(name)})?.innerText.split(String.fromCharCode(10)).join('|')`);
    for (const name of ["Imaxes á vez", "Vídeos á vez"]) {
      const seg = await grp(name);
      c.ok(seg && /Automático/.test(seg) && /4/.test(seg), `Axustes → Xeral ten «${name}»`, String(seg));
    }
    // Cada tipo ten o seu axuste, e o antigo (único) migra aos dous.
    await app.ev(`[...document.querySelectorAll('[role=radiogroup]')].find(g=>g.getAttribute('aria-label')==='Vídeos á vez').querySelectorAll('[role=radio]')[2].click()`);
    await app.sleep(300);
    const st = await app.ev(`[localStorage.getItem('arquivos-do-trasno.lotes-imaxes'), localStorage.getItem('arquivos-do-trasno.lotes-videos')]`);
    c.ok(st[0] === "auto" && st[1] === "2", "cambiar os vídeos non toca as imaxes", JSON.stringify(st));
  },
};
