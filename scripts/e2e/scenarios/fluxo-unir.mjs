// Fluxo de vídeo con «Unir os vídeos» e límite de tamaño: dous vídeos → un só MP4 que non pasa do máximo (o caso dun partido en dúas partes).
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";

const probe = (file, entries) => JSON.parse(spawnSync("ffprobe", ["-v", "error", "-show_entries", entries, "-of", "json", file], { encoding: "utf8" }).stdout || "{}");
const made = (app) => fs.readdirSync(app.media).filter((f) => /^parte1.*-fluxo/.test(f)).sort();
const steps = (app) => app.ev(`[...document.querySelectorAll('.step .st')].map(x=>x.textContent.trim())`);
const addStep = async (app, label) => {
  const r = await app.ev(`(()=>{const s=[...document.querySelectorAll('select')].find(x=>[...x.options].some(o=>o.textContent.trim()==='Engadir un paso…')); if(!s) return 'sen selector'; const o=[...s.options].find(o=>o.textContent.trim()===${JSON.stringify(label)}); if(!o) return 'sen opción '+${JSON.stringify(label)}; s.value=o.value; s.dispatchEvent(new Event('change',{bubbles:true})); return 'ok'})()`);
  if (r !== "ok") throw new Error(r);
  await app.sleep(300);
};
const setNum = (app, label, v) => app.ev(`(()=>{const i=document.querySelector('.step input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,String(${v})); i.dispatchEvent(new Event('input',{bubbles:true})); i.dispatchEvent(new Event('blur')); return 'ok'})()`);

export default {
  about: "Fluxo de vídeo: unir dous vídeos, pasalos a MP4 e limitar o tamaño do resultado",
  async run(app, c) {
    await app.ev(`localStorage.removeItem('arquivos-do-trasno.fluxos')`);
    await app.reload();

    const a = app.video("parte1.mp4", 12, { size: "1280x720" });
    const b = app.video("parte2.mp4", 12, { size: "1280x720" });
    await app.ev(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {event:'tauri://drag-drop', payload:{type:'drop', paths:[${JSON.stringify(a)},${JSON.stringify(b)}], position:{x:300,y:300}}})`);
    await app.sleep(4000);
    // Os dous vídeos marcados: o fluxo traballa co lote.
    await app.selectMode();
    for (const n of ["parte1.mp4", "parte2.mp4"]) await app.ev(`document.querySelector('input[aria-label="Marcar ${n}"]').click()`);
    await app.sleep(600);
    const tabs = await app.tabs();
    c.ok(tabs.includes("Fluxo"), "con varios vídeos hai a pestana Fluxo", tabs.join(","));
    await app.click("Fluxo");
    await app.sleep(500);

    let st = await steps(app);
    c.ok(st.length === 1 && /Comprimir co perfil/.test(st[0]), "un fluxo novo de vídeo empeza co perfil", st.join(" | "));
    await addStep(app, "Unir os vídeos");
    st = await steps(app);
    c.ok(st.length === 2 && /Unir os vídeos/.test(st[0]) && /Comprimir/.test(st[1]), "«Unir os vídeos» vai ao principio", st.join(" | "));
    const again = await app.ev(`(()=>{const s=[...document.querySelectorAll('select')].find(x=>[...x.options].some(o=>o.textContent.trim()==='Engadir un paso…')); return [...s.options].some(o=>o.textContent.trim()==='Unir os vídeos')})()`);
    c.ok(!again, "«Unir os vídeos» só se pode engadir unha vez");
    const movable = await app.ev(`(()=>{const s=document.querySelectorAll('.step'); return [s[0].querySelector('button[aria-label="Adiantar"]').disabled, s[0].querySelector('button[aria-label="Atrasar"]').disabled, s[1].querySelector('button[aria-label="Adiantar"]').disabled]})()`);
    c.ok(movable.every(Boolean), "«Unir» non se move nin deixa que se lle adiante nada", JSON.stringify(movable));

    await app.toggle("Limitar o tamaño");
    await app.sleep(300);
    c.ok((await setNum(app, "Tamaño máximo", 0.01)) === "ok", "ao limitar o tamaño sae o campo «Tamaño máximo»");
    await app.sleep(300);
    st = await steps(app);
    c.ok(/máx\. 0\.01 GB|máx\. 0,01 GB/.test(st[1]), "o paso di o límite", st[1]);

    await app.click("Pasar 2 ficheiros polo fluxo");
    const t0 = Date.now();
    while (made(app).length < 1 && Date.now() - t0 < 240000) await app.sleep(1000);
    const outs = made(app);
    c.ok(outs.length === 1, "sae un só ficheiro", outs.join(", "));
    await app.waitFor(`!document.querySelector('.stack .btn.primary.block[disabled]')`, "remata o traballo", 120000);
    if (outs[0]) {
      const f = path.join(app.media, outs[0]);
      c.ok(outs[0].startsWith("parte1") && outs[0].endsWith(".mp4"), "leva o nome do primeiro e é MP4", outs[0]);
      const dur = Number(probe(f, "format=duration").format?.duration ?? 0);
      c.ok(dur > 22 && dur < 26, "dura o que as dúas partes xuntas (≈ 24 s)", String(dur));
      c.ok(fs.statSync(f).size <= 0.01 * 1024 ** 3, "non pasa do tamaño máximo", String(fs.statSync(f).size));
    }
    c.ok(!fs.readdirSync(app.media).some((f) => f.startsWith(".trasno-fluxo")), "non deixa ficheiros intermedios");

    // Recodificando: ti elixes como unir.
    const opts = await app.ev(`(()=>{const s=[...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Como unir'); return s?[...s.options].map(o=>o.value).join():null})()`);
    c.ok(opts === "copy,recode", "o paso de unir deixa elixir como unir", String(opts));
    await app.select("Como unir", "recode");
    st = await steps(app);
    c.ok(/recodificando/.test(st[0]), "o paso di que recodifica", st[0]);
    await app.click("Pasar 2 ficheiros polo fluxo");
    const t1 = Date.now();
    while (made(app).length < 2 && Date.now() - t1 < 240000) await app.sleep(1000);
    const outs2 = made(app);
    c.ok(outs2.length === 2, "recodificando sae outro ficheiro, sen pisar o anterior", outs2.join(", "));
    await app.waitFor(`!document.querySelector('.stack .btn.primary.block[disabled]')`, "remata o segundo traballo", 120000);
    const second = outs2.find((n) => n !== outs[0]);
    if (second) {
      const dur2 = Number(probe(path.join(app.media, second), "format=duration").format?.duration ?? 0);
      c.ok(dur2 > 22 && dur2 < 26, "tamén dura ≈ 24 s", String(dur2));
    }
    c.ok(!fs.readdirSync(app.media).some((f) => f.startsWith(".trasno-fluxo")), "tampouco deixa intermedios");
  },
};
