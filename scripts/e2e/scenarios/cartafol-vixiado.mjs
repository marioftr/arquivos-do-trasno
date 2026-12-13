// Cartafol vixiado: o que cae no cartafol pasa polo fluxo e vai a «Procesados»; o que xa había, e o doutro tipo, non se toca.
import fs from "node:fs";
import path from "node:path";

export default {
  about: "Cartafol vixiado: fluxo de imaxe aplicado só aos ficheiros novos, resultado en «Procesados» e axustes en Axustes",
  async run(app, c) {
    const watched = path.join(app.media, "vixiado");
    fs.rmSync(watched, { recursive: true, force: true });
    fs.mkdirSync(watched, { recursive: true });
    const before = await app.textImage("antes.png", ["Xa estaba", "aquí"]);
    fs.copyFileSync(before, path.join(watched, "antes.png"));
    const flow = { id: "vix1", name: "Pequena", kind: "imaxe", steps: [{ t: "resize", side: 200 }, { t: "convert", to: "webp", quality: 70 }] };
    await app.ev(`localStorage.setItem('arquivos-do-trasno.fluxos', ${JSON.stringify(JSON.stringify([flow]))}); localStorage.removeItem('arquivos-do-trasno.cartafol-vixiado')`);
    await app.reload();

    // ---- Axustes: sen cartafol non se pode acender
    await app.radial("Axustes");
    await app.sleep(500);
    const sec = await app.ev(`[...document.querySelectorAll('section')].find(s=>s.querySelector('h3')?.textContent.includes('Cartafol vixiado'))?.innerText.split(String.fromCharCode(10)).join(' | ')||''`);
    c.ok(/Escoller cartafol/.test(sec) && /Fluxo/.test(sec) && /Vixiar o cartafol/.test(sec), "Axustes ten a sección «Cartafol vixiado»", sec);
    c.ok(await app.ev(`!![...document.querySelectorAll('.toggle')].find(x=>x.querySelector('.lab')?.textContent.trim()==='Vixiar o cartafol')?.querySelector('input').disabled`), "sen cartafol e fluxo o interruptor está desactivado");

    // ---- acéndese (como o deixaría o selector) e a app xa non o mira ata que cae algo novo
    await app.ev(`localStorage.setItem('arquivos-do-trasno.cartafol-vixiado', ${JSON.stringify(JSON.stringify({ on: true, dir: watched, flowId: "vix1" }))})`);
    await app.reload();
    await app.sleep(7000); // unha volta para mirar o que hai (non se toca)
    const out = path.join(watched, "Procesados");
    c.ok(!fs.existsSync(out) || fs.readdirSync(out).length === 0, "o que xa había non se procesa");

    // un ficheiro novo da imaxe e outro doutro tipo
    const now = await app.textImage("novo.png", ["Ficheiro", "novo"]);
    fs.copyFileSync(now, path.join(watched, "novo.png"));
    fs.writeFileSync(path.join(watched, "notas.txt"), "non é unha imaxe");
    const t0 = Date.now();
    while (Date.now() - t0 < 60000 && !(fs.existsSync(out) && fs.readdirSync(out).some((f) => f.endsWith(".webp")))) await app.sleep(500);
    const made = fs.existsSync(out) ? fs.readdirSync(out) : [];
    c.ok(made.length === 1 && made[0] === "novo-fluxo.webp", "o ficheiro novo sae en «Procesados» co nome do fluxo", made.join(", "));
    const left = fs.readdirSync(watched).sort();
    c.ok(left.includes("novo.png") && left.includes("antes.png") && left.includes("notas.txt"), "os orixinais seguen no cartafol", left.join(", "));
    c.ok(!made.some((f) => f.startsWith(".trasno")) && !fs.readdirSync(watched).some((f) => f.startsWith(".trasno")), "sen ficheiros intermedios");

    // non se repite ao seguinte ciclo
    await app.sleep(8000);
    c.ok(fs.readdirSync(out).length === 1, "tras varias voltas non se volve procesar");

    // ---- apagado: o que cae xa non se procesa
    await app.ev(`localStorage.setItem('arquivos-do-trasno.cartafol-vixiado', ${JSON.stringify(JSON.stringify({ on: false, dir: watched, flowId: "vix1" }))})`);
    await app.reload();
    fs.copyFileSync(now, path.join(watched, "outro.png"));
    await app.sleep(10000);
    c.ok(fs.readdirSync(out).length === 1, "co interruptor apagado non se procesa nada");
  },
};
