// Un DVD-Video de mostra (cartafol VIDEO_TS con IFO, BUP e VOB de verdade), feito só con FFmpeg e este ficheiro.
// Serve para probar a lectura de discos sen ter un disco: Rust (`tests/it/dvd.rs`) e as probas da app usan o mesmo.
//
//   node scripts/e2e/dvd.mjs <ffmpeg> <saída> [opcións en JSON]
//
// Opcións: `segments` (lista de `{ seconds, black, still }`), `cells` (cada segmento nunha cela propia: comezan co reloxo a cero, como
// nos discos gravados por un aparello), `audio` («ac3» ou «lpcm»), `scrambled` (marca os paquetes como cifrados con CSS),
// `title` (nome da carpeta de saída: «VIDEO_TS»), `no_nav` (non escribe a información de navegación: só IFO e VOB, un disco roto).
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";

const SECTOR = 2048;
const NONE = 0x3fffffff;

const be32 = (b, o, v) => b.writeUInt32BE(v >>> 0, o);
const be16 = (b, o, v) => b.writeUInt16BE(v & 0xffff, o);

/** Tempo BCD de DVD (hh mm ss ff, con a taxa nos dous bits altos dos fotogramas): 25 fps = 01. */
function bcdTime(seconds) {
  const total = Math.max(0, seconds);
  const h = Math.floor(total / 3600), m = Math.floor((total % 3600) / 60), s = Math.floor(total % 60);
  const f = Math.min(24, Math.round((total - Math.floor(total)) * 25));
  const bcd = (n) => ((Math.floor(n / 10) & 0xf) << 4) | (n % 10);
  return Buffer.from([bcd(h), bcd(m), bcd(s), bcd(f) | 0x40]);
}

function ffmpegVob(ffmpeg, seg, audio, out) {
  const v = seg.black ? `color=c=black:s=720x576:r=25:d=${seg.seconds}` : `testsrc=s=720x576:r=25:d=${seg.seconds}`;
  const a = seg.black ? `anullsrc=r=48000:cl=stereo` : `sine=f=${seg.f ?? 440}:r=48000`;
  const codec = audio === "lpcm" ? ["-c:a", "pcm_dvd", "-ar", "48000", "-ac", "2"] : ["-c:a", "ac3", "-b:a", "192k", "-ar", "48000", "-ac", "2"];
  const r = spawnSync(ffmpeg, ["-v", "error", "-y", "-f", "lavfi", "-i", v, "-f", "lavfi", "-t", String(seg.seconds), "-i", a, "-shortest",
    "-c:v", "mpeg2video", "-b:v", "3M", "-maxrate", "6M", "-bufsize", "1835008", "-g", "12", "-bf", "2", "-pix_fmt", "yuv420p", "-aspect", "4:3", ...codec, "-f", "dvd", out]);
  if (r.status !== 0) throw new Error("FFmpeg non puido facer o VOB: " + r.stderr);
  return fs.readFileSync(out);
}

/** O que hai nun sector: onde empeza cada paquete PES (despois da cabeceira de pack e das súas stuffing bytes). */
function packets(sec) {
  const out = [];
  let pos = 14 + (sec[13] & 7);
  while (pos + 6 <= SECTOR && sec[pos] === 0 && sec[pos + 1] === 0 && sec[pos + 2] === 1) {
    const id = sec[pos + 3];
    const len = sec.readUInt16BE(pos + 4);
    out.push({ id, pos, len });
    pos += 6 + len;
  }
  return out;
}

const pts = (b, o) => ((b[o] & 0x0e) * 2 ** 29) + b[o + 1] * 2 ** 22 + ((b[o + 2] & 0xfe) >> 1) * 2 ** 15 + b[o + 3] * 2 ** 7 + (b[o + 4] >> 1);
const scr = (b) => ((b[4] & 0x38) >> 3) * 2 ** 30 + (b[4] & 3) * 2 ** 28 + b[5] * 2 ** 20 + ((b[6] & 0xf8) >> 3) * 2 ** 15 + (b[6] & 3) * 2 ** 13 + b[7] * 2 ** 5 + (b[8] >> 3);

/** Enche a navegación (PCI e DSI) de cada VOBU dun VOB que escribiu FFmpeg con ocos baleiros. `base`: sector onde empeza este VOB no conxunto. */
function fillNav(vob, base, vobId, cellId) {
  const n = vob.length / SECTOR;
  const navs = [];
  for (let i = 0; i < n; i++) {
    const s = vob.subarray(i * SECTOR, (i + 1) * SECTOR);
    if (s.readUInt32BE(14) === 0x000001bb && s.readUInt32BE(38) === 0x000001bf) navs.push(i);
  }
  if (!navs.length) throw new Error("O VOB non ten paquetes de navegación");
  const info = navs.map((start, k) => {
    const end = (k + 1 < navs.length ? navs[k + 1] : n) - 1;
    let first = null, last = null, video = false;
    for (let i = start; i <= end; i++) {
      const s = vob.subarray(i * SECTOR, (i + 1) * SECTOR);
      for (const p of packets(s)) {
        if (p.id === 0xe0) {
          video = true;
          if (s[p.pos + 7] & 0x80) {
            const t = pts(s, p.pos + 9);
            if (first === null || t < first) first = t;
            if (last === null || t > last) last = t;
          }
        }
      }
    }
    return { start, end, first, last, video };
  });
  // Os VOBU sen PTS (negro moi comprimido) herdan o do anterior.
  let prev = 0;
  for (const v of info) { if (v.first === null) { v.first = prev; v.last = prev; } prev = v.last; }
  let elapsed = 0;
  info.forEach((v, k) => {
    const next = info[k + 1];
    const sPtm = v.first;
    const ePtm = next ? next.first : v.last + 3600;
    const len = v.end - v.start;
    const sec = vob.subarray(v.start * SECTOR, (v.start + 1) * SECTOR);
    const lbn = base + v.start;
    const dur = Math.max(0, (ePtm - sPtm) / 90000);
    // PCI: substream 0, despois pci_gi
    const pci = 38 + 6;
    sec.fill(0, pci, 1024);
    be32(sec, pci + 1, lbn);
    be32(sec, pci + 5, 0); // categoría + zeros
    be32(sec, pci + 9, 0); // uop
    be32(sec, pci + 13, sPtm);
    be32(sec, pci + 17, ePtm);
    be32(sec, pci + 21, ePtm);
    bcdTime(dur).copy(sec, pci + 25);
    // DSI
    const dsi = 1024 + 6;
    sec.fill(0, dsi, SECTOR);
    sec[dsi] = 0x01;
    be32(sec, dsi + 1, scr(sec) & 0xffffffff);
    be32(sec, dsi + 5, lbn);
    be32(sec, dsi + 9, len);
    be32(sec, dsi + 13, Math.min(len, 20));
    be32(sec, dsi + 17, Math.min(len, 20));
    be32(sec, dsi + 21, Math.min(len, 20));
    be16(sec, dsi + 25, vobId);
    sec[dsi + 28] = cellId;
    bcdTime(elapsed).copy(sec, dsi + 29);
    // sml_pbi (148) + sml_agli (54) = 202 bytes a cero, despois vobu_sri
    const sri = dsi + 33 + 148 + 54;
    const hasNext = !!next;
    be32(sec, sri, v.video ? 0x80000000 | NONE : NONE); // next_video
    for (let i = 0; i < 19; i++) be32(sec, sri + 4 + i * 4, NONE);
    be32(sec, sri + 80, hasNext ? (next.video ? 0x80000000 : 0) | (next.start - v.start) : NONE);
    be32(sec, sri + 84, k ? (info[k - 1].video ? 0x80000000 : 0) | (v.start - info[k - 1].start) : NONE);
    for (let i = 0; i < 19; i++) be32(sec, sri + 88 + i * 4, NONE);
    be32(sec, sri + 164, NONE);
    // synci: sen axustes (a cero)
    elapsed += dur;
  });
  return { navs: info, sectors: n };
}

/** O IFO do VMG: primeira reprodución que salta ao título 1, e a táboa de títulos. */
function vmgIfo(titles) {
  const b = Buffer.alloc(SECTOR * 3);
  b.write("DVDVIDEO-VMG", 0, "ascii");
  be32(b, 0x0c, 0); // preenche despois
  b.writeUInt8(0x00, 0x20);
  b.writeUInt8(0x11, 0x21); // versión 1.1
  be16(b, 0x26, 1); // volumes
  be16(b, 0x28, 1);
  b.writeUInt8(1, 0x2a);
  be16(b, 0x3e, 1); // title sets
  b.write("TRASNO", 0x40, "ascii");
  // primeira reprodución en 0x400: unha pre-orde JumpTT 1
  const fp = 0x400;
  b.writeUInt8(0x00, fp + 0x02);
  b.writeUInt8(0x00, fp + 0x03);
  // PGC mínimo: o mesmo que un PGC de 0 celas, con táboa de ordes en 0xEC
  be16(b, fp + 0xe4, 0xec);
  be16(b, fp + 0xec, 1); // pre
  be16(b, fp + 0xee, 0); // post
  be16(b, fp + 0xf0, 0); // cell
  be16(b, fp + 0xf2, 7 + 8);
  Buffer.from([0x30, 0x02, 0x00, 0x00, 0x00, 1, 0x00, 0x00]).copy(b, fp + 0xf4);
  be32(b, 0x84, fp);
  // TT_SRPT no sector 1
  const tt = SECTOR;
  be32(b, 0xc4, 1);
  be16(b, tt, titles.length);
  be32(b, tt + 4, 8 + 12 * titles.length - 1);
  titles.forEach((t, i) => {
    const o = tt + 8 + 12 * i;
    b.writeUInt8(0x3c, o); // título dun só PGC, sen saltos
    b.writeUInt8(1, o + 1);
    be16(b, o + 2, t.chapters);
    b.writeUInt8(1, o + 6);
    b.writeUInt8(i + 1, o + 7);
    be32(b, o + 8, 0);
  });
  // VTS_ATRT no sector 2 (obrigatoria): un só conxunto de títulos
  const at = SECTOR * 2;
  be32(b, 0xd0, 2);
  be16(b, at, 1);
  be32(b, at + 4, 8 + 4 + 512 - 1);
  be32(b, at + 8, 12);
  be32(b, at + 12, 511); // last_byte do vts_attributes
  be32(b, 0x1c, 2); // último sector do IFO (3 sectores: 0, 1 e 2)
  be32(b, 0x0c, 5); // último do VMG: IFO e BUP, 6 sectores
  be32(b, 0x80, 0x400 + 0xf4 + 8);
  return b;
}

/** O IFO do conxunto de títulos: un título cun PGC de varias celas. */
function vtsIfo(spec) {
  const { cells, vobSectors, audio, vobus } = spec;
  const total = cells.reduce((a, c) => a + c.seconds, 0);
  const chapters = cells.length;
  const parts = [];
  // PTT_SRPT (sector 1)
  const ptt = Buffer.alloc(SECTOR);
  be16(ptt, 0, 1);
  be32(ptt, 4, 8 + 4 + 4 * chapters - 1);
  be32(ptt, 8, 12);
  for (let i = 0; i < chapters; i++) { be16(ptt, 12 + i * 4, 1); be16(ptt, 14 + i * 4, i + 1); }
  parts.push(ptt);
  // PGCIT (sector 2): un PGC
  const pgcit = Buffer.alloc(SECTOR);
  be16(pgcit, 0, 1);
  const pgcOff = 8 + 8;
  pgcit.writeUInt8(0x81, 8); // entrada, título 1
  be32(pgcit, 12, pgcOff);
  const pgc = pgcOff;
  pgcit.writeUInt8(chapters, pgc + 2);
  pgcit.writeUInt8(cells.length, pgc + 3);
  bcdTime(total).copy(pgcit, pgc + 4);
  be16(pgcit, pgc + 0xc, 0x8000); // o son 0 está activo
  const prog = pgc + 0xec;
  const cellPlay = prog + chapters;
  const cellPlayAt = (cellPlay + 1) & ~1;
  const cellPos = cellPlayAt + 24 * cells.length;
  be16(pgcit, pgc + 0xe4, 0);
  be16(pgcit, pgc + 0xe6, prog - pgc);
  be16(pgcit, pgc + 0xe8, cellPlayAt - pgc);
  be16(pgcit, pgc + 0xea, cellPos - pgc);
  for (let i = 0; i < chapters; i++) pgcit.writeUInt8(i + 1, prog + i);
  let at = 0;
  cells.forEach((c, i) => {
    const o = cellPlayAt + 24 * i;
    pgcit.writeUInt8(i ? 0x02 : 0x00, o); // o reloxo reinícase en cada cela
    pgcit.writeUInt8(c.still ?? 0, o + 2); // pausa da cela (255: ata que se pulse)
    bcdTime(c.seconds).copy(pgcit, o + 4);
    be32(pgcit, o + 8, c.first);
    be32(pgcit, o + 12, 0);
    be32(pgcit, o + 16, c.lastVobu);
    be32(pgcit, o + 20, c.last);
    be16(pgcit, cellPos + 4 * i, 1);
    pgcit.writeUInt8(i + 1, cellPos + 4 * i + 3);
    at += c.last + 1;
  });
  be32(pgcit, 4, cellPos + 4 * cells.length - 1);
  parts.push(pgcit);
  // C_ADT (sector 3)
  const cadt = Buffer.alloc(SECTOR);
  be16(cadt, 0, 1);
  be32(cadt, 4, 8 + 12 * cells.length - 1);
  cells.forEach((c, i) => {
    const o = 8 + 12 * i;
    be16(cadt, o, 1);
    cadt.writeUInt8(i + 1, o + 2);
    be32(cadt, o + 4, c.first);
    be32(cadt, o + 8, c.last);
  });
  parts.push(cadt);
  // VOBU_ADMAP (sector 4 en adiante)
  const adm = Buffer.alloc(Math.ceil((4 + 4 * vobus.length) / SECTOR) * SECTOR);
  be32(adm, 0, 4 * vobus.length + 3);
  vobus.forEach((v, i) => be32(adm, 4 + 4 * i, v));
  parts.push(adm);
  const body = Buffer.concat(parts);
  const mat = Buffer.alloc(SECTOR);
  mat.write("DVDVIDEO-VTS", 0, "ascii");
  const sectors = 1 + body.length / SECTOR;
  be32(mat, 0x0c, sectors * 2 + vobSectors - 1);
  be32(mat, 0x1c, sectors - 1);
  mat.writeUInt8(0x11, 0x21);
  be32(mat, 0x80, 0x3ff);
  be32(mat, 0xc4, sectors);
  be32(mat, 0xc8, 1);
  be32(mat, 0xcc, 2);
  be32(mat, 0xe0, 3);
  be32(mat, 0xe4, 4);
  // vídeo MPEG-2 PAL 4:3 720×576
  mat.writeUInt8(0x50, 0x200);
  mat.writeUInt8(0x00, 0x201);
  be16(mat, 0x202, 1);
  if (audio === "lpcm") {
    mat.writeUInt8((4 << 5) | (1 << 2), 0x204);
    mat.writeUInt8(1, 0x205); // 16 bits, 48 kHz, 2 canles
  } else {
    mat.writeUInt8((0 << 5) | (1 << 2), 0x204);
    mat.writeUInt8(1, 0x205);
  }
  mat.write("es", 0x206, "ascii");
  be16(mat, 0x254, 0);
  return Buffer.concat([mat, body]);
}

export function buildDvd(ffmpeg, outDir, o = {}) {
  const segments = o.segments ?? [{ seconds: 6 }];
  const audio = o.audio ?? "ac3";
  const root = path.join(outDir, o.title ?? "VIDEO_TS");
  fs.mkdirSync(root, { recursive: true });
  const tmp = fs.mkdtempSync(path.join(outDir, ".v-"));
  const vobs = [];
  const cells = [];
  const vobus = [];
  let base = 0;
  const groups = o.cells ? segments.map((s) => [s]) : [segments];
  groups.forEach((g, ci) => {
    // varios segmentos nunha cela: un só VOB feito de todos (FFmpeg xunta o fluxo)
    let vob;
    if (g.length === 1) vob = ffmpegVob(ffmpeg, g[0], audio, path.join(tmp, `c${ci}.vob`));
    else {
      const parts = g.map((s, i) => ffmpegVob(ffmpeg, s, audio, path.join(tmp, `c${ci}_${i}.vob`)));
      vob = Buffer.concat(parts);
    }
    if (!o.no_nav) {
      const info = fillNav(vob, base, 1, ci + 1);
      cells.push({ seconds: g.reduce((a, s) => a + s.seconds, 0), first: base, last: base + info.sectors - 1, lastVobu: base + info.navs[info.navs.length - 1].start, still: g[0].still });
      info.navs.forEach((v) => vobus.push(base + v.start));
    } else {
      cells.push({ seconds: g.reduce((a, s) => a + s.seconds, 0), first: base, last: base + vob.length / SECTOR - 1, lastVobu: base });
    }
    base += vob.length / SECTOR;
    vobs.push(vob);
  });
  let data = Buffer.concat(vobs);
  if (o.scrambled) {
    for (let i = 0; i < data.length / SECTOR; i++) {
      const s = data.subarray(i * SECTOR, (i + 1) * SECTOR);
      if (s.readUInt32BE(0) === 0x000001ba && s.readUInt32BE(14) !== 0x000001bb) s[0x14] |= 0x30;
    }
  }
  // Os VOB parten en ficheiros de 1 GiB como mandan as normas; as probas non chegan a tanto.
  fs.writeFileSync(path.join(root, "VTS_01_1.VOB"), data);
  const vts = vtsIfo({ cells, vobSectors: data.length / SECTOR, audio, vobus });
  fs.writeFileSync(path.join(root, "VTS_01_0.IFO"), vts);
  fs.writeFileSync(path.join(root, "VTS_01_0.BUP"), vts);
  const vmg = vmgIfo([{ chapters: cells.length }]);
  fs.writeFileSync(path.join(root, "VIDEO_TS.IFO"), vmg);
  fs.writeFileSync(path.join(root, "VIDEO_TS.BUP"), vmg);
  fs.rmSync(tmp, { recursive: true, force: true });
  return { root, sectors: data.length / SECTOR, seconds: segments.reduce((a, s) => a + s.seconds, 0) };
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"))) {
  const [ffmpeg, out, json] = process.argv.slice(2);
  const r = buildDvd(ffmpeg, out, json ? JSON.parse(json) : {});
  console.log(JSON.stringify(r));
}
