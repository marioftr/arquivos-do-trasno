// Visor de imaxes: o botón «Píxeles» deixa os cadrados nítidos ao ampliar (pixel art) e lémbrase; e unha copia sen instalar non xestiona o menú do Explorador.
import fs from "node:fs";
import path from "node:path";

export default {
  about: "Visor: píxeles nítidos ao ampliar e a copia de desenvolvemento non toca o menú do Explorador",
  async run(app, c) {
    // 4×4 píxeles en dúas cores.
    const b64 = await app.ev(`(()=>{const c=document.createElement('canvas');c.width=4;c.height=4;const g=c.getContext('2d');for(let y=0;y<4;y++)for(let x=0;x<4;x++){g.fillStyle=(x+y)%2?'#d01818':'#1844d0';g.fillRect(x,y,1,1);}return c.toDataURL('image/png').split(',')[1]})()`);
    const pic = path.join(app.media, "pixel-art.png");
    fs.writeFileSync(pic, Buffer.from(b64, "base64"));
    await app.ev("localStorage.removeItem('arquivos-do-trasno.visor-pixeles')");
    await app.open(pic);
    await app.sleep(600);

    const rendering = () => app.ev(`getComputedStyle(document.querySelector('.canvas .view img')).imageRendering`);
    await app.click("100%");
    await app.sleep(200);
    c.ok((await rendering()) !== "pixelated", "por defecto non hai píxeles nítidos");
    await app.click("Píxeles");
    await app.sleep(200);
    c.ok(await app.ev(`document.querySelector('.bar button[aria-pressed=true]')?.textContent.trim() === 'Píxeles'`), "o botón Píxeles queda activo");
    c.ok((await app.ev(`localStorage.getItem('arquivos-do-trasno.visor-pixeles')`)) === "1", "e lémbrase");
    // A tecla + amplía o visor.
    for (let i = 0; i < 6; i++) {
      await app.ev(`document.body.dispatchEvent(new KeyboardEvent('keydown', { key: '+', bubbles: true }))`);
      await app.sleep(150);
    }
    const w = await app.ev(`parseFloat(document.querySelector('.canvas .view img')?.style.width ?? '0')`);
    c.ok(w > 4, "ampliando por riba do 100 % (4 px orixinais)", String(w));
    c.ok((await rendering()) === "pixelated", "ao ampliar, os píxeles vense nítidos", await rendering());
    await app.click("Píxeles");
    await app.sleep(200);
    c.ok((await rendering()) !== "pixelated", "apagado, volve a suavizarse");

    // O menú do Explorador só o xestiona a copia instalada: esta (target/debug) di que non está dispoñible.
    const st = await app.ev(`window.__TAURI_INTERNALS__.invoke('explorer_status')`);
    c.ok(st && st.available === false, "unha copia sen instalar non mostra o menú do Explorador", JSON.stringify(st));
    const err = await app.ev(`window.__TAURI_INTERNALS__.invoke('explorer_install', { labels: {} }).then(() => 'ok', (e) => String(e))`);
    c.ok(err !== "ok", "e non pode instalalo", String(err));
  },
};
