<script lang="ts">
  import { onMount, onDestroy, tick } from "svelte";
  import { viewUrl, imageEdit, imageCrop, imageCropAspect, imageCropEnabled, imageSlice, imageUrl, imageNatural, type FileEntry } from "../../files";
  import * as engine from "../../engine";
  import { t } from "../../i18n";
  import AnnotLayer from "../ui/AnnotLayer.svelte";
  import OcrLayer from "../ui/OcrLayer.svelte";
  import ZoomRuler from "../ui/ZoomRuler.svelte";
  import { backdrop, cutoutView } from "../../transparency";
  import InfoTip from "../ui/InfoTip.svelte";
  import { ocrActive, ocrShown } from "../../ocr";
  import { annoActive } from "../../annot";
  import { actionFor } from "../../keymap";

  export let file: FileEntry;

  let url = "";
  let failed = false;
  let zoom = 100;
  let fit = true;
  let stage: HTMLDivElement;
  let viewEl: HTMLDivElement | undefined;
  let imgEl: HTMLImageElement | null = null;
  let box = { l: 0, t: 0, w: 0, h: 0 };
  let natural = { w: 0, h: 0 };
  let sw = 0;
  let sh = 0;
  // Barra de abaixo: con pouco ancho os botóns pasan a ser só icona e despois agóchase o que sobra.
  let barW = 9999;
  $: tiny = barW < 560;

  // Só cando cambia a ruta, non cada vez que chegan datos novos do ficheiro (tamaño, dimensións…).
  $: filePath = file.path;
  $: load(filePath);
  $: imageUrl.set(url);
  $: e = $imageEdit;

  // ---- tamaño que se ve: a imaxe xa xirada ou volta (o recorte e os debuxos van sobre o que se ve)
  $: rot = (((e?.rotate ?? 0) % 360) + 360) % 360;
  $: swap = rot % 180 !== 0;
  $: nw = natural.w || file.width || 0;
  $: nh = natural.h || file.height || 0;
  $: TW = swap ? nh : nw;
  $: TH = swap ? nw : nh;
  const PAD = 26; // marxe arredor da imaxe: os tiradores do recorte non quedan baixo as frechas dos paneis
  $: fitScale = TW && TH && sw && sh ? Math.min(1, (sw - PAD * 2) / TW, (sh - PAD * 2) / TH) : 1;
  $: eff = fit ? fitScale : zoom / 100;
  $: vw = TW * eff;
  $: vh = TH * eff;
  $: sc = eff;
  $: shown = Math.round(eff * 100);
  // `clip-path` recorta o desenfoque aos límites da imaxe (sen el, o borrón sae cara a fóra).
  // Píxeles nítidos (pixel art): ao ampliar, cada píxel vese como un cadrado en vez de difuminarse. Lémbrase entre sesións.
  const PIXELS_KEY = "arquivos-do-trasno.visor-pixeles";
  let pixels = (() => {
    try {
      return localStorage.getItem(PIXELS_KEY) === "1";
    } catch {
      return false;
    }
  })();
  function togglePixels() {
    pixels = !pixels;
    try {
      localStorage.setItem(PIXELS_KEY, pixels ? "1" : "0");
    } catch {
      // ignorar
    }
  }
  // Comparar: o orixinal á esquerda e o resultado (Restaurar, Comprimir, Quitar fondo) á dereita, cun divisor que se arrastra.
  // Só sen xiros nin espellos: coa imaxe virada o corte non caería onde se ve.
  let compare = false;
  let split = 50;
  let dragSplit = false;
  $: comparing = compare && !!$cutoutView && !!nw && rot % 360 === 0 && !e?.flipH && !e?.flipV;
  function splitDown(ev: PointerEvent) {
    ev.stopPropagation();
    try {
      (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
    } catch {
      // sen captura: segue mentres o rato estea enriba
    }
    dragSplit = true;
    splitMove(ev);
  }
  function splitMove(ev: PointerEvent) {
    if (!dragSplit || !viewEl) return;
    const r = viewEl.getBoundingClientRect();
    if (r.width) split = Math.max(0, Math.min(100, ((ev.clientX - r.left) / r.width) * 100));
  }
  function splitKey(ev: KeyboardEvent) {
    const d = ev.shiftKey ? 10 : 2;
    if (ev.key === "ArrowLeft") split = Math.max(0, split - d);
    else if (ev.key === "ArrowRight") split = Math.min(100, split + d);
    else if (ev.key === "Home") split = 0;
    else if (ev.key === "End") split = 100;
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  }
  $: crisp = pixels && eff > 1 ? "image-rendering:pixelated;" : "";
  $: filt = e ? `filter: brightness(${1 + e.brightness / 100}) contrast(${1 + e.contrast / 100}) grayscale(${e.grayscale ? 1 : 0}) invert(${e.invert ? 1 : 0}) blur(${e.blur}px); clip-path: inset(0);` : "";
  $: imgStyle = `${crisp}width:${nw * eff}px;height:${nh * eff}px;transform:translate(-50%,-50%) scale(${e?.flipH ? -1 : 1}, ${e?.flipV ? -1 : 1}) rotate(${rot}deg);${filt}`;

  let triedPreview = false;
  let converted = false; // o que se ve é un PNG temporal que fixo o trasno, non o ficheiro orixinal

  // O texto lido (pestana «Recoñecer texto») debúxase enriba da imaxe e pódese seleccionar.
  $: ocrOn = $ocrActive && !!$ocrShown;

  async function load(path: string) {
    failed = false;
    triedPreview = false;
    converted = false;
    fit = true;
    zoom = 100;
    natural = { w: 0, h: 0 };
    url = await viewUrl(path);
  }

  // O navegador non le TIFF, TGA, QOI, PPM...: o trasno fai un PNG temporal para velo.
  async function onError() {
    if (triedPreview) {
      failed = true;
      return;
    }
    triedPreview = true;
    try {
      url = await viewUrl(await engine.makePreview(file.path));
      converted = true;
    } catch {
      failed = true;
    }
  }

  const MIN = 8;

  function measure() {
    if (!viewEl || !stage) return;
    const r = viewEl.getBoundingClientRect();
    const s = stage.getBoundingClientRect();
    box = { l: r.left - s.left + stage.scrollLeft, t: r.top - s.top + stage.scrollTop, w: r.width, h: r.height };
  }
  function loaded() {
    if (imgEl) {
      natural = { w: imgEl.naturalWidth, h: imgEl.naturalHeight };
      imageNatural.set(natural);
    }
    tick().then(measure);
  }
  $: if (viewEl && (vw || vh || url || sw || sh)) tick().then(measure);

  /** Segue o tamaño do visor (para axustar a imaxe) sen depender do CSS. */
  function track(node: HTMLElement) {
    const ro = new ResizeObserver(() => {
      sw = node.clientWidth;
      sh = node.clientHeight;
      measure();
    });
    ro.observe(node);
    return { destroy: () => ro.disconnect() };
  }

  const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
  const ZMIN = 5;
  const ZMAX = 800;

  // ---- zoom co rato (centrado no punteiro) e mover coa roda ou o botón central
  async function zoomAt(nz: number, px: number, py: number) {
    if (!viewEl) return;
    measure();
    const fx = box.w ? clamp((px + stage.scrollLeft - box.l) / box.w, 0, 1) : 0.5;
    const fy = box.h ? clamp((py + stage.scrollTop - box.t) / box.h, 0, 1) : 0.5;
    fit = false;
    zoom = clamp(Math.round(nz), ZMIN, ZMAX);
    await tick();
    measure();
    stage.scrollLeft = box.l + fx * box.w - px;
    stage.scrollTop = box.t + fy * box.h - py;
  }
  // Rato ou touchpad? A roda dá sempre pasos idénticos de 100 ou 120 (ou liñas enteiras); os dedos dan unha chea de valores
  // distintos en poucos milisegundos e a miúdo con compoñente lateral. A decisión mantense durante todo o xesto (ata un
  // silencio de 180 ms), así un xesto de touchpad non se parte entre desprazar e facer zoom.
  let burst = { t: 0, pad: false, mags: new Set<number>() };
  function isPad(ev: WheelEvent): boolean {
    if (ev.deltaMode !== 0) return false; // por liñas ou páxinas: só a roda
    if (ev.timeStamp - burst.t > 180) burst = { t: ev.timeStamp, pad: false, mags: new Set() };
    burst.t = ev.timeStamp;
    const dy = Math.abs(ev.deltaY);
    burst.mags.add(Math.round(dy));
    const notch = ev.deltaX === 0 && dy >= 100 && (dy % 100 === 0 || dy % 120 === 0);
    if (!notch && (ev.deltaX !== 0 || dy < 100 || !Number.isInteger(ev.deltaY) || burst.mags.size >= 3)) burst.pad = true;
    return burst.pad;
  }
  function wheel(ev: WheelEvent) {
    if (!viewEl || failed) return;
    ev.preventDefault();
    const r = stage.getBoundingClientRect();
    const px = ev.clientX - r.left;
    const py = ev.clientY - r.top;
    if (ev.ctrlKey) {
      // Pinza do touchpad (e Ctrl + roda): zoom suave, centrado no punteiro.
      zoomAt(eff * 100 * Math.exp(-ev.deltaY * (ev.deltaMode === 0 ? 0.01 : 0.33)), px, py);
    } else if (isPad(ev)) {
      // Dous dedos no touchpad: desprazar a imaxe.
      stage.scrollLeft += ev.deltaX;
      stage.scrollTop += ev.deltaY;
    } else {
      zoomAt(eff * 100 * (ev.deltaY < 0 ? 1.15 : 1 / 1.15), px, py);
    }
  }

  type Drag = { handle: string; sx: number; sy: number; c: { x: number; y: number; w: number; h: number } };
  let drag: Drag | null = null;
  let panning: { x: number; y: number; sl: number; st: number } | null = null;
  let creating: { x: number; y: number } | null = null;

  /** Punto do ratón en píxeles da imaxe que se ve. */
  const toImg = (ev: PointerEvent) => {
    const s = stage.getBoundingClientRect();
    return { x: clamp((ev.clientX - s.left + stage.scrollLeft - box.l) / sc, 0, TW), y: clamp((ev.clientY - s.top + stage.scrollTop - box.t) / sc, 0, TH) };
  };

  function stageDown(ev: PointerEvent) {
    if (failed || !viewEl) return;
    if ((ev.target as HTMLElement).closest(".ocr span")) return; // sobre o texto lido, arrastrar selecciona
    const middle = ev.button === 1;
    if (!middle && ev.button !== 0) return;
    if (ev.button === 0 && $annoActive) return; // o debuxo ten a súa propia capa
    if (ev.button === 0 && $imageCropEnabled && !ocrOn) {
      // arrastrar sobre a imaxe debuxa un recorte novo
      const p = toImg(ev);
      creating = p;
      imageCrop.set({ x: Math.round(p.x), y: Math.round(p.y), w: 1, h: 1 });
      stage.setPointerCapture(ev.pointerId);
      ev.preventDefault();
      return;
    }
    panning = { x: ev.clientX, y: ev.clientY, sl: stage.scrollLeft, st: stage.scrollTop };
    stage.setPointerCapture(ev.pointerId);
    ev.preventDefault();
  }
  function stageMove(ev: PointerEvent) {
    if (creating) {
      const p = toImg(ev);
      let l = Math.min(creating.x, p.x);
      let t = Math.min(creating.y, p.y);
      let w = Math.abs(p.x - creating.x);
      let h = Math.abs(p.y - creating.y);
      const ar = $imageCropAspect;
      if (ar) {
        h = w / ar;
        if (p.y < creating.y) t = creating.y - h;
        if (t < 0) {
          t = 0;
          h = creating.y;
          w = h * ar;
          if (p.x < creating.x) l = creating.x - w;
        }
        if (t + h > TH) {
          h = TH - t;
          w = h * ar;
          if (p.x < creating.x) l = creating.x - w;
        }
      }
      imageCrop.set({ x: Math.round(l), y: Math.round(t), w: Math.max(1, Math.round(w)), h: Math.max(1, Math.round(h)) });
      return;
    }
    if (panning) {
      stage.scrollLeft = panning.sl - (ev.clientX - panning.x);
      stage.scrollTop = panning.st - (ev.clientY - panning.y);
    }
  }
  function stageUp() {
    if (creating) {
      creating = null;
      // un simple clic non crea un recorte: se quedou diminuto, descártase
      const c = $imageCrop;
      if (c && (c.w < MIN || c.h < MIN)) imageCrop.set(null);
    }
    panning = null;
  }

  function down(ev: PointerEvent, handle: string) {
    if (ev.button !== 0 || !$imageCrop) return;
    drag = { handle, sx: ev.clientX, sy: ev.clientY, c: { ...$imageCrop } };
    (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
    ev.stopPropagation();
  }

  function moveEv(ev: PointerEvent) {
    if (!drag) return;
    const dx = (ev.clientX - drag.sx) / sc;
    const dy = (ev.clientY - drag.sy) / sc;
    const { c, handle } = drag;
    const w = TW;
    const h = TH;
    if (handle === "move") {
      imageCrop.set({ ...c, x: Math.round(clamp(c.x + dx, 0, w - c.w)), y: Math.round(clamp(c.y + dy, 0, h - c.h)) });
      return;
    }
    let l = c.x;
    let t = c.y;
    let r = c.x + c.w;
    let b = c.y + c.h;
    if (handle.includes("l")) l = clamp(c.x + dx, 0, r - MIN);
    if (handle.includes("r")) r = clamp(c.x + c.w + dx, l + MIN, w);
    if (handle.includes("t")) t = clamp(c.y + dy, 0, b - MIN);
    if (handle.includes("b")) b = clamp(c.y + c.h + dy, t + MIN, h);
    const ar = $imageCropAspect;
    if (ar && handle.length === 2) {
      let nw2 = r - l;
      let nh2 = nw2 / ar;
      if (handle.includes("t")) t = b - nh2;
      else b = t + nh2;
      if (t < 0) {
        t = 0;
        nh2 = b - t;
        nw2 = nh2 * ar;
        if (handle.includes("l")) l = r - nw2;
        else r = l + nw2;
      }
      if (b > h) {
        b = h;
        nh2 = b - t;
        nw2 = nh2 * ar;
        if (handle.includes("l")) l = r - nw2;
        else r = l + nw2;
      }
    }
    imageCrop.set({ x: Math.round(l), y: Math.round(t), w: Math.max(MIN, Math.round(r - l)), h: Math.max(MIN, Math.round(b - t)) });
  }

  const up = () => (drag = null);

  // Teclado (configurable en Axustes → Atallos).
  function key(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input, select, textarea, [contenteditable]")) return;
    const id = actionFor(e, "image");
    const r = stage?.getBoundingClientRect();
    const cx = (r?.width ?? 0) / 2;
    const cy = (r?.height ?? 0) / 2;
    if (id === "i.zoomIn") zoomAt(eff * 125, cx, cy);
    else if (id === "i.zoomOut") zoomAt(eff * 80, cx, cy);
    else if (id === "i.fit") fit = true;
    else if (id === "i.actual") zoomAt(100, cx, cy);
    else return;
    e.preventDefault();
  }
  const toggleFit = (ev?: MouseEvent) => {
    if ((ev?.target as HTMLElement | undefined)?.closest?.(".ocr span")) return;
    if (!viewEl || $imageCropEnabled || $annoActive) return;
    if (fit) {
      const r = stage.getBoundingClientRect();
      zoomAt(100, r.width / 2, r.height / 2);
    } else fit = true;
  };

  const HANDLES = ["tl", "t", "tr", "r", "br", "b", "bl", "l"];
  const pos = (h: string) => `left:${h.includes("l") ? 0 : h.includes("r") ? 100 : 50}%;top:${h.includes("t") ? 0 : h.includes("b") ? 100 : 50}%;cursor:${{ tl: "nwse", br: "nwse", tr: "nesw", bl: "nesw", t: "ns", b: "ns", l: "ew", r: "ew" }[h]}-resize`;
</script>

<svelte:window on:keydown={key} />

<div class="wrap">
  <div class="holder">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="stage scrollbar-thin"
      class:pan={!$imageCropEnabled && !$annoActive && !!viewEl}
      class:panning={!!panning}
      class:aim={$imageCropEnabled && !ocrOn}
      bind:this={stage}
      use:track
      on:wheel={wheel}
      on:pointerdown={stageDown}
      on:pointermove={stageMove}
      on:pointerup={stageUp}
      on:pointercancel={stageUp}
      on:dblclick={toggleFit}
      on:auxclick|preventDefault
    >
      {#if failed}
        <div class="msg">
          <p class="muted">{$t("Non se puido preparar unha vista previa de {ext}.", { ext: file.ext.toUpperCase() })}</p>
          <button class="btn" on:click={() => load(file.path)}>{$t("Tentar de novo")}</button>
        </div>
      {:else if url}
        <div class="canvas">
          <div class="view" bind:this={viewEl} style={(nw ? `width:${vw}px;height:${vh}px` : "width:1px;height:1px") + ($backdrop ? `;background:${$backdrop}` : "")}>
            <img bind:this={imgEl} src={url} alt={file.name} style={nw ? imgStyle + ($cutoutView && !comparing ? ";opacity:0" : "") : "opacity:0"} on:error={onError} on:load={loaded} draggable="false" />
            {#if $cutoutView && nw}<img class="cut" src={$cutoutView} alt="" style={`${crisp}width:${nw * eff}px;height:${nh * eff}px;transform:translate(-50%,-50%) scale(${e?.flipH ? -1 : 1}, ${e?.flipV ? -1 : 1}) rotate(${rot}deg)${comparing ? `;clip-path:inset(0 0 0 ${split}%)` : ""}`} draggable="false" />{/if}
            {#if comparing}
              <span class="tag l">{$t("Orixinal")}</span>
              <span class="tag r">{$t("Resultado")}</span>
              <div
                class="split"
                style={`left:${split}%`}
                role="slider"
                tabindex="0"
                aria-label={$t("Comparar")}
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={Math.round(split)}
                on:pointerdown={splitDown}
                on:pointermove={splitMove}
                on:pointerup={() => (dragSplit = false)}
                on:pointercancel={() => (dragSplit = false)}
                on:keydown={splitKey}
              ><span class="grip"></span></div>
            {/if}
          </div>
        </div>
        {#if ocrOn && $ocrShown && box.w}
          <OcrLayer {box} {sc} result={$ocrShown} />
        {/if}
        {#if $annoActive && box.w && !ocrOn}
          <AnnotLayer {box} {sc} W={TW} H={TH} />
        {/if}
        {#if $imageCrop && box.w && !ocrOn}
          <div class="layer" style={`left:${box.l}px;top:${box.t}px;width:${box.w}px;height:${box.h}px`}>
            <div
              class="crop"
              style={`left:${$imageCrop.x * sc}px;top:${$imageCrop.y * sc}px;width:${$imageCrop.w * sc}px;height:${$imageCrop.h * sc}px`}
              on:pointerdown={(ev) => down(ev, "move")}
              on:pointermove={moveEv}
              on:pointerup={up}
              role="presentation"
            >
              {#if $imageSlice}
                {#each Array.from({ length: $imageSlice.cols - 1 }, (_, i) => i + 1) as i}<span class="third vline" style={`left:${(i / $imageSlice.cols) * 100}%`}></span>{/each}
                {#each Array.from({ length: $imageSlice.rows - 1 }, (_, i) => i + 1) as i}<span class="third hline" style={`top:${(i / $imageSlice.rows) * 100}%`}></span>{/each}
                {#each Array.from({ length: $imageSlice.cols * $imageSlice.rows }, (_, i) => i) as i}
                  {@const c = $imageSlice.byColumns ? Math.floor(i / $imageSlice.rows) : i % $imageSlice.cols}
                  {@const r = $imageSlice.byColumns ? i % $imageSlice.rows : Math.floor(i / $imageSlice.cols)}
                  <span class="part" style={`left:${(c / $imageSlice.cols) * 100}%;top:${(r / $imageSlice.rows) * 100}%;width:${100 / $imageSlice.cols}%;height:${100 / $imageSlice.rows}%`}><b>{i + 1}</b></span>
                {/each}
              {:else}
                <span class="third v1"></span><span class="third v2"></span><span class="third h1"></span><span class="third h2"></span>
              {/if}
              {#each $imageSlice && $imageCropAspect ? HANDLES.filter((h) => h.length === 2) : HANDLES as h}
                <span
                  class="handle"
                  style={pos(h)}
                  on:pointerdown={(ev) => down(ev, h)}
                  on:pointermove={moveEv}
                  on:pointerup={up}
                  role="presentation"
                ></span>
              {/each}
              <span class="size" class:inside={!!$imageSlice}>{$imageSlice ? `${$imageSlice.cols} × ${$imageSlice.rows} · ${Math.floor($imageCrop.w / $imageSlice.cols)} × ${Math.floor($imageCrop.h / $imageSlice.rows)}` : `${$imageCrop.w} × ${$imageCrop.h}`}</span>
            </div>
          </div>
        {/if}
      {/if}
    </div>
  </div>
  {#if converted}
    <p class="note" role="note">{$t("Vista previa convertida a PNG")}<InfoTip text={$t("O visor é o dun navegador e non le {ext}: móstrase unha copia en PNG só para velo. As ferramentas parten sempre do orixinal.", { ext: file.ext.toUpperCase() })} /></p>
  {/if}
  <div class="bar" class:tinybar={tiny} bind:clientWidth={barW}>
    <button class="btn" class:on={fit} on:click={() => (fit = true)}>{$t("Axustar")}</button>
    <button class="btn" class:on={!fit && zoom === 100} on:click={() => zoomAt(100, stage.clientWidth / 2, stage.clientHeight / 2)}>100%</button>
    <button class="btn" class:on={pixels} aria-pressed={pixels} title={$t("Cadrados nítidos ao ampliar")} on:click={togglePixels}>{$t("Píxeles")}</button>
    {#if $cutoutView}
      <button class="btn" class:on={compare} aria-pressed={compare} on:click={() => (compare = !compare)}>{$t("Comparar")}</button>
    {/if}
    {#if !tiny}
      <ZoomRuler value={shown} onChange={(z) => zoomAt(z, stage.clientWidth / 2, stage.clientHeight / 2)} label={$t("Ampliación")} />
      <span class="muted pct">{shown} %</span>
    {/if}
    <span class="grow"></span>
    {#if file.width && !tiny}<span class="muted dims">{file.width} × {file.height} px</span>{/if}
  </div>
</div>

<style>
  .wrap { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .holder { position: relative; flex: 1; min-height: 0; display: flex; }
  .stage {
    position: relative;
    flex: 1; min-height: 0; min-width: 0; overflow: auto;
    background: repeating-conic-gradient(var(--checker-a) 0% 25%, var(--checker-b) 0% 50%) 0 0 / 20px 20px;
    touch-action: none;
  }
  .canvas { box-sizing: border-box; display: flex; align-items: center; justify-content: center; padding: 26px; min-width: 100%; min-height: 100%; width: max-content; height: max-content; }
  .view { position: relative; flex: none; }
  .cut { pointer-events: none; }
  .split { position: absolute; top: 0; bottom: 0; width: 24px; margin-left: -12px; display: flex; justify-content: center; cursor: ew-resize; touch-action: none; z-index: 3; }
  .split::before { content: ""; width: 2px; background: var(--accent); box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45); }
  .split:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .grip { position: absolute; top: 50%; width: 18px; height: 38px; margin-top: -19px; border-radius: var(--radius-sm); background: var(--accent); box-shadow: 0 0 0 1px rgb(0 0 0 / 0.45); }
  .tag { position: absolute; top: 6px; z-index: 3; padding: 2px 6px; border-radius: 3px; background: rgb(0 0 0 / 0.65); color: #fff; font-size: var(--fs-xs); pointer-events: none; }
  .tag.l { left: 6px; }
  .tag.r { right: 6px; }
  img { position: absolute; left: 50%; top: 50%; max-width: none; display: block; user-select: none; transform-origin: center; }
  .stage.pan { cursor: grab; }
  .stage.panning { cursor: grabbing; }
  .stage.aim { cursor: crosshair; }
  .layer { position: absolute; overflow: hidden; pointer-events: none; }
  .crop { position: absolute; box-shadow: 0 0 0 9999px rgba(8, 8, 12, 0.62); outline: 1.5px solid #fff; cursor: move; pointer-events: auto; touch-action: none; }
  .third { position: absolute; background: rgba(255, 255, 255, 0.35); pointer-events: none; }
  .v1, .v2 { top: 0; bottom: 0; width: 1px; }
  .h1, .h2 { left: 0; right: 0; height: 1px; }
  .vline { top: 0; bottom: 0; width: 1px; background: rgba(255, 255, 255, 0.8); }
  .hline { left: 0; right: 0; height: 1px; background: rgba(255, 255, 255, 0.8); }
  .part { position: absolute; display: grid; place-items: center; pointer-events: none; }
  .part b { font-size: var(--fs-lg); font-weight: var(--fw-strong); color: #fff; background: rgba(0, 0, 0, 0.55); border-radius: 999px; min-width: 1.7em; padding: 0.05em 0.4em; text-align: center; }
  .v1 { left: 33.33%; } .v2 { left: 66.66%; } .h1 { top: 33.33%; } .h2 { top: 66.66%; }
  .handle { position: absolute; width: 12px; height: 12px; margin: -6px 0 0 -6px; background: #fff; border: 1.5px solid #111; border-radius: 2px; touch-action: none; }
  .size.inside { bottom: auto; top: 8px; transform: translateX(-50%); }
  .size { position: absolute; left: 50%; bottom: 100%; transform: translate(-50%, -6px); background: rgba(0, 0, 0, 0.75); color: #fff; font-size: var(--fs-xs); padding: 2px 6px; border-radius: 4px; white-space: nowrap; pointer-events: none; }
  /* Barra de abaixo: unha soa fila fixa; nada cambia de sitio nin de tamaño ao usar o OCR. */
  .bar { display: flex; flex-wrap: nowrap; align-items: center; gap: 0.5rem; padding: 0.5rem 0.9rem 0.5rem max(0.9rem, var(--dock-gap, 0px)); border-top: 1px solid var(--border); font-size: var(--fs-md); overflow: hidden; }
  .bar > * { flex: none; white-space: nowrap; }
  .bar.tinybar { flex-wrap: wrap; row-gap: 0.4rem; }
  .btn.on { border-color: var(--accent-conversor); color: var(--accent-conversor); }
  .grow { flex: 1 1 auto; min-width: 0; }
  .pct { min-width: 3.2rem; font-variant-numeric: tabular-nums; }
  .note { display: flex; align-items: center; gap: 0.4rem; margin: 0; padding: 0.35rem 0.9rem 0.35rem max(0.9rem, var(--dock-gap, 0px)); font-size: var(--fs-xs); color: var(--text-muted); border-top: 1px solid var(--border); user-select: text; }
  .note + .bar { border-top: none; padding-top: 0.25rem; }
  .dims { min-width: 6.5rem; text-align: right; }
  .msg { margin: auto; text-align: center; padding: 2rem; }
</style>
