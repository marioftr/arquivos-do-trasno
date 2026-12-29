// Audiolibros: un M4B con capítulos (pestana Capítulos: elixir e sacar) e varios audios xuntados nun M4B con un capítulo por ficheiro.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { ffmpegBin } from "../harness.mjs";

const ff = (...args) => {
  const r = spawnSync(ffmpegBin(), ["-v", "error", "-y", ...args], { encoding: "utf8" });
  if (r.status !== 0) throw new Error("FFmpeg: " + r.stderr);
};
const probe = (file) => JSON.parse(spawnSync(ffmpegBin().replace(/ffmpeg(\.exe)?$/, "ffprobe$1"), ["-v", "error", "-show_format", "-show_chapters", "-of", "json", file], { encoding: "utf8" }).stdout || "{}");
const META = ";FFMETADATA1\ntitle=Libro de proba\nartist=Ana Pena\n" + [["Comezo", 0, 3000], ["O medio", 3000, 6000], ["O final", 6000, 9000]].map(([t, s, e]) => `[CHAPTER]\nTIMEBASE=1/1000\nSTART=${s}\nEND=${e}\ntitle=${t}\n`).join("");
const tabNames = (app) => app.ev(`[...document.querySelectorAll('[role=tab] .sr')].map(x=>x.textContent.trim())`);
const listed = (app, dir) => (fs.existsSync(path.join(app.media, dir)) ? fs.readdirSync(path.join(app.media, dir)).filter((f) => !f.startsWith(".")).sort() : []);

export default {
  about: "Audiolibros: capítulos dun M4B (elixir e sacar) e varios audios xuntados nun M4B con capítulos",
  async run(app, c) {
    const meta = path.join(app.media, "meta.txt");
    fs.writeFileSync(meta, META);
    const book = path.join(app.media, "libro.m4b");
    ff("-f", "lavfi", "-i", "sine=f=330:r=22050:d=9", "-i", meta, "-map", "0:a", "-map_metadata", "1", "-map_chapters", "1", "-c:a", "aac", "-b:a", "48k", "-f", "ipod", book);
    const plain = path.join(app.media, "solto.mp3");
    ff("-f", "lavfi", "-i", "sine=f=440:r=22050:d=2", plain);

    // ---- Un ficheiro sen capítulos non ten a pestana
    await app.open(plain);
    await app.waitFor(`document.querySelector('[role=tab]')`, "as pestanas do MP3", 20000);
    c.ok(!(await tabNames(app)).includes("Capítulos"), "un MP3 sen capítulos non ten a pestana Capítulos", (await tabNames(app)).join());

    // ---- M4B: pestana, lista e extracción
    await app.reload();
    await app.open(book);
    await app.waitFor(`[...document.querySelectorAll('[role=tab] .sr')].some(x=>x.textContent.trim()==='Capítulos')`, "a pestana Capítulos", 30000);
    const tabs = await tabNames(app);
    c.ok(tabs.join() === "Converter,Editar,Son,Transcribir,Capítulos,Etiquetas,Información", "a pestana vai antes das etiquetas e Información é a última", tabs.join());
    await app.click("Capítulos");
    await app.waitFor(`document.querySelectorAll('.stack li label').length===3`, "os tres capítulos", 20000);
    const rows = await app.ev(`[...document.querySelectorAll('.stack li label')].map(l=>l.innerText.replace(/\\s+/g,' ').trim())`);
    c.ok(rows[0].includes("Comezo") && rows[1].includes("O medio") && rows[2].includes("O final") && /0:03/.test(rows[0]), "lista os capítulos co nome e a duración", rows.join(" | "));
    // Desmarca o segundo.
    await app.ev(`document.querySelectorAll('.stack li input[type=checkbox]')[1].click()`);
    await app.sleep(300);
    c.ok(/Sacar 2 capítulos/.test(await app.ev(`document.querySelector('.stack .btn.primary.block').innerText`)), "o botón di cantos se sacan");
    await app.click("Sacar 2 capítulos");
    const t0 = Date.now();
    while (listed(app, "libro-capitulos").length < 2 && Date.now() - t0 < 60000) await app.sleep(500);
    const out = listed(app, "libro-capitulos");
    c.ok(out.join() === "01 - Comezo.m4a,03 - O final.m4a", "sacan só os elixidos, co número e o nome", out.join());
    if (out[0]) {
      const p = probe(path.join(app.media, "libro-capitulos", out[0]));
      c.ok(Math.abs(Number(p.format.duration) - 3) < 0.2 && !(p.chapters ?? []).length, "o primeiro dura 3 s e non arrastra os capítulos", p.format.duration);
    }

    // ---- Xuntar varios audios nun audiolibro
    await app.reload();
    const a = path.join(app.media, "uno.mp3");
    const b = path.join(app.media, "dous.mp3");
    ff("-f", "lavfi", "-i", "sine=f=500:r=22050:d=2", "-metadata", "title=Primeiro", a);
    ff("-f", "lavfi", "-i", "sine=f=600:r=22050:d=3", b);
    await app.ev(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {event:'tauri://drag-drop', payload:{type:'drop', paths:[${JSON.stringify(a)},${JSON.stringify(b)}], position:{x:300,y:300}}})`);
    await app.sleep(4000);
    await app.selectMode();
    for (const n of ["uno.mp3", "dous.mp3"]) await app.ev(`document.querySelector('input[aria-label="Marcar ${n}"]').click()`);
    await app.sleep(600);
    await app.click("Unir");
    await app.toggle("Facer un audiolibro");
    c.ok(/Facer o audiolibro/.test(await app.ev(`document.querySelector('.stack .btn.primary.block').innerText`)), "o botón cambia ao activar o audiolibro");
    await app.click("Facer o audiolibro");
    const joined = path.join(app.media, "unido.m4b");
    const t1 = Date.now();
    while (!fs.existsSync(joined) && Date.now() - t1 < 60000) await app.sleep(500);
    c.ok(fs.existsSync(joined), "gárdase unido.m4b");
    if (fs.existsSync(joined)) {
      await app.sleep(1500);
      const p = probe(joined);
      const names = (p.chapters ?? []).map((x) => x.tags?.title);
      c.ok(names.join() === "Primeiro,dous", "un capítulo por ficheiro, co título ou o nome", names.join());
      c.ok(Math.abs(Number(p.format.duration) - 5) < 0.3, "dura a suma (5 s)", p.format.duration);
    }
  },
};
