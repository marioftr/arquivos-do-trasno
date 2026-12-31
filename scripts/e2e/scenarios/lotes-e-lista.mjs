// Lista de ficheiros e lotes: as caixas de marcar só se ven no modo «seleccionar varios»; un lote de vídeos deixa elixir o nome dos
// resultados, sae nos procesos mentres traballa e o perfil que se elixe lémbrase para o vídeo seguinte.
import fs from "node:fs";
import path from "node:path";

const invoke = (app, cmd, args = {}) => app.ev(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
const drop = (app, paths) => app.ev(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {event:'tauri://drag-drop', payload:{type:'drop', paths:${JSON.stringify(paths)}, position:{x:300,y:300}}})`);

export default {
  about: "Lista sen caixas ata seleccionar varios, lote de vídeos con nome elixido e visible nos procesos, perfil lembrado",
  async run(app, c) {
    await app.ev(`localStorage.removeItem('arquivos-do-trasno.ultimo-perfil-video')`);
    await app.reload();
    const names = ["lote1.mp4", "lote2.mp4", "lote3.mp4"];
    const files = names.map((n) => app.video(n, 20, { size: "1280x720" }));
    await drop(app, files);
    await app.sleep(4500);

    const boxes = () => app.ev(`document.querySelectorAll('li[role=option] input[type=checkbox]').length`);
    c.ok((await boxes()) === 0, "as caixas de marcar non se ven de primeiras");
    c.ok(await app.ev(`!!document.querySelector('[data-testid=select-toggle]')`), "hai un botón para seleccionar varios");

    // Un clic só abre o ficheiro; non marca nada.
    await app.ev(`document.querySelectorAll('li[role=option] button.row')[1].click()`);
    await app.sleep(500);
    c.ok((await app.ev(`document.querySelector('[data-filelist] .head .cnt')?.textContent`)) !== null && !(await app.tabs()).includes("Unir"), "un clic só abre o ficheiro (as ferramentas son as dun vídeo)");

    await app.selectMode();
    c.ok((await boxes()) === 3, "no modo de seleccionar varios saen as caixas");
    for (const n of names.slice(0, 2)) await app.ev(`document.querySelector('input[aria-label="Marcar ${n}"]').click()`);
    await app.sleep(700);
    c.ok((await app.tabs()).includes("Unir"), "dous marcados: ferramentas de varios ficheiros", (await app.tabs()).join(","));

    // Nome dos resultados do lote.
    await app.click("Converter");
    await app.waitFor(`document.querySelector('input[aria-label="Nome dos ficheiros"]')`, "o campo do nome");
    await app.ev(`(()=>{const i=document.querySelector('input[aria-label="Nome dos ficheiros"]'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i, 'episodio-{n}'); i.dispatchEvent(new Event('input',{bubbles:true}));})()`);
    await app.sleep(300);
    c.ok(/episodio-1\.mp4/.test(await app.ev(`document.querySelector('input[aria-label="Nome dos ficheiros"]').closest('.field').innerText`)), "o campo amosa un exemplo do nome");
    await app.shot("lotes-e-lista.png");
    await app.ev(`[...document.querySelectorAll('.btn.primary.block')].find(b=>/Converter 2/.test(b.textContent)).click()`);

    // Mentres traballa, o lote sae nos procesos (antes dicía que non había ningún).
    let seen = null;
    for (let i = 0; i < 60 && !seen; i++) {
      await app.sleep(500);
      seen = (await invoke(app, "proc_list")).find((p) => p.state === "running" && /2/.test(p.title));
    }
    c.ok(!!seen, "o lote aparece nos procesos en marcha", seen ? seen.title : "nada");
    c.ok(!(await app.ev(`document.body.innerText.includes('Sen procesos activos')`)), "a barra non di «Sen procesos activos» mentres traballa");
    // Cada ficheiro do lote leva o seu estado no proceso, e a lista de procesos deixa abrilo.
    c.ok(Array.isArray(seen.items) && seen.items.length === 2 && seen.items.every((i) => /^lote[12]\.mp4$/.test(i.name)), "o proceso leva un elemento por ficheiro", JSON.stringify(seen.items));
    if ((await invoke(app, "proc_list")).some((p) => p.state === "running")) {
      await app.radial("Procesos");
      await app.waitFor(`document.querySelector('[data-testid=batch-toggle]') || !document.querySelector('.jb.large')`, "o botón para ver cada ficheiro", 15000);
      if (await app.ev(`!!document.querySelector('[data-testid=batch-toggle]')`)) {
        await app.ev(`document.querySelector('[data-testid=batch-toggle]').click()`);
        await app.sleep(500);
        const shown = await app.ev(`document.querySelector('[data-testid=batch-items]')?.innerText ?? ''`);
        c.ok(/lote1\.mp4/.test(shown) && /lote2\.mp4/.test(shown), "desplegado, o lote amosa cada ficheiro", shown.replace(/\n/g, " | "));
        if (process.env.TRASNO_SHOTS) await app.shot("lotes-procesos.png");
      }
      await app.ev(`document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))`);
      await app.sleep(400);
    }
    await app.waitFor(`document.body.innerText.includes('Feito') || document.body.innerText.includes('rematei')`, "rematar o lote", 240000).catch(() => {});
    let done = false;
    for (let i = 0; i < 120 && !done; i++) {
      await app.sleep(1000);
      done = fs.existsSync(path.join(app.media, "episodio-1.mp4")) && fs.existsSync(path.join(app.media, "episodio-2.mp4")) && !(await invoke(app, "proc_list")).some((p) => p.state === "running");
    }
    c.ok(done, "os resultados levan o nome elixido (episodio-1, episodio-2)", fs.readdirSync(app.media).filter((f) => /episodio/.test(f)).join(","));
    c.ok(names.every((n) => fs.existsSync(path.join(app.media, n))), "os orixinais seguen no seu sitio");
    // Rematado, cada ficheiro queda co seu resultado.
    const fin = (await invoke(app, "proc_list")).find((p) => p.state === "done" && p.items?.length === 2);
    c.ok(!!fin && fin.items.every((i) => i.state === "done" && /\d/.test(i.text ?? "")), "o lote rematado garda o resultado de cada ficheiro", JSON.stringify(fin?.items));

    // Deixar de seleccionar desmarca todo e agocha as caixas.
    await app.ev(`document.querySelector('[data-testid=select-toggle]').click()`);
    await app.sleep(400);
    c.ok((await boxes()) === 0 && !(await app.tabs()).includes("Unir"), "deixar de seleccionar agocha as caixas e desmarca");

    // O perfil que se elixe lémbrase para o vídeo seguinte; Mini DV non pasa a «Personalizado» sen tocar nada.
    await app.ev(`document.querySelectorAll('li[role=option] button.row')[0].click()`);
    await app.sleep(600);
    await app.click("Converter");
    await app.waitFor(`[...document.querySelectorAll('select')].some(x=>x.getAttribute('aria-label')==='Perfil de saída')`, "o selector de perfil");
    await app.select("Perfil de saída", "minidv");
    await app.sleep(1500);
    c.ok((await app.ev(`[...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Perfil de saída').value`)) === "minidv", "Mini DV queda elixido (non salta a Personalizado)");
    c.ok(await app.ev(`!!document.querySelector('[data-testid=adv-toggle]')`), "cun perfil fixo os axustes finos quedan recollidos");
    // Cos perfís fixos, a GPU vai por defecto se o equipo ten unha para H.264 (se non, o procesador).
    const encs = await invoke(app, "video_encoders");
    const gpu = encs.some((e) => e.codec === "h264" && e.encoder !== "cpu");
    const summary = await app.ev(`document.querySelector('.profsum')?.innerText ?? ''`);
    c.ok(/GPU/.test(summary) === gpu, gpu ? "o perfil usa a GPU por defecto" : "sen GPU, o perfil usa o procesador", summary);
    const extra = app.video("lote4.mp4", 4);
    await drop(app, [extra]);
    await app.sleep(3500);
    await app.click("Converter");
    await app.waitFor(`[...document.querySelectorAll('select')].some(x=>x.getAttribute('aria-label')==='Perfil de saída')`, "o selector de perfil");
    c.ok((await app.ev(`[...document.querySelectorAll('select')].find(x=>x.getAttribute('aria-label')==='Perfil de saída').value`)) === "minidv", "o vídeo novo arranca co último perfil elixido");
  },
};
