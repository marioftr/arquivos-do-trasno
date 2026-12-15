// SVG a imaxe: PNG (con fondo transparente e a outro ancho), WebP e JPG (con fondo branco).
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const SVG = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><circle cx="100" cy="50" r="40" fill="#ff0000"/></svg>`;

/** PNG de 8 bits sen entrelazar → { w, h, ch, px(x, y) }. */
function decodePng(buf) {
  let p = 8;
  let w = 0, h = 0, ct = 0;
  const idat = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p);
    const type = buf.toString("latin1", p + 4, p + 8);
    const data = buf.subarray(p + 8, p + 8 + len);
    if (type === "IHDR") (w = data.readUInt32BE(0)), (h = data.readUInt32BE(4)), (ct = data[9]);
    if (type === "IDAT") idat.push(data);
    p += 12 + len;
  }
  const ch = { 0: 1, 2: 3, 4: 2, 6: 4 }[ct];
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const stride = w * ch;
  const out = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    for (let i = 0; i < stride; i++) {
      const x = raw[y * (stride + 1) + 1 + i];
      const a = i >= ch ? out[y * stride + i - ch] : 0;
      const b = y ? out[(y - 1) * stride + i] : 0;
      const c = i >= ch && y ? out[(y - 1) * stride + i - ch] : 0;
      const pr = f === 3 ? (a + b) >> 1 : f === 4 ? (() => { const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c); return pa <= pb && pa <= pc ? a : pb <= pc ? b : c; })() : f === 1 ? a : f === 2 ? b : 0;
      out[y * stride + i] = (x + pr) & 255;
    }
  }
  return { w, h, ch, px: (x, y) => [...out.subarray(y * stride + x * ch, y * stride + (x + 1) * ch)] };
}

const field = (app, label, v) =>
  app.ev(`(()=>{const i=document.querySelector('.stack input[aria-label=${JSON.stringify(label)}]'); if(!i) return 'sen'; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,${JSON.stringify(v)}); i.dispatchEvent(new Event('input',{bubbles:true})); i.dispatchEvent(new Event('change',{bubbles:true})); return 'ok'})()`);
const waitFile = async (app, name, ms = 20000) => {
  const f = path.join(app.media, name);
  const t0 = Date.now();
  while (!fs.existsSync(f) && Date.now() - t0 < ms) await app.sleep(300);
  return fs.existsSync(f) ? fs.readFileSync(f) : null;
};

export default {
  about: "SVG: a PNG co ancho natural e a outro, con fondo transparente; a WebP e a JPG con fondo branco",
  async run(app, c) {
    const svg = path.join(app.media, "forma.svg");
    fs.writeFileSync(svg, SVG);
    await app.open(svg);
    await app.waitFor(`/Formato de saída/.test(document.querySelector('.stack')?.innerText||'')`, "o panel de conversión do SVG", 20000);
    const tabs = await app.ev(`[...document.querySelectorAll('[role=tab] .sr')].map(x=>x.textContent.trim()).join(",")`);
    c.ok(tabs === "Converter,Información", "o SVG ten Converter e Información", tabs);
    c.ok(await app.ev(`document.querySelector('.stack input[aria-label="Ancho"]')?.placeholder`) === "200", "o ancho natural vén do SVG (200)");

    await app.click("Converter a PNG");
    const png = await waitFile(app, "forma.png");
    c.ok(!!png, "gárdase forma.png");
    const a = decodePng(png);
    c.ok(a.w === 200 && a.h === 100, "o PNG ten o tamaño natural, 200 × 100", `${a.w}×${a.h}`);
    const centre = a.px(100, 50);
    c.ok(centre[0] > 240 && centre[1] < 15 && centre[2] < 15 && centre[3] === 255, "o círculo é vermello no centro", centre.join());
    c.ok(a.px(2, 2)[3] === 0, "e o fondo é transparente", a.px(2, 2).join());

    await field(app, "Ancho", "400");
    await app.sleep(300);
    fs.rmSync(path.join(app.media, "forma.png"));
    await app.click("Converter a PNG");
    const big = await waitFile(app, "forma.png");
    const b = decodePng(big);
    c.ok(b.w === 400 && b.h === 200, "a 400 de ancho, a altura segue a proporción (200)", `${b.w}×${b.h}`);
    c.ok(b.px(200, 100)[0] > 240 && b.px(200, 100)[1] < 15, "e o círculo segue nítido", b.px(200, 100).join());

    // Fondo elixido: o PNG sae sobre negro e o JPG non ofrece «Transparente».
    fs.rmSync(path.join(app.media, "forma.png"));
    await app.click("Negro");
    await app.click("Converter a PNG");
    const dark = decodePng(await waitFile(app, "forma.png"));
    c.ok(dark.px(2, 2).join() === "0,0,0,255" || dark.px(2, 2).join() === "0,0,0,255", "co fondo negro, a esquina sae negra e opaca", dark.px(2, 2).join());
    await app.select("Formato de saída", "jpg");
    await app.sleep(300);
    const radios = await app.ev(`[...document.querySelectorAll('.stack [role=radio]')].map(b=>b.title||b.textContent.trim())`);
    c.ok(!radios.includes("Transparente") && radios.includes("Personalizado"), "o JPG ofrece os fondos, sen «Transparente»", radios.join());
    await app.select("Formato de saída", "png");
    await app.click("Transparente");

    await app.select("Formato de saída", "webp");
    await app.click("Converter a WEBP");
    const web = await waitFile(app, "forma.webp");
    c.ok(!!web && web.toString("latin1", 0, 4) === "RIFF" && web.toString("latin1", 8, 12) === "WEBP", "sae un WebP de verdade");

    await app.select("Formato de saída", "jpg");
    await app.click("Converter a JPG");
    const jpg = await waitFile(app, "forma.jpg");
    c.ok(!!jpg && jpg[0] === 0xff && jpg[1] === 0xd8, "sae un JPG de verdade");
    c.ok(fs.readFileSync(svg, "utf8") === SVG, "o SVG orixinal non cambia");
  },
};
