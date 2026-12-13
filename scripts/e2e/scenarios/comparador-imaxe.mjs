// Comparador do visor: vista previa de Comprimir e Restaurar, «Ver orixinal» e «Comparar» co divisor (rato e teclado).
import path from "node:path";
import { spawnSync } from "node:child_process";
import { ffmpegBin } from "../harness.mjs";

const split = (app) => app.ev(`(()=>{const s=document.querySelector('.view .split'); return s? {now:Number(s.getAttribute('aria-valuenow')), clip:(document.querySelector('img.cut')?.getAttribute('style')||'').match(/clip-path:\\s*inset\\([^)]*\\)/)?.[0]||''} : null})()`);
const key = (app, k) => app.ev(`document.querySelector('.view .split').dispatchEvent(new KeyboardEvent('keydown',{key:${JSON.stringify(k)},bubbles:true}))`);
const barBtn = (app, text) => app.ev(`(()=>{const b=[...document.querySelectorAll('.bar button')].find(x=>x.textContent.trim()===${JSON.stringify(text)}); return b? b.getAttribute('aria-pressed') : 'sen'})()`);

export default {
  about: "Comparador antes/despois no visor: Comprimir e Restaurar amosan o resultado, con «Comparar» e «Ver orixinal»",
  async run(app, c) {
    const png = await app.textImage("comp.png", ["Comparar", "antes e despois"]);
    const jpg = path.join(app.media, "comp.jpg");
    const r = spawnSync(ffmpegBin(), ["-v", "error", "-y", "-i", png, "-q:v", "2", jpg]);
    if (r.status !== 0) throw new Error("Non puiden crear o JPG de proba");
    await app.open(jpg);

    // ---- Comprimir: o visor amosa o resultado
    await app.click("Comprimir");
    await app.waitFor(`document.querySelector('img.cut')`, "a vista previa do resultado comprimido", 20000);
    c.ok(true, "Comprimir amosa o resultado no visor");
    const est = await app.ev(`document.querySelector('.estimate')?.innerText||''`);
    c.ok(/≈/.test(est) && /Ver orixinal/.test(est), "a estimación sae e hai «Ver orixinal»", est.split(String.fromCharCode(10)).join(" | "));
    c.ok((await barBtn(app, "Comparar")) === "false", "o visor ofrece «Comparar» (apagado)");

    // «Ver orixinal» mantido: quita o resultado
    await app.ev(`(()=>{const b=[...document.querySelectorAll('.estimate button')].find(x=>x.textContent.trim()==='Ver orixinal'); b.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,pointerId:1}));})()`);
    await app.sleep(200);
    c.ok(!(await app.ev(`!!document.querySelector('img.cut')`)), "mentres se mantén «Ver orixinal» non hai resultado por riba");
    await app.ev(`(()=>{const b=[...document.querySelectorAll('.estimate button')].find(x=>x.textContent.trim()==='Ver orixinal'); b.dispatchEvent(new PointerEvent('pointerup',{bubbles:true,pointerId:1}));})()`);
    await app.sleep(200);
    c.ok(await app.ev(`!!document.querySelector('img.cut')`), "e ao soltar volve");

    // ---- Comparar
    await app.click("Comparar");
    c.ok((await barBtn(app, "Comparar")) === "true", "«Comparar» queda activo");
    let s = await split(app);
    c.ok(s && s.now === 50 && /inset\(0(px)? 0(px)? 0(px)? 50%\)/.test(s.clip), "o divisor sae no 50 % e recorta o resultado", JSON.stringify(s));
    c.ok(await app.ev(`document.querySelectorAll('.view .tag').length===2`), "hai as etiquetas Orixinal e Resultado");
    await key(app, "ArrowRight");
    await key(app, "ArrowRight");
    s = await split(app);
    c.ok(s && s.now === 54 && /54%/.test(s.clip), "as frechas move o divisor", JSON.stringify(s));
    await key(app, "End");
    s = await split(app);
    c.ok(s && s.now === 100 && /100%/.test(s.clip), "Fin leva o divisor ao final (todo orixinal)", JSON.stringify(s));
    await key(app, "Home");
    s = await split(app);
    c.ok(s && s.now === 0, "Inicio leva o divisor ao principio (todo resultado)", JSON.stringify(s));
    await key(app, "End");

    // arrastrar co rato
    const g = await app.ev(`(()=>{const r=document.querySelector('.view .split .grip').getBoundingClientRect(); const v=document.querySelector('.view').getBoundingClientRect(); return {x:r.left+r.width/2,y:r.top+r.height/2,w:v.width}})()`);
    await app.drag([g.x, g.y], [g.x - g.w * 0.4, g.y], 8);
    s = await split(app);
    c.ok(s && s.now > 50 && s.now < 70, "arrastrar o asa move o divisor (preto do 60 %)", JSON.stringify(s));
    await app.ev(`[...document.querySelectorAll('.bar button')].find(x=>x.textContent.trim()==='Comparar').click()`);
    await app.sleep(300);
    c.ok((await split(app)) === null, "apagar «Comparar» quita o divisor");
    c.ok(await app.ev(`!!document.querySelector('img.cut') && !/clip-path/.test(document.querySelector('img.cut').getAttribute('style')||'')`), "e o resultado volve a verse enteiro");

    // ---- Restaurar tamén
    await app.click("Restaurar");
    const luz = await app.ev(`(()=>{const b=[...document.querySelectorAll('.stack button')].find(x=>/Máis luz/.test(x.innerText)); if(!b) return 'sen'; b.click(); return 'ok'})()`);
    c.ok(luz === "ok", "elixe o perfil «Máis luz»", luz);
    await app.waitFor(`document.querySelector('img.cut')`, "a vista previa de Restaurar", 25000);
    await app.ev(`[...document.querySelectorAll('.bar button')].find(x=>x.textContent.trim()==='Comparar').click()`);
    await app.sleep(300);
    s = await split(app);
    c.ok(s && /inset/.test(s.clip), "Restaurar tamén se compara co divisor (lembra a posición)", JSON.stringify(s));

    // ---- sen vista previa non hai «Comparar»
    await app.click("Información");
    await app.sleep(500);
    c.ok((await barBtn(app, "Comparar")) === "sen", "fóra de Comprimir e Restaurar, o visor non ofrece «Comparar»");
  },
};
