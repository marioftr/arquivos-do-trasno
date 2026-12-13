// Fluxos: varios pasos seguidos (imaxe: redimensionar → comprimir → WebP; vídeo: perfil → quitar o son), gardados co seu nome.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";

const probe = (file, entries) => {
  const r = spawnSync("ffprobe", ["-v", "error", "-show_entries", entries, "-of", "json", file], { encoding: "utf8" });
  return JSON.parse(r.stdout || "{}");
};
const made = (app) => fs.readdirSync(app.media).filter((f) => /-fluxo/.test(f)).sort();
const setNum = (app, label, v) => app.ev(`(()=>{const i=document.querySelector('.step input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,String(${v})); i.dispatchEvent(new Event('input',{bubbles:true})); i.dispatchEvent(new Event('blur')); return 'ok'})()`);
const addStep = async (app, label) => {
  const r = await app.ev(`(()=>{const s=[...document.querySelectorAll('select')].find(x=>[...x.options].some(o=>o.textContent.trim()==='Engadir un paso…')); if(!s) return 'sen selector'; const o=[...s.options].find(o=>o.textContent.trim()===${JSON.stringify(label)}); if(!o) return 'sen opción '+${JSON.stringify(label)}; s.value=o.value; s.dispatchEvent(new Event('change',{bubbles:true})); return 'ok'})()`);
  if (r !== "ok") throw new Error(r);
  await app.sleep(300);
};
const steps = (app) => app.ev(`[...document.querySelectorAll('.step .st')].map(x=>x.textContent.trim())`);
const name = async (app, v) => {
  await app.ev(`(()=>{const i=document.querySelector('input[aria-label="Nome do fluxo"]'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
  await app.sleep(200);
};
const saved = (app) => app.ev(`JSON.parse(localStorage.getItem('arquivos-do-trasno.fluxos')||'[]')`);
async function runAndWait(app, c, what, n) {
  const before = made(app).length;
  await app.click(`Pasar 1 ficheiro polo fluxo`);
  const t0 = Date.now();
  while (made(app).length < before + n && Date.now() - t0 < 120000) await app.sleep(500);
  c.ok(made(app).length === before + n, `${what}: sae o resultado`, made(app).join(", "));
  await app.waitFor(`!document.querySelector('.stack .btn.primary.block[disabled]')`, "remata o traballo", 60000);
}

export default {
  about: "Fluxos de varios pasos: imaxe a WebP pequena e vídeo sen son, gardados e borrados co seu nome",
  async run(app, c) {
    await app.ev(`localStorage.removeItem('arquivos-do-trasno.fluxos')`);
    await app.reload();

    // ---- imaxe: redimensionar → comprimir → WebP
    const png = await app.textImage("fluxo-foto.png", ["Fluxo", "de proba"]);
    await app.open(png);
    await app.click("Fluxo");
    let st = await steps(app);
    c.ok(st.length === 2 && /Redimensionar a 1920 px/.test(st[0]) && /Comprimir ao 80 %/.test(st[1]), "un fluxo novo de imaxe empeza con redimensionar e comprimir", st.join(" | "));
    c.ok((await setNum(app, "Lado máximo", 300)) === "ok", "cambia o lado máximo");
    await app.sleep(300);
    await addStep(app, "Converter");
    st = await steps(app);
    c.ok(st.length === 3 && /Converter a WEBP/.test(st[2]) && /300 px/.test(st[0]), "engádese «Converter a WEBP» e o primeiro paso di 300 px", st.join(" | "));
    // O paso 3 pasa á segunda posición.
    await app.ev(`[...document.querySelectorAll('.step')][2].querySelector('button[aria-label="Adiantar"]').click()`);
    await app.sleep(300);
    st = await steps(app);
    c.ok(/Converter/.test(st[1]) && /Comprimir/.test(st[2]), "adiantar cambia a orde dos pasos", st.join(" | "));
    await app.ev(`[...document.querySelectorAll('.step')][2].querySelector('button[aria-label="Adiantar"]').click()`);
    await app.sleep(200);
    await app.ev(`[...document.querySelectorAll('.step')][1].querySelector('button[aria-label="Quitar paso"]').click()`);
    await app.sleep(300);
    st = await steps(app);
    c.ok(st.length === 2 && /Redimensionar/.test(st[0]) && /Converter/.test(st[1]), "quitar un paso deixa os outros", st.join(" | "));

    c.ok(await app.ev(`document.querySelector('.acts .btn:not(.ghost)').disabled`), "sen nome non se pode gardar");
    await name(app, "Web pequena");
    await app.click("Gardar fluxo");
    let sv = await saved(app);
    c.ok(sv.length === 1 && sv[0].name === "Web pequena" && sv[0].kind === "imaxe" && sv[0].steps.length === 2, "o fluxo queda gardado", JSON.stringify(sv));

    await runAndWait(app, c, "imaxe", 1);
    const out = made(app).find((f) => f.startsWith("fluxo-foto"));
    c.ok(out && out.endsWith(".webp"), "o resultado é un WebP co nome do orixinal e «-fluxo»", String(out));
    if (out) {
      const dims = probe(path.join(app.media, out), "stream=width,height").streams?.[0];
      c.ok(dims && Math.max(dims.width, dims.height) <= 300 && Math.max(dims.width, dims.height) > 100, "mide o que pedía o primeiro paso (300 px como máximo)", JSON.stringify(dims));
    }
    c.ok(!fs.readdirSync(app.media).some((f) => f.startsWith(".trasno-fluxo")), "non deixa ficheiros intermedios");

    // ---- o fluxo gardado vólvese a escoller
    await app.select("Fluxo", "");
    st = await steps(app);
    c.ok(st.length === 2 && /1920/.test(st[0]), "«Novo fluxo» volve aos pasos de partida", st.join(" | "));
    await app.select("Fluxo", sv[0].id);
    st = await steps(app);
    c.ok(st.length === 2 && /300 px/.test(st[0]) && /WEBP/.test(st[1]), "elixir o fluxo gardado recupera os seus pasos", st.join(" | "));

    // ---- vídeo: perfil → quitar o son
    await app.open(app.video("fluxo-clip.mp4", 3, { size: "640x360" }));
    await app.click("Fluxo");
    await app.sleep(500);
    st = await steps(app);
    c.ok(st.length === 1 && /Comprimir co perfil/.test(st[0]), "un fluxo novo de vídeo empeza co perfil Universal", st.join(" | "));
    const flowsHere = await app.ev(`[...document.querySelector('select[aria-label="Fluxo"]').options].map(o=>o.textContent.trim())`);
    c.ok(flowsHere.length === 1 && flowsHere[0] === "Novo fluxo", "os fluxos de imaxe non saen nos de vídeo", flowsHere.join("|"));
    await addStep(app, "Quitar o son");
    await name(app, "Sen son");
    await app.click("Gardar fluxo");
    sv = await saved(app);
    c.ok(sv.length === 2 && sv.find((f) => f.name === "Sen son")?.kind === "video", "gárdase tamén o de vídeo", JSON.stringify(sv.map((f) => f.name + ":" + f.kind)));
    await runAndWait(app, c, "vídeo", 1);
    const vid = made(app).find((f) => f.startsWith("fluxo-clip"));
    if (vid) {
      const p = probe(path.join(app.media, vid), "stream=codec_type,codec_name");
      const types = (p.streams ?? []).map((s) => s.codec_type);
      c.ok(types.includes("video") && !types.includes("audio"), "o vídeo queda sen son", types.join(","));
    } else c.ok(false, "hai resultado de vídeo", made(app).join(", "));
    c.ok(!fs.readdirSync(app.media).some((f) => f.startsWith(".trasno-fluxo")), "tampouco deixa intermedios o de vídeo");

    // ---- borrar
    await app.click("Borrar fluxo");
    await app.click("Si, borrar");
    sv = await saved(app);
    c.ok(sv.length === 1 && sv[0].name === "Web pequena", "borrar quita só ese fluxo", JSON.stringify(sv.map((f) => f.name)));
    c.ok((await app.ev(`document.querySelector('select[aria-label="Fluxo"]').value`)) === "", "e volve a «Novo fluxo»");
  },
};
