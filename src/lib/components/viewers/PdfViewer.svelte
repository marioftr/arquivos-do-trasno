<script lang="ts">
  import { onDestroy } from "svelte";
  import * as pdfjs from "pdfjs-dist";
  import { getPdf, viewState } from "../../pdfCache";
  import * as engine from "../../engine";
  import { toast } from "../../toasts";
  import { tr } from "../../i18n";
  import Icon from "../Icon.svelte";
  import { actionFor } from "../../keymap";
  import { get } from "svelte/store";
  import { pdfOverlay, pdfJump, type EditPreview, type FileEntry, type PdfOverlay, type RedactBox } from "../../files";
  import { fontCss, type FontSpec } from "../../fonts";
  import { t } from "../../i18n";
  import ZoomRuler from "../ui/ZoomRuler.svelte";
  import FindBar from "../ui/FindBar.svelte";
  import { tick, onMount } from "svelte";
  import "pdfjs-dist/web/pdf_viewer.css";


  export let file: FileEntry;

  interface PageInfo {
    n: number;
    wrap: HTMLDivElement;
    canvas: HTMLCanvasElement;
    ptW: number; // tamaño da páxina en puntos (sen zoom)
    ptH: number;
    w: number; // píxeles CSS co zoom actual
    h: number;
    view: number[]; // caixa da páxina en puntos [x0, y0, x1, y1]
    s: number; // píxeles CSS por punto
    renderedS: number; // escala á que está debuxada a imaxe (0 = aínda sen debuxar)
    task: pdfjs.RenderTask | null;
  }

  let container: HTMLDivElement;
  let doc: pdfjs.PDFDocumentProxy | null = null;
  // Zoom en %: 100 % = tamaño real (96 ppp). A regra e os atallos móvense entre estes límites.
  const ZMIN = 25;
  const ZMAX = 400;
  let scale = 80;
  let error = "";
  let encrypted = false;
  let token = 0;
  let pages: PageInfo[] = [];
  let current = 1; // páxina que se está vendo
  // Barra de abaixo: con pouco ancho encolle o texto dos botóns e despois agóchase a regra.
  let barW = 9999;
  $: compact = barW < 840;
  $: tiny = barW < 540;

  // ---- axustar ao espazo dispoñible (ancho ou páxina enteira); segue o tamaño da xanela
  let fitMode: "none" | "width" | "page" = "width";
  let ro: ResizeObserver;
  let lastBox = "";
  /** Zoom (%) que encaixa a páxina co modo de axuste actual. */
  async function fitPercent(d: pdfjs.PDFDocumentProxy, pageNo: number): Promise<number | null> {
    if (!container || fitMode === "none") return null;
    const pg = await d.getPage(Math.max(1, Math.min(d.numPages, pageNo)));
    const [x0, y0, x1, y1] = pg.view;
    const w = (x1 - x0) * 1.333;
    const h = (y1 - y0) * 1.333;
    // Mídese a caixa exterior (que non cambia cando aparece ou desaparece unha barra de desprazamento) e
    // réstase unha reserva fixa: así o axuste nunca depende do que el mesmo provoca e a páxina non vibra.
    const availW = container.offsetWidth - 17 - 36;
    const availH = container.offsetHeight - 36;
    const pct = fitMode === "width" ? (availW / w) * 100 : Math.min(availW / w, availH / h) * 100;
    return Math.max(ZMIN, Math.min(ZMAX, Math.floor(pct)));
  }
  async function applyFit() {
    if (!doc) return;
    const next = await fitPercent(doc, current);
    if (next !== null && Math.abs(next - scale) > 1) scale = next;
  }
  function setFit(m: "width" | "page") {
    fitMode = m;
    applyFit();
  }
  $: if (doc && container && fitMode !== "none") applyFit();
  onMount(() => {
    // Ao redimensionar, o axuste ao ancho agarda a que se solte (se non, as páxinas redebuxaríanse en cada píxel e parpadearían).
    let fitTimer: ReturnType<typeof setTimeout>;
    ro = new ResizeObserver(() => {
      // Só se reaxusta cando cambia de verdade o tamaño da caixa, non cando a barra de desprazamento fai aparecer ou desaparecer espazo.
      const k = container ? `${container.offsetWidth}x${container.offsetHeight}` : "";
      if (k === lastBox) return;
      lastBox = k;
      clearTimeout(fitTimer);
      fitTimer = setTimeout(applyFit, 180);
    });
    return () => ro.disconnect();
  });
  $: if (ro && container) ro.observe(container);

  // ---- buscar (Ctrl+F): o texto de cada páxina léese a petición e márcanse os cadros onde aparece
  interface Hit { page: number; rect: HTMLDivElement | null; item: any; at: number }
  let find = false;
  let query = "";
  let hits: Hit[] = [];
  let cur = 0; // 1..hits.length
  let searching = false;
  let searchToken = 0;
  const textCache = new Map<number, any[]>();
  let debounce: ReturnType<typeof setTimeout>;
  $: query, find, schedule();

  function schedule() {
    clearTimeout(debounce);
    if (!find || !query.trim()) {
      hits = [];
      cur = 0;
      clearMarks();
      return;
    }
    debounce = setTimeout(runSearch, 250);
  }
  function clearMarks() {
    container?.querySelectorAll(".hl").forEach((e) => e.remove());
  }
  async function runSearch() {
    const mine = ++searchToken;
    const d = doc;
    if (!d) return;
    searching = true;
    const q = query.trim().toLowerCase();
    const found: Hit[] = [];
    for (let n = 1; n <= d.numPages; n++) {
      if (mine !== searchToken) return;
      let items = textCache.get(n);
      if (!items) {
        items = (await (await d.getPage(n)).getTextContent()).items.filter((i: any) => typeof i.str === "string" && i.str);
        textCache.set(n, items);
      }
      for (const item of items) {
        const low = item.str.toLowerCase();
        for (let i = low.indexOf(q); i !== -1; i = low.indexOf(q, i + q.length)) found.push({ page: n, rect: null, item, at: i });
      }
    }
    if (mine !== searchToken) return;
    searching = false;
    hits = found;
    cur = found.length ? 1 : 0;
    await drawHits();
    goHit();
  }
  /** Debuxa un cadro amarelo sobre cada resultado das páxinas xa pintadas. */
  async function drawHits() {
    clearMarks();
    const d = doc;
    if (!d || !hits.length) return;
    const q = query.trim().length;
    for (const h of hits) {
      const p = pages[h.page - 1];
      if (!p) continue;
      const vp = (await d.getPage(h.page)).getViewport({ scale: p.s });
      const tx = pdfjs.Util.transform(vp.transform, h.item.transform);
      const len = Math.max(1, h.item.str.length);
      const w = h.item.width * p.s;
      const ht = (h.item.height || Math.abs(tx[3])) * p.s;
      const el = document.createElement("div");
      el.className = "hl";
      el.style.cssText = `left:${tx[4] + (w * h.at) / len}px;top:${tx[5] - ht}px;width:${(w * q) / len}px;height:${ht}px`;
      p.wrap.appendChild(el);
      h.rect = el;
    }
    markCurrent();
  }
  function markCurrent() {
    hits.forEach((h, i) => h.rect?.classList.toggle("cur", i + 1 === cur));
  }
  function goHit() {
    markCurrent();
    const h = hits[cur - 1];
    if (!h) return;
    (h.rect ?? pages[h.page - 1]?.wrap)?.scrollIntoView({ block: "center", behavior: "smooth" });
  }
  const step = (d: number) => {
    if (!hits.length) return;
    cur = ((cur - 1 + d + hits.length) % hits.length) + 1;
    goHit();
  };

  // ---- páxinas
  function onScroll() {
    if (!container || !pages.length) return;
    const mid = container.scrollTop + container.clientHeight / 3;
    let n = 1;
    for (const p of pages) if (p.wrap.offsetTop - container.offsetTop <= mid) n = p.n;
    current = n;
  }
  function goto(n: number) {
    if (!doc) return;
    const k = Math.max(1, Math.min(doc.numPages, Math.round(n)));
    pages[k - 1]?.wrap.scrollIntoView({ block: "start" });
    current = k;
  }

  /** Zoom co panel táctil (pinza) ou con Ctrl + roda: o punto baixo o punteiro queda no seu sitio. */
  function pinchZoom(node: HTMLElement) {
    // Os xestos do touchpad chegan como moitos eventos pequenos con Ctrl; a roda do rato, como saltos grandes. Súmanse e aplícanse
    // unha vez por fotograma, e o desprazamento axústase no mesmo fotograma en que cambia o tamaño (se non, a páxina salta).
    let pending = 0;
    let frame = 0;
    let cx = 0;
    let cy = 0;
    const flush = async () => {
      frame = 0;
      const next = Math.max(ZMIN, Math.min(ZMAX, scale * Math.exp(pending)));
      if (Math.abs(next - scale) < Math.max(0.15, scale * 0.002)) return; // o resto vai acumulándose
      pending = 0;
      const r = node.getBoundingClientRect();
      const fx = (node.scrollLeft + cx - r.left) / Math.max(1, node.scrollWidth);
      const fy = (node.scrollTop + cy - r.top) / Math.max(1, node.scrollHeight);
      fitMode = "none";
      scale = Math.round(next * 10) / 10;
      await tick();
      node.scrollLeft = fx * node.scrollWidth - (cx - r.left);
      node.scrollTop = fy * node.scrollHeight - (cy - r.top);
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      // Un clic de roda (±100) vale un paso do 10 %; o touchpad, o seu desprazamento fino.
      const notch = e.deltaMode !== 0 || Math.abs(e.deltaY) >= 50;
      pending += notch ? -Math.sign(e.deltaY) * Math.log(1.1) : Math.max(-0.15, Math.min(0.15, -e.deltaY * 0.008));
      cx = e.clientX;
      cy = e.clientY;
      if (!frame) frame = requestAnimationFrame(() => void flush());
    };
    node.addEventListener("wheel", onWheel, { passive: false });
    return {
      destroy: () => {
        node.removeEventListener("wheel", onWheel);
        if (frame) cancelAnimationFrame(frame);
      },
    };
  }

  function key(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    const id = actionFor(e, "pdf");
    if (id === "p.find") {
      e.preventDefault();
      find = true;
      return;
    }
    if (!id || t.closest("input, select, textarea, [contenteditable], [data-filelist]")) return;
    if (id === "p.next") goto(current + 1);
    else if (id === "p.prev") goto(current - 1);
    else if (id === "p.first") goto(1);
    else if (id === "p.last" && doc) goto(doc.numPages);
    else if (id === "p.zoomIn") ((fitMode = "none"), (scale = Math.min(ZMAX, scale + 10)));
    else if (id === "p.zoomOut") ((fitMode = "none"), (scale = Math.max(ZMIN, scale - 10)));
    else if (id === "p.fitWidth") setFit("width");
    else if (id === "p.fitPage") setFit("page");
    else return;
    e.preventDefault();
  }

  $: if ($pdfJump && doc) {
    goto($pdfJump.page);
    pdfJump.set(null);
  }

  $: filePath = file.path;
  $: open(filePath);
  $: if (doc && container) syncDoc(doc, scale);
  $: paint($pdfOverlay, pages);

  async function open(path: string) {
    const mine = ++token;
    error = "";
    encrypted = false;
    const st = viewState.get(path);
    current = st?.page ?? 1;
    if (st) {
      scale = st.scale;
      fitMode = st.fit;
    }
    try {
      doc = null;
      const loaded = await getPdf(path);
      if (mine !== token) return;
      // O zoom xa vai axustado ao abrir: se non, o PDF debuxábase dúas veces (ao tamaño vello e ao axustado) e parpadeaba.
      const fitted = await fitPercent(loaded, current);
      if (mine !== token) return;
      if (fitted !== null) scale = fitted;
      doc = loaded;
    } catch (e: any) {
      if (e?.name === "PasswordException") encrypted = true;
      else error = String(e?.message ?? e);
    }
  }

  // ---- debuxo preguiceiro. O zoom non refai as páxinas: estira a imaxe que xa hai (e a capa de texto) ao momento e, cando o
  // zoom se detén, debuxa de novo só as páxinas que se ven, nun lenzo á parte que se troca de golpe. Así nunca hai un
  // fotograma en branco nin parpadeo, e a cola de debuxo non pode quedar parada.
  const DPR = () => window.devicePixelRatio || 1;
  const scaleOf = (pct: number) => (pct / 100) * 1.333;
  let io: IntersectionObserver | null = null;
  const visible = new Set<PageInfo>();
  const queue: PageInfo[] = [];
  let pumping = false;
  let builtFor: pdfjs.PDFDocumentProxy | null = null;
  let buildToken = 0;
  let curS = scaleOf(80);
  let repaintTimer: ReturnType<typeof setTimeout> | undefined;
  const proxies = new Map<number, pdfjs.PDFPageProxy>();
  async function proxy(d: pdfjs.PDFDocumentProxy, n: number) {
    let pg = proxies.get(n);
    if (!pg) {
      pg = await d.getPage(n);
      proxies.set(n, pg);
    }
    return pg;
  }
  const topOf = (p: PageInfo) => p.wrap.offsetTop - container.offsetTop;

  function enqueue(p: PageInfo) {
    if (p.renderedS === curS || queue.includes(p)) return;
    queue.push(p);
    void pump();
  }
  async function pump() {
    if (pumping) return;
    pumping = true;
    try {
      while (queue.length) {
        // a que está máis preto do que se está vendo, primeiro
        const mid = container.scrollTop + container.clientHeight / 2;
        queue.sort((x, y) => Math.abs(topOf(x) + x.h / 2 - mid) - Math.abs(topOf(y) + y.h / 2 - mid));
        const pg = queue.shift()!;
        if (pg.renderedS === curS || !visible.has(pg) || !pg.wrap.isConnected) continue;
        await paintPage(pg);
        await new Promise((r) => setTimeout(r, 0));
      }
    } finally {
      pumping = false;
    }
    // Se entrou algo mentres se pechaba o bucle, segue.
    if (queue.length) void pump();
  }
  async function paintPage(pg: PageInfo) {
    const d = doc;
    if (!d || d !== builtFor) return;
    const s = curS;
    const mine = buildToken;
    const page = await proxy(d, pg.n);
    if (mine !== buildToken || s !== curS || !pg.wrap.isConnected) return;
    const viewport = page.getViewport({ scale: s });
    const dpr = DPR();
    // Debúxase nun lenzo novo e só se troca polo vello cando está listo: o que se ve non se apaga nin un instante.
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.floor(viewport.width * dpr));
    c.height = Math.max(1, Math.floor(viewport.height * dpr));
    c.style.width = `${viewport.width}px`;
    c.style.height = `${viewport.height}px`;
    const task = page.render({ canvasContext: c.getContext("2d")!, viewport, transform: dpr !== 1 ? [dpr, 0, 0, dpr, 0, 0] : undefined });
    pg.task = task;
    try {
      await task.promise;
    } catch {
      // cancelado por un zoom novo (ou debuxo cortado): a páxina volve á cola cando o zoom se detén
      return;
    } finally {
      if (pg.task === task) pg.task = null;
    }
    if (mine !== buildToken || s !== curS || !pg.wrap.isConnected) return;
    pg.wrap.replaceChild(c, pg.canvas);
    pg.canvas = c;
    pg.renderedS = s;
    try {
      // Capa de texto invisible por riba: permite seleccionar e copiar.
      const layer = document.createElement("div");
      layer.className = "textLayer";
      layer.style.setProperty("--scale-factor", String(s));
      await new pdfjs.TextLayer({ textContentSource: page.streamTextContent(), container: layer, viewport }).render();
      if (mine === buildToken && s === curS && pg.wrap.isConnected) {
        pg.wrap.querySelector(".textLayer")?.remove();
        pg.wrap.appendChild(layer);
      }
    } catch {
      // sen capa de texto: o resto do PDF segue vendose
    }
    try {
      await drawLinks(pg, page, viewport);
    } catch {
      // sen ligazóns: non pasa nada
    }
    paint(get(pdfOverlay), [pg]);
  }

  /** Ligazóns do PDF: as internas levan á páxina; as web piden confirmación antes de abrirse. */
  async function drawLinks(pg: PageInfo, page: pdfjs.PDFPageProxy, viewport: pdfjs.PageViewport) {
    const anns = await page.getAnnotations({ intent: "display" });
    pg.wrap.querySelector(".linkLayer")?.remove();
    const layer = document.createElement("div");
    layer.className = "linkLayer";
    for (const a of anns) {
      if (a.subtype !== "Link" || !a.rect || !(a.dest || a.url || a.unsafeUrl)) continue;
      const [x1, y1, x2, y2] = viewport.convertToViewportRectangle(a.rect);
      const el = document.createElement("a");
      el.href = "#";
      el.style.cssText = `left:${Math.min(x1, x2)}px;top:${Math.min(y1, y2)}px;width:${Math.abs(x2 - x1)}px;height:${Math.abs(y2 - y1)}px`;
      el.title = a.url ?? a.unsafeUrl ?? tr("Ir á páxina");
      el.addEventListener("click", (ev) => {
        ev.preventDefault();
        followLink(a);
      });
      layer.appendChild(el);
    }
    if (layer.childElementCount) pg.wrap.appendChild(layer);
  }
  async function followLink(a: any) {
    if (!doc) return;
    try {
      if (a.dest) {
        const dest = typeof a.dest === "string" ? await doc.getDestination(a.dest) : a.dest;
        const ref = Array.isArray(dest) ? dest[0] : null;
        const idx = ref && typeof ref === "object" ? await doc.getPageIndex(ref) : Number(ref);
        if (Number.isFinite(idx)) goto(idx + 1);
        return;
      }
      const url = String(a.url ?? a.unsafeUrl ?? "");
      if (/^https?:\/\//i.test(url)) {
        toast(tr("Este PDF quere levarte a: {url}", { url: url.length > 70 ? `${url.slice(0, 70)}…` : url }), {
          action: { label: tr("Abrir ligazón"), run: () => engine.openUrl(url).catch(() => toast(tr("A ligazón non se deixou abrir. Ensaiei, pero nada."), { kind: "warn" })) },
          ms: 9000,
        });
      }
    } catch {
      toast(tr("Esta ligazón apunta a un sitio que non atopo no PDF."), { kind: "warn" });
    }
  }
  /** Páxinas que quedan lonxe da pantalla liberan a súa imaxe (un PDF longo non enche a memoria). */
  function release(pg: PageInfo) {
    pg.task?.cancel();
    if (pg.renderedS === 0) return;
    pg.renderedS = 0;
    pg.canvas.width = 1;
    pg.canvas.height = 1;
    pg.wrap.querySelector(".textLayer")?.remove();
    pg.wrap.querySelector(".linkLayer")?.remove();
  }
  function onIntersect(entries: IntersectionObserverEntry[]) {
    for (const e of entries) {
      const pg = (e.target as any).__p as PageInfo;
      if (e.isIntersecting) {
        visible.add(pg);
        enqueue(pg);
      } else {
        visible.delete(pg);
        release(pg);
      }
    }
  }
  /** Tamaño dunha páxina co zoom dado (a imaxe que xa ten estírase ata o novo debuxo). */
  function sizePage(p: PageInfo, s: number) {
    p.s = s;
    p.w = p.ptW * s;
    p.h = p.ptH * s;
    p.wrap.style.width = `${p.w}px`;
    p.wrap.style.height = `${p.h}px`;
    p.canvas.style.width = `${p.w}px`;
    p.canvas.style.height = `${p.h}px`;
  }

  /** Abre o documento: crea unha soa vez os ocos de todas as páxinas. O zoom só cambia o seu tamaño. */
  async function build(d: pdfjs.PDFDocumentProxy) {
    const mine = ++buildToken;
    builtFor = d;
    io?.disconnect();
    io = null;
    for (const p of pages) p.task?.cancel();
    queue.length = 0;
    visible.clear();
    proxies.clear();
    pages = [];
    const first = await proxy(d, 1);
    if (mine !== buildToken) return;
    const vp1 = first.getViewport({ scale: 1 });
    const observer = new IntersectionObserver(onIntersect, { root: container, rootMargin: "900px 0px" });
    io = observer;
    const built: PageInfo[] = [];
    const frag = document.createDocumentFragment();
    for (let n = 1; n <= d.numPages; n++) {
      const wrap = document.createElement("div");
      wrap.className = "pg";
      const canvas = document.createElement("canvas");
      canvas.width = 1;
      canvas.height = 1;
      wrap.appendChild(canvas);
      frag.appendChild(wrap);
      const info: PageInfo = { n, wrap, canvas, ptW: vp1.width, ptH: vp1.height, w: 0, h: 0, view: first.view, s: curS, renderedS: 0, task: null };
      sizePage(info, curS);
      built.push(info);
    }
    container.replaceChildren(frag);
    for (const b of built) {
      (b.wrap as any).__p = b;
      observer.observe(b.wrap);
    }
    pages = built;
    goto(current);
    onScroll();
    // Tamaños reais das páxinas, en segundo plano (hai PDFs con páxinas de tamaños distintos).
    for (let n = 2; n <= d.numPages; n++) {
      if (mine !== buildToken) return;
      const page = await proxy(d, n);
      const vp = page.getViewport({ scale: 1 });
      const pg = built[n - 1];
      if (Math.abs(vp.width - pg.ptW) > 0.5 || Math.abs(vp.height - pg.ptH) > 0.5) {
        pg.ptW = vp.width;
        pg.ptH = vp.height;
        pg.view = page.view;
        sizePage(pg, curS);
      }
      if (n % 25 === 0) await new Promise((r) => setTimeout(r, 0));
    }
    if (mine === buildToken) {
      pages = pages;
      if (find && query.trim() && hits.length) {
        await tick();
        drawHits();
      }
    }
  }

  function syncDoc(d: pdfjs.PDFDocumentProxy, pct: number) {
    if (builtFor !== d) {
      curS = scaleOf(pct);
      void build(d);
    } else setScale(pct);
  }

  /** Cambia o zoom ao momento: o que se ve estírase e, cando o zoom para un chisco, repíntase nítido. */
  function setScale(pct: number) {
    const s = scaleOf(pct);
    if (Math.abs(s - curS) < 1e-6) return;
    // Mantense o punto que se está vendo (o centro da pantalla) no mesmo sitio da páxina.
    let anchor: { p: PageInfo; f: number } | null = null;
    if (container && pages.length) {
      const mid = container.scrollTop + container.clientHeight / 2;
      for (const p of pages) {
        if (topOf(p) <= mid) anchor = { p, f: p.h ? Math.min(1, (mid - topOf(p)) / p.h) : 0 };
        else break;
      }
    }
    curS = s;
    for (const p of pages) {
      p.task?.cancel();
      sizePage(p, s);
      p.wrap.querySelector<HTMLElement>(".textLayer")?.style.setProperty("--scale-factor", String(s));
      p.wrap.querySelector(".linkLayer")?.remove();
    }
    paint(get(pdfOverlay), pages);
    if (anchor && container) container.scrollTop = topOf(anchor.p) + anchor.f * anchor.p.h - container.clientHeight / 2;
    if (find && hits.length) void drawHits();
    clearTimeout(repaintTimer);
    repaintTimer = setTimeout(() => visible.forEach(enqueue), 150);
  }

  /** Textos editables: clic para escoller, arrastrar para mover, esquina para escalar e dobre clic para escribir. */
  function paintItems(it: NonNullable<PdfOverlay["items"]>, p: PageInfo, txt: (text: string, size: number, color: string, left: number, top: number, extra?: string, font?: FontSpec, lh?: number) => HTMLElement) {
    for (const b of it.list.filter((x) => x.page === p.n)) {
      const sel = it.selected === b.id;
      const editing = it.editing === b.id;
      const spec: FontSpec = { family: b.family, bold: b.bold, italic: b.italic };
      const el = txt(b.text || " ", b.size, b.color, p.w * (b.xPct / 100), p.h * (1 - b.yPct / 100), `z-index:3;transform-origin:0 0;transform:rotate(${-b.angle}deg);`, spec, 1.2);
      el.dataset.tid = String(b.id);
      el.style.pointerEvents = "auto";
      el.style.cursor = editing ? "text" : "move";
      el.style.touchAction = "none";
      el.style.padding = "2px 3px";
      el.style.margin = "-2px 0 0 -3px";
      el.style.outline = sel ? "1.5px solid #4aa3ff" : "1px dashed rgba(74,163,255,.55)";
      if (editing) {
        el.contentEditable = "plaintext-only";
        el.spellcheck = false;
        queueMicrotask(() => {
          el.focus();
          const r = document.createRange();
          r.selectNodeContents(el);
          const g = window.getSelection();
          g?.removeAllRanges();
          g?.addRange(r);
        });
        let bold = b.bold;
        let italic = b.italic;
        el.addEventListener("blur", () => it.onEdit(b.id, el.innerText.replace(/\n$/, ""), { bold, italic }));
        el.addEventListener("keydown", (e) => {
          e.stopPropagation();
          if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
            e.preventDefault();
            el.blur();
          } else if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === "b" || e.key.toLowerCase() === "i")) {
            // Negriña e cursiva do texto enteiro, na hora (gárdase ao saír da edición).
            e.preventDefault();
            if (e.key.toLowerCase() === "b") bold = !bold;
            else italic = !italic;
            el.style.fontWeight = bold ? "700" : "400";
            el.style.fontStyle = italic ? "italic" : "normal";
          }
        });
        el.addEventListener("pointerdown", (e) => e.stopPropagation());
        continue;
      }
      if (sel) {
        const h = document.createElement("div");
        h.title = tr("Arrastra para cambiar o tamaño");
        h.style.cssText = "position:absolute;right:-9px;bottom:-9px;width:14px;height:14px;background:#fff;border:2px solid #4aa3ff;border-radius:3px;cursor:nwse-resize;z-index:4;touch-action:none;";
        h.addEventListener("pointerdown", (ev) => {
          if (ev.button !== 0) return;
          ev.stopPropagation();
          ev.preventDefault();
          const w0 = Math.max(10, el.offsetWidth);
          const sx = ev.clientX;
          let size = b.size;
          const mv = (e2: PointerEvent) => {
            size = Math.max(4, Math.min(500, Math.round(b.size * ((w0 + (e2.clientX - sx)) / w0) * 10) / 10));
            el.style.fontSize = `${size * p.s}px`;
          };
          const end = () => {
            window.removeEventListener("pointermove", mv);
            window.removeEventListener("pointerup", end);
            window.removeEventListener("pointercancel", end);
            it.onResize(b.id, size);
          };
          window.addEventListener("pointermove", mv);
          window.addEventListener("pointerup", end);
          window.addEventListener("pointercancel", end);
        });
        el.appendChild(h);
        // Tirador de xiro: arriba do texto; Maiús axusta de 15° en 15°.
        const rot = document.createElement("div");
        rot.title = tr("Arrastra para xirar o texto");
        rot.style.cssText = "position:absolute;left:50%;top:-30px;width:14px;height:14px;margin-left:-7px;background:#4aa3ff;border:2px solid #fff;border-radius:50%;cursor:grab;z-index:4;touch-action:none;box-shadow:0 0 0 1px rgba(0,0,0,.4);";
        rot.addEventListener("pointerdown", (ev) => {
          if (ev.button !== 0) return;
          ev.stopPropagation();
          ev.preventDefault();
          const wr0 = p.wrap.getBoundingClientRect();
          const ox = wr0.left + p.w * (b.xPct / 100);
          const oy = wr0.top + p.h * (1 - b.yPct / 100);
          const a0 = Math.atan2(ev.clientY - oy, ev.clientX - ox);
          let angle = b.angle;
          const mv = (e2: PointerEvent) => {
            let a = b.angle - ((Math.atan2(e2.clientY - oy, e2.clientX - ox) - a0) * 180) / Math.PI;
            if (e2.shiftKey) a = Math.round(a / 15) * 15;
            angle = Math.round((((a + 180) % 360) + 360) % 360 - 180);
            el.style.transform = `rotate(${-angle}deg)`;
          };
          const end = () => {
            window.removeEventListener("pointermove", mv);
            window.removeEventListener("pointerup", end);
            window.removeEventListener("pointercancel", end);
            it.onRotate(b.id, angle);
          };
          window.addEventListener("pointermove", mv);
          window.addEventListener("pointerup", end);
          window.addEventListener("pointercancel", end);
        });
        el.appendChild(rot);
      }
      el.addEventListener("dblclick", (ev) => {
        ev.stopPropagation();
        it.onEditing(b.id);
      });
      el.addEventListener("pointerdown", (ev) => {
        if (ev.button !== 0 || ev.target !== el) return;
        ev.stopPropagation();
        const r = p.wrap.getBoundingClientRect();
        const sx = ev.clientX;
        const sy = ev.clientY;
        const l0 = parseFloat(el.style.left);
        const t0 = parseFloat(el.style.top);
        let nx = b.xPct;
        let ny = b.yPct;
        let moved = false;
        const mv = (e2: PointerEvent) => {
          const dx = e2.clientX - sx;
          const dy = e2.clientY - sy;
          if (!moved && Math.hypot(dx, dy) < 3) return;
          moved = true;
          el.style.left = `${l0 + dx}px`;
          el.style.top = `${t0 + dy}px`;
          nx = Math.max(0, Math.min(100, b.xPct + (dx / r.width) * 100));
          ny = Math.max(0, Math.min(100, b.yPct - (dy / r.height) * 100));
        };
        const end = () => {
          window.removeEventListener("pointermove", mv);
          window.removeEventListener("pointerup", end);
          window.removeEventListener("pointercancel", end);
          if (moved) it.onMove(b.id, Math.round(nx * 10) / 10, Math.round(ny * 10) / 10);
          if (it.selected !== b.id) it.onSelect(b.id);
        };
        window.addEventListener("pointermove", mv);
        window.addEventListener("pointerup", end);
        window.addEventListener("pointercancel", end);
      });
    }
  }

  /** Move unha zona a tapar (arrastrándoa) ou cambia o seu tamaño (tirando dunha esquina). */
  function editRedact(ev: PointerEvent, el: HTMLElement, b: RedactBox, mode: "move" | "nw" | "ne" | "sw" | "se", rd: NonNullable<PdfOverlay["redact"]>, p: PageInfo) {
    if (ev.button !== 0) return;
    ev.preventDefault();
    ev.stopPropagation();
    const r = p.wrap.getBoundingClientRect();
    const start = { x: (b.x / 100) * r.width, y: (b.y / 100) * r.height, w: (b.w / 100) * r.width, h: (b.h / 100) * r.height };
    const x0 = ev.clientX;
    const y0 = ev.clientY;
    const MIN = 8;
    let cur = { ...start };
    const mv = (e: PointerEvent) => {
      const dx = e.clientX - x0;
      const dy = e.clientY - y0;
      let { x, y, w, h } = start;
      if (mode === "move") {
        x = Math.max(0, Math.min(r.width - w, x + dx));
        y = Math.max(0, Math.min(r.height - h, y + dy));
      } else {
        if (mode[1] === "w") {
          const nx = Math.max(0, Math.min(x + w - MIN, x + dx));
          w += x - nx;
          x = nx;
        } else w = Math.max(MIN, Math.min(r.width - x, w + dx));
        if (mode[0] === "n") {
          const ny = Math.max(0, Math.min(y + h - MIN, y + dy));
          h += y - ny;
          y = ny;
        } else h = Math.max(MIN, Math.min(r.height - y, h + dy));
      }
      cur = { x, y, w, h };
      el.style.left = `${(x / r.width) * 100}%`;
      el.style.top = `${(y / r.height) * 100}%`;
      el.style.width = `${(w / r.width) * 100}%`;
      el.style.height = `${(h / r.height) * 100}%`;
    };
    const end = () => {
      window.removeEventListener("pointermove", mv);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      if (cur.x !== start.x || cur.y !== start.y || cur.w !== start.w || cur.h !== start.h) rd.onChange(b.id, { x: (cur.x / r.width) * 100, y: (cur.y / r.height) * 100, w: (cur.w / r.width) * 100, h: (cur.h / r.height) * 100 });
      else rd.onSelect?.(b.id);
    };
    window.addEventListener("pointermove", mv);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  }

  /** Arrastrar sobre unha páxina debuxa unha zona a tapar (os cambios van en % da páxina). */
  function drawRedact(ev: PointerEvent, rd: NonNullable<PdfOverlay["redact"]>, p: PageInfo) {
    if (ev.button !== 0 || (ev.target as HTMLElement).closest(".ov")) return;
    ev.preventDefault();
    const r = p.wrap.getBoundingClientRect();
    const x0 = ev.clientX - r.left;
    const y0 = ev.clientY - r.top;
    const el = document.createElement("div");
    el.className = "ov";
    el.style.cssText = "position:absolute;background:rgba(0,0,0,.45);outline:2px dashed #fff;pointer-events:none;";
    p.wrap.appendChild(el);
    const clamp = (v: number, max: number) => Math.max(0, Math.min(max, v));
    const box = (e: PointerEvent) => {
      const x1 = clamp(e.clientX - r.left, r.width);
      const y1 = clamp(e.clientY - r.top, r.height);
      return { l: Math.min(x0, x1), t: Math.min(y0, y1), w: Math.abs(x1 - x0), h: Math.abs(y1 - y0) };
    };
    const mv = (e: PointerEvent) => {
      const b = box(e);
      el.style.cssText += `left:${b.l}px;top:${b.t}px;width:${b.w}px;height:${b.h}px;`;
    };
    const end = (e: PointerEvent) => {
      window.removeEventListener("pointermove", mv);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      el.remove();
      const b = box(e);
      if (b.w >= 6 && b.h >= 6) rd.onAdd(p.n, (b.l / r.width) * 100, (b.t / r.height) * 100, (b.w / r.width) * 100, (b.h / r.height) * 100);
      else if (b.w < 4 && b.h < 4) rd.onPick?.(p.n, (x0 / r.width) * 100, (y0 / r.height) * 100);
    };
    window.addEventListener("pointermove", mv);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  }

  /** O texto novo dunha edición e o que desaparece do ficheiro, tal como quedará. */
  function paintEdit(ed: EditPreview, p: PageInfo, add: (e: Element) => void) {
    for (const [x, y, w, h] of ed.removed) {
      const c = document.createElement("div");
      c.style.cssText = `position:absolute;z-index:4;left:${x}%;top:${y}%;width:${w}%;height:${h}%;background:${ed.bg ?? "rgba(229,72,77,.22)"};pointer-events:none;`;
      add(c);
    }
    const NS = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", `0 0 ${p.ptW} ${p.ptH}`);
    svg.setAttribute("style", "position:absolute;z-index:6;left:0;top:0;width:100%;height:100%;overflow:visible;pointer-events:none;");
    ed.lines.forEach((line, i) => {
      const tx = document.createElementNS(NS, "text");
      tx.setAttribute("x", String((ed.x / 100) * p.ptW));
      tx.setAttribute("y", String((ed.baseline / 100) * p.ptH + i * ed.leading));
      tx.setAttribute("font-size", String(ed.size));
      tx.setAttribute("fill", ed.color);
      tx.setAttribute("text-anchor", ed.anchor);
      tx.setAttribute("style", `${ed.font}white-space:pre;`);
      tx.textContent = line;
      svg.appendChild(tx);
    });
    add(svg);
  }

  /** Debuxa os cambios pendentes por riba das páxinas (non toca o PDF). */
  function paint(ov: PdfOverlay | null, list: PageInfo[]) {
    for (const p of list) {
      p.wrap.querySelectorAll(".ov").forEach((e) => e.remove());
      p.wrap.classList.remove("sel", "dim");
      const tl = p.wrap.querySelector<HTMLElement>(".textLayer");
      const ll = p.wrap.querySelector<HTMLElement>(".linkLayer");
      if (ll) ll.style.display = ov?.rotate && ov.rotate.degrees % 360 !== 0 && (ov.rotate.page === null || ov.rotate.page === p.n) ? "none" : "";
      if (tl) tl.style.display = ov?.rotate && ov.rotate.degrees % 360 !== 0 && (ov.rotate.page === null || ov.rotate.page === p.n) ? "none" : "";
      p.canvas.style.transform = "";
      p.canvas.style.position = "";
      p.wrap.style.width = `${p.w}px`;
      p.wrap.style.height = `${p.h}px`;
      p.wrap.onpointerdown = null;
      if (!ov) continue;

      if (ov.select && ov.select.length) p.wrap.classList.add(ov.select.includes(p.n) ? "sel" : "dim");

      if (ov.rotate && (ov.rotate.page === null || ov.rotate.page === p.n) && ov.rotate.degrees % 360 !== 0) {
        const d = ov.rotate.degrees;
        const swap = d % 180 !== 0;
        p.wrap.style.width = `${swap ? p.h : p.w}px`;
        p.wrap.style.height = `${swap ? p.w : p.h}px`;
        p.canvas.style.position = "absolute";
        p.canvas.style.left = "50%";
        p.canvas.style.top = "50%";
        p.canvas.style.transform = `translate(-50%, -50%) rotate(${d}deg)`;
        // O recorte tamén se ve (xira coa páxina): as sombras van nun cadro do tamaño orixinal que se xira igual.
        if (ov.crop) {
          const { l, b, r, t } = ov.crop;
          const box = document.createElement("div");
          box.className = "ov";
          box.style.cssText = `position:absolute;left:50%;top:50%;width:${p.w}px;height:${p.h}px;transform:translate(-50%,-50%) rotate(${d}deg);pointer-events:none`;
          const shade = (css: string) => {
            const e = document.createElement("div");
            e.style.cssText = `position:absolute;background:rgba(10,10,14,.62);${css}`;
            box.appendChild(e);
          };
          if (l > 0) shade(`left:0;top:0;bottom:0;width:${l * p.s}px`);
          if (r > 0) shade(`right:0;top:0;bottom:0;width:${r * p.s}px`);
          if (t > 0) shade(`left:${l * p.s}px;right:${r * p.s}px;top:0;height:${t * p.s}px`);
          if (b > 0) shade(`left:${l * p.s}px;right:${r * p.s}px;bottom:0;height:${b * p.s}px`);
          p.wrap.appendChild(box);
        }
        continue;
      }

      const add = (el: Element) => {
        el.classList.add("ov");
        p.wrap.appendChild(el);
      };
      const txt = (text: string, size: number, color: string, left: number, top: number, extra = "", font?: FontSpec, lh = 1) => {
        const e = document.createElement("div");
        e.textContent = text;
        e.style.cssText = `position:absolute;left:${left}px;top:${top}px;font-size:${size * p.s}px;${fontCss(font)}color:${color};white-space:pre;line-height:${lh};pointer-events:none;${extra}`;
        add(e);
        return e;
      };
      p.wrap.style.cursor = ov.items || ov.redact ? "crosshair" : "";
      p.wrap.onpointerdown = ov.redact ? (ev: PointerEvent) => drawRedact(ev, ov.redact!, p) : null;
      p.wrap.onclick = ov.items
        ? (ev: MouseEvent) => {
            // Un clic sobre unha zona baleira coloca un texto novo; sobre un texto xa o trata el.
            if ((ev.target as HTMLElement).closest(".ov")) return;
            if (ov.items!.editing !== null) return ov.items!.onEditing(null);
            const r = p.wrap.getBoundingClientRect();
            const x = ((ev.clientX - r.left) / r.width) * 100;
            const y = 100 - ((ev.clientY - r.top) / r.height) * 100;
            ov.items!.onPlace(p.n, Math.round(x * 10) / 10, Math.round(y * 10) / 10);
          }
        : null;
      const inPages = (l: number[] | null) => !l || l.includes(p.n);

      if (ov.crop) {
        const { l, b, r, t } = ov.crop;
        const mk = (css: string) => {
          const e = document.createElement("div");
          e.style.cssText = `position:absolute;background:rgba(10,10,14,.62);pointer-events:none;${css}`;
          add(e);
        };
        if (l > 0) mk(`left:0;top:0;bottom:0;width:${l * p.s}px`);
        if (r > 0) mk(`right:0;top:0;bottom:0;width:${r * p.s}px`);
        if (t > 0) mk(`left:${l * p.s}px;right:${r * p.s}px;top:0;height:${t * p.s}px`);
        if (b > 0) mk(`left:${l * p.s}px;right:${r * p.s}px;bottom:0;height:${b * p.s}px`);
      }
      if (ov.text && inPages(ov.text.pages)) {
        const o = ov.text;
        txt(o.text, o.size, o.color, p.w * (o.xPct / 100), p.h * (1 - o.yPct / 100), `opacity:${o.opacity};transform:translate(-50%,-50%) rotate(${-o.angle}deg);`, o.font);
      }
      if (ov.items) paintItems(ov.items, p, txt);
      if (ov.redact) {
        for (const b of ov.redact.boxes) {
          if (b.page !== p.n) continue;
          const e = document.createElement("div");
          const ed = b.edit;
          const on = ov.redact.selected === b.id;
          if (ed) paintEdit(ed, p, add);
          // z-index por riba da capa de texto e das ligazóns, para poder collelas.
          e.style.cssText = ed
            ? `position:absolute;z-index:5;left:${b.x}%;top:${b.y}%;width:${b.w}%;height:${b.h}%;background:${ed.bg ?? "transparent"};outline:${on ? "2px solid #3b82f6" : "1px dashed #3b82f6"};cursor:move;touch-action:none;`
            : `position:absolute;z-index:5;left:${b.x}%;top:${b.y}%;width:${b.w}%;height:${b.h}%;background:rgba(0,0,0,.85);outline:1px solid #e5484d;cursor:move;touch-action:none;`;
          e.onpointerdown = (ev) => editRedact(ev, e, b, "move", ov.redact!, p);
          const x = document.createElement("button");
          x.textContent = "×";
          x.title = $t("Quitar esta zona");
          x.setAttribute("aria-label", $t("Quitar esta zona"));
          x.style.cssText = "position:absolute;right:-1px;top:-1px;transform:translateY(-100%);width:20px;height:20px;padding:0;line-height:18px;border:none;border-radius:4px 4px 0 0;background:#e5484d;color:#fff;font-size:15px;cursor:pointer;";
          x.onpointerdown = (ev) => ev.stopPropagation();
          x.onclick = (ev) => {
            ev.stopPropagation();
            ov.redact!.onRemove(b.id);
          };
          e.appendChild(x);
          for (const c of ["nw", "ne", "sw", "se"] as const) {
            const h = document.createElement("div");
            h.style.cssText = `position:absolute;${c[0] === "n" ? "top" : "bottom"}:-5px;${c[1] === "w" ? "left" : "right"}:-5px;width:10px;height:10px;background:#fff;border:1px solid #e5484d;border-radius:2px;cursor:${c === "nw" || c === "se" ? "nwse-resize" : "nesw-resize"};`;
            h.onpointerdown = (ev) => editRedact(ev, e, b, c, ov.redact!, p);
            e.appendChild(h);
          }
          add(e);
        }
      }
      if (ov.numbers && inPages(ov.numbers.pages ?? null)) {
        const o = ov.numbers;
        const label = o.format.replace("{n}", String(o.start + p.n - 1)).replace("{total}", String(o.start + list.length - 1));
        const left = o.position[1] === "l" ? o.margin * p.s : o.position[1] === "r" ? p.w - o.margin * p.s : p.w / 2;
        const top = o.position[0] === "t" ? o.margin * p.s : p.h - o.margin * p.s;
        const tx = o.position[1] === "l" ? "0" : o.position[1] === "r" ? "-100%" : "-50%";
        txt(label, o.size, o.color, left, top, `transform:translate(${tx},${o.position[0] === "t" ? "0" : "-100%"});`, o.font);
      }
      if (ov.image && inPages(ov.image.pages)) {
        const o = ov.image;
        const img = document.createElement("img");
        img.src = o.url;
        img.style.cssText = `position:absolute;left:${p.w * (o.xPct / 100)}px;top:${p.h * (1 - o.yPct / 100)}px;width:${p.w * (o.widthPct / 100)}px;transform:translate(-50%,-50%);opacity:${o.opacity};pointer-events:none;`;
        add(img);
      }
    }
  }

  onDestroy(() => {
    token++;
    buildToken++;
    clearTimeout(repaintTimer);
    for (const p of pages) p.task?.cancel();
    io?.disconnect();
    if (doc) viewState.set(file.path, { page: current, scale, fit: fitMode });
  });
</script>

<svelte:window on:keydown={key} />

<div class="wrap">
  {#if find}
    <FindBar bind:query count={hits.length} current={cur} busy={searching} on:next={() => step(1)} on:prev={() => step(-1)} on:close={() => ((find = false), (query = ""))} />
  {/if}
  {#if encrypted}
    <p class="muted msg">{$t("Este PDF ten contrasinal. Desbloquéao na pestana Seguridade para velo.")}</p>
  {:else if error}
    <div class="msg">
      <p class="muted">{$t("Non se puido abrir o PDF: {error}", { error })}</p>
      <button class="btn" on:click={() => open(file.path)}>{$t("Tentar de novo")}</button>
    </div>
  {:else}
    <div class="pages scrollbar-thin" class:fitting={fitMode !== "none"} bind:this={container} use:pinchZoom on:scroll={onScroll}></div>
  {/if}
  <div class="bar" class:compact bind:clientWidth={barW}>
    <button class="btn" class:on={fitMode === "width"} on:click={() => setFit("width")} title={$t("Axustar ao ancho (0)")}>{$t("Ancho")}</button>
    <button class="btn" class:on={fitMode === "page"} on:click={() => setFit("page")} title={$t("Páxina enteira (9)")}>{compact ? $t("Páxina") : $t("Páxina enteira")}</button>
    <button class="btn" class:on={fitMode === "none" && Math.round(scale) === 100} on:click={() => ((fitMode = "none"), (scale = 100))}>100%</button>
    {#if !tiny}
      <ZoomRuler value={scale} min={ZMIN} max={ZMAX} ticks={[25, 50, 100, 200, 400]} labeled={[25, 50, 100, 200, 400]} label={$t("Ampliación")} onChange={(z) => ((fitMode = "none"), (scale = Math.max(ZMIN, Math.min(ZMAX, Math.round(z)))))} />
      <span class="muted pct">{Math.round(scale)} %</span>
    {/if}
    {#if doc}
      <span class="pag pgbox">
        <button class="btn ghost icon" on:click={() => goto(current - 1)} disabled={current <= 1} aria-label={$t("Páxina anterior")} title={$t("Páxina anterior")}><Icon name="back" size={14} /></button>
        <input type="number" min="1" max={doc.numPages} value={current} on:change={(e) => goto(Number(e.currentTarget.value))} aria-label={$t("Páxina")} />
        <span class="muted">/ {doc.numPages}</span>
        <button class="btn ghost icon" on:click={() => goto(current + 1)} disabled={current >= doc.numPages} aria-label={$t("Páxina seguinte")} title={$t("Páxina seguinte")}><Icon name="arrow-right" size={14} /></button>
      </span>
    {/if}
  </div>
</div>

<style>
  .wrap { position: relative; display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .pages.fitting { overflow-x: hidden; }
  .pages {
    scrollbar-gutter: stable;
    flex: 1; min-height: 0; overflow: auto;
    display: flex; flex-direction: column; align-items: flex-start; gap: 12px;
    padding: 16px; background: var(--viewer-bg);
  }
  .pages :global(.pg) { position: relative; flex-shrink: 0; margin-inline: auto; background: #fff; overflow: hidden; transition: opacity 0.12s ease; }
  .pages :global(.pg.sel) { outline: 3px solid var(--accent); outline-offset: 0; }
  .pages :global(.pg.dim) { opacity: 0.35; }
  .pages :global(canvas) { display: block; background: #fff; }
  .pct { min-width: 3.2rem; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .bar { display: flex; flex-wrap: nowrap; align-items: center; gap: 0.5rem; overflow: hidden; padding: 0.5rem 0.9rem 0.5rem max(0.9rem, var(--dock-gap, 0px)); border-top: 1px solid var(--border); font-size: var(--fs-md); }
  .bar > * { flex: none; white-space: nowrap; }
  .bar.compact :global(.zr) { width: 150px; }
  .pag { margin-left: auto; flex-shrink: 0; }
  .pgbox { display: flex; align-items: center; gap: 0.35rem; white-space: nowrap; }
  .pgbox input { width: 3.4rem; height: 26px; text-align: center; background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: 5px; font: inherit; font-size: var(--fs-sm); }
  .pgbox input:focus { outline: none; border-color: var(--accent); }
  .pages :global(.hl) { position: absolute; background: color-mix(in srgb, #ffd54a 55%, transparent); mix-blend-mode: multiply; pointer-events: none; border-radius: 2px; }
  .pages :global(.hl.cur) { background: color-mix(in srgb, #ff9f1a 70%, transparent); outline: 2px solid #ff9f1a; }
  .msg { padding: 2rem; }
  .btn.on { border-color: var(--accent-conversor); color: var(--accent-conversor); }
  .pages :global(.textLayer) { user-select: text; z-index: 1; }
  .pages :global(.linkLayer a) { position: absolute; display: block; z-index: 2; cursor: pointer; border-radius: 2px; }
  .pages :global(.linkLayer a:hover) { background: color-mix(in srgb, var(--accent) 18%, transparent); outline: 1px solid color-mix(in srgb, var(--accent) 60%, transparent); }
  .pages :global(.textLayer *) { user-select: text; }
  .pages :global(.textLayer ::selection) { background: color-mix(in srgb, var(--accent) 35%, transparent); }
  .pages :global(.hl) { z-index: 0; }
</style>
