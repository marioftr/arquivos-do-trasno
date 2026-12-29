<script lang="ts">
  import TrasnoSprite from "./lib/components/ui/TrasnoSprite.svelte";
  import { onMount, onDestroy } from "svelte";
  import { open, ask } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import Icon from "./lib/components/Icon.svelte";
  import FileList from "./lib/components/FileList.svelte";
  import Viewer from "./lib/components/Viewer.svelte";
  import Tools from "./lib/components/Tools.svelte";
  import { files, activePath, checked, addPaths, removeFile, restoreSession, reloadTick } from "./lib/files";
  import { activeForm } from "./lib/forms";
  import { get } from "svelte/store";
  import * as engine from "./lib/engine";
  import { t, lang, firstRun, LANGS, type Lang } from "./lib/i18n";
  import { theme, tools, dialog, pastedLink, downloadTab, openSettings, openHub, welcomeIfNeeded, tutorialOpen, tutorialSeen, openTutorial, type Theme } from "./lib/settings";
  import { appVersion, updateAvailable, autoUpdate } from "./lib/updates";
  import { startWatching } from "./lib/watch";
  import { watchExplorerMenu } from "./lib/explorerMenu";
  import QuickJob from "./lib/components/QuickJob.svelte";
  import HubDialog from "./lib/components/HubDialog.svelte";
  import { procs, refreshProcs, requestCancel, type Proc } from "./lib/procs";
  import { pausedId } from "./lib/jobui";
  import JobBar from "./lib/components/ui/JobBar.svelte";
  import Bubble from "./lib/components/ui/Bubble.svelte";
  import { actions, tipsOn, liveProgress, jobEnd, bubble, hideBubble, trasnoCovered, trasnoSay, pickComment, trasnoClick, trasnoAway, viewCtx, DOCK, type ClickAction } from "./lib/agent";
  import { reportProgress } from "./lib/job";
  import { requestTool } from "./lib/toolinstall";
  import { installAutoscroll } from "./lib/autoscroll";
  import { setTaskbar } from "./lib/taskbar";
  import ToolNeedDialog from "./lib/components/ToolNeedDialog.svelte";
  import { actionFor, custom, slotsOf } from "./lib/keymap";
  import ActionList from "./lib/components/ui/ActionList.svelte";
  import AlertMark from "./lib/components/ui/AlertMark.svelte";
  import Splitter from "./lib/components/ui/Splitter.svelte";
  import Tooltips from "./lib/components/ui/Tooltips.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import Tutorial from "./lib/components/Tutorial.svelte";
  import DownloadDialog from "./lib/components/DownloadDialog.svelte";
  import DiscDialog from "./lib/components/DiscDialog.svelte";
  import { primeEncoders } from "./lib/videoProfiles";
  import { trasnoFlying } from "./lib/flight";

  let dragging = false;
  let unlisten: (() => void) | null = null;
  let unlistenOpen: (() => void) | null = null;
  let unlistenProgress: (() => void) | null = null;
  let unlistenClose: (() => void) | null = null;
  let procTimer: ReturnType<typeof setInterval>;
  $: running = [...$procs].filter((p) => p.state === "running" && !cancelling.has(p.id)).sort((x, y) => (y.started ?? 0) - (x.started ?? 0));
  $: lastRun = running[0];
  $: pct = lastRun ? (lastRun.source === "app" && $liveProgress !== null ? $liveProgress : lastRun.progress) : 0;
  // O trasno-axente: avisa do importante (sempre) e, de cando en vez, comenta algo sobre o que hai á vista.
  // Os avisos pódense pechar; o do menú de arriba segue aí para quen os queira (e volven se se reabre a app).
  let dismissed: string[] = [];
  const dismiss = (kind: string) => (dismissed = [...dismissed, kind]);
  $: important = ffmpegOk === false && needsFfmpeg && !dismissed.includes("ffmpeg") ? { kind: "ffmpeg", icon: "warning", tone: "var(--accent-pdf)", text: $t("Falta FFmpeg: sen el non podo traballar con audio nin vídeo. Prémeme para instalalo."), run: () => void askFfmpeg() } : $updateAvailable && !dismissed.includes("update") ? { kind: "update", icon: "download", tone: "var(--accent)", text: $t("Hai unha versión nova. Prémeme para ver as novidades."), run: () => openHub("news.updates") } : null;
  // Sobre o trasno aparece un instante un símbolo só cando hai un aviso: sinal de erro nos erros e triángulo nos avisos do programa.
  $: alertIcon = $bubble?.kind === "warn" ? ("error" as const) : !$bubble && important ? (important.kind === "ffmpeg" ? ("warn" as const) : ("update" as const)) : null;
  let tipTimer: ReturnType<typeof setTimeout>;
  function sayNow() {
    if (dockOpen) return;
    const c = pickComment($viewCtx.category, $viewCtx.tool, $viewCtx.ext, $viewCtx.count);
    trasnoSay(c.text, c.kind, 14000, undefined, { quiet: true });
  }
  function scheduleTip(first = false) {
    clearTimeout(tipTimer);
    tipTimer = setTimeout(() => {
      if ($tipsOn && !running.length && !important && $files.length && !$bubble && !dockOpen) sayNow();
      scheduleTip();
    }, first ? 18000 : 80000 + Math.random() * 60000);
  }
  $: if (!$tipsOn) hideBubble();

  // ---- menú radial do trasno: sae ao pasar o rato (ou co teclado) e péchase en canto o punteiro deixa as súas ruxas
  // Os botóns e a súa posición están en agent.ts (DOCK), compartidos coas opcións de «Ao premer o trasno».
  const HALF = 48; // metade do trasno (96 px)
  const BTN = 52;
  const allPos = DOCK.map((q) => ({ x: q.r * Math.cos((q.a * Math.PI) / 180), y: q.r * Math.sin((q.a * Math.PI) / 180) }));
  function pickDock(id: ClickAction) {
    dockClose();
    (document.activeElement as HTMLElement | null)?.blur?.();
    runItem(id);
  }
  function openDownloads(tab: "link" | "torrent") {
    downloadTab.set(tab);
    dialog.set("download");
  }
  /** Pegar do portapapeis (Ctrl+V ou o buscador): unha ligazón ou un torrent abre a xanela de descargas xa comprobándoo; rutas de ficheiros ou cartafoles e imaxes copiadas engádense á lista. */
  async function pegar() {
    let text = "";
    try {
      text = (await engine.clipboardText()).trim();
    } catch {
      trasnoSay($t("Non puiden ler o portapapeis."), "warn");
      return;
    }
    const url = text.split(/\s+/)[0] ?? "";
    if ((/^https?:\/\/[^\s/]+\.[^\s/]+/i.test(url) || /^magnet:\?/i.test(url)) && !text.includes("\n")) {
      pastedLink.set(url);
      openDownloads(/^magnet:/i.test(url) ? "torrent" : "link");
      return;
    }
    const paths = text.split(/\r?\n/).map((l) => l.trim().replace(/^"(.*)"$/, "$1")).filter((l) => /^([a-zA-Z]:[\\/]|\\\\|\/)/.test(l));
    // Un único ficheiro .torrent abre Descargar por ligazón co torrent xa elixido.
    if (paths.length === 1 && /\.torrent$/i.test(paths[0])) {
      pastedLink.set(paths[0]);
      openDownloads("torrent");
      return;
    }
    if (paths.length) return void (await addPaths(paths));
    // Unha imaxe copiada (captura, foto do navegador…): gárdase como PNG e entra na lista.
    const image = await engine.clipboardImage().catch(() => null);
    if (image) {
      await addPaths([image]);
      trasnoSay($t("Gardei a imaxe do portapapeis en Imaxes › Arquivos do Trasno."), "info", 9000);
    } else trasnoSay($t("O portapapeis non ten ligazóns, rutas nin imaxes."), "warn");
  }
  function runItem(id: ClickAction) {
    if (id === "add") void escoller();
    else if (id === "link" || id === "torrent") openDownloads(id);
    else if (id === "disc") dialog.set("disc");
    else if (id === "palette") dialog.set("palette");
    else if (id === "procs") openHub("procs.running");
    else if (id === "settings") openHub("settings.general");
    else sayNow();
  }
  let dockEl: HTMLDivElement;
  let dockOpen = false;
  let hov = -1;
  function dockShow() {
    clearTimeout(closeTimer);
    closeTimer = undefined;
    dockOpen = true;
    hideBubble();
  }
  function dockClose() {
    dockOpen = false;
    hov = -1;
  }
  const segDist = (px: number, py: number, ax: number, ay: number, bx: number, by: number) => {
    const dx = bx - ax;
    const dy = by - ay;
    const l2 = dx * dx + dy * dy;
    const t = l2 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / l2)) : 0;
    return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
  };
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  /** O menú segue aberto mentres o punteiro estea sobre o trasno, sobre un botón ou nos raios que os unen, e aínda
   *  aguanta un instante fóra para non pechar por pasar rozando. */
  function dockTrack(e: PointerEvent) {
    if (!dockOpen || !dockEl) return;
    const r = dockEl.getBoundingClientRect();
    const px = e.clientX - (r.left + HALF);
    const py = r.top + HALF - e.clientY;
    const near = Math.hypot(px, py) <= 46 || allPos.some((q) => Math.hypot(px - q.x, py - q.y) <= BTN / 2 + 22 || segDist(px, py, 0, 0, q.x, q.y) <= 24);
    if (near) {
      clearTimeout(closeTimer);
      closeTimer = undefined;
    } else if (!closeTimer) closeTimer = setTimeout(() => ((closeTimer = undefined), dockClose()), 320);
  }
  function clickTrasno() {
    dockClose();
    runItem($trasnoClick);
  }
  $: if (dockOpen) hideBubble();

  let lastShown = "";
  $: if (active && active.path !== lastShown) {
    lastShown = active.path;
  }
  let histOpen = false;
  // O globo do historial nunca desprázase: cabe toda a lista (ata 10 liñas) por riba da barra e, se a xanela é baixa, menos liñas.
  let winH = typeof innerHeight === "number" ? innerHeight : 800;
  $: histLimit = Math.max(4, Math.min(10, Math.floor((winH - 200) / 46)));
  $: if (!lastRun) pausedId.set(null);
  // O avance do traballo actual tamén se ve na icona da barra de tarefas.
  $: setTaskbar(lastRun ? ($pausedId === lastRun.id ? "paused" : pct > 0 ? "normal" : "indeterminate") : "none", pct);
  // Ao rematar un traballo: a barra enchese e muda de cor un instante, e se foi ben o trasno bota un salto.
  let endFlash: { kind: "done" | "cancelled" | "error"; title: string } | null = null;
  let endFill = 0;
  let lastPct = 0;
  $: if (lastRun) lastPct = pct;
  let endLeaving = false;
  let celebrate = false;
  let shrug = false;
  let endTimer: ReturnType<typeof setTimeout>;
  let endTimer2: ReturnType<typeof setTimeout>;
  let celebTimer: ReturnType<typeof setTimeout>;
  /** O recadro de remate nace no mesmo sitio e co mesmo avance que a barra que deixa: sen desaparecer e volver aparecer. */
  function showEnd(kind: "done" | "cancelled" | "error", title: string) {
    const same = endFlash?.kind === kind && endFlash.title === title;
    endFlash = { kind, title };
    if (!same) endFill = Math.round(lastPct * 100);
    endLeaving = false;
    clearTimeout(endTimer);
    clearTimeout(endTimer2);
    if (kind === "done") setTimeout(() => (endFill = 100), 40);
    endTimer = setTimeout(() => (endLeaving = true), 2000);
    endTimer2 = setTimeout(() => (endFlash = null), 2350);
    if (kind === "cancelled") {
      shrug = true;
      setTimeout(() => (shrug = false), 700);
    }
    if (kind === "done") {
      celebrate = true;
      clearTimeout(celebTimer);
      celebTimer = setTimeout(() => (celebrate = false), 2400);
    }
  }
  $: if ($jobEnd) showEnd($jobEnd.kind, $jobEnd.title);
  // Ao confirmar, o proceso sae da barra ao instante (se non, quedaba «cargando» ata que a lista se refrescaba).
  let cancelling = new Set<string>();
  $: {
    const gone = [...cancelling].filter((id) => !$procs.some((p) => p.id === id && p.state === "running"));
    if (gone.length) cancelling = new Set([...cancelling].filter((id) => !gone.includes(id)));
  }
  async function doCancel(r: Proc) {
    pausedId.set(null);
    // A barra pasa ao recadro de «cancelado» no mesmo sitio, sen deixar un oco mentres o motor remata.
    if (r.source === "app") showEnd("cancelled", r.title);
    cancelling = new Set(cancelling).add(r.id);
    setTimeout(() => {
      cancelling.delete(r.id);
      cancelling = cancelling;
    }, 6000);
    if (r.source === "app") await engine.cancelJob().catch(() => false);
    else await requestCancel(r.id).catch(() => {});
    refreshProcs();
  }
  const hhmm = (n: number) => new Date(n).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  $: lastAct = $actions[0];
  $: voice = lastRun?.subtitle ?? (cancelling.size ? $t("Estou parando o traballo…") : null) ?? lastAct?.text ?? ($files.length ? $t("Listo cando queiras.") : $t("Arrastra algún ficheiro e poñémonos a elo."));
  $: history = $actions.length ? `${$t("Últimas accións")}:\n` + $actions.map((x) => `${hhmm(x.at)}  ${x.text}`).join("\n") : "";
  $: runningProcs = $procs.filter((p) => p.state === "running").length;
  let ffmpegOk: boolean | null = null;

  /** Volve comprobar FFmpeg: pode instalarse coa app aberta (o motor relé o PATH do sistema). */
  async function checkFfmpeg() {
    try {
      ffmpegOk = await engine.ffmpegAvailable();
    } catch {
      // se non se pode comprobar, non se avisa
    }
    return ffmpegOk;
  }
  /** Ao premer o aviso, antes de ofrecer instalalo comprobase de novo; se xa está, o aviso desaparece sen máis. */
  async function askFfmpeg() {
    if (!(await checkFfmpeg())) requestTool("ffmpeg");
  }
  void checkFfmpeg();
  // O que se instala en Axustes → Extensións, ou desde o aviso, actualiza o estado.
  $: if ($tools) ffmpegOk = $tools.ffmpeg;
  // Se a app se abriu desde o clic dereito do Explorador, só se mostra a xanela pequena do traballo.
  let quickJob: engine.StartupJob | null | undefined = undefined;
  engine.startupJob().then((j) => (quickJob = j)).catch(() => (quickJob = null));
  const THEMES: { id: Theme; label: string }[] = [
    { id: "system", label: "Sistema" },
    { id: "light", label: "Claro" },
    { id: "dark", label: "Escuro" },
  ];

  async function escoller() {
    const selected = await open({ multiple: true });
    if (!selected) return;
    await addPaths(Array.isArray(selected) ? selected : [selected]);
  }

  // Ancho e estado (pregado ou non) dos dous paneis laterais; lémbranse entre sesións.
  const PANES_KEY = "arquivos-do-trasno.paneis";
  const L = { init: 250, min: 200, max: 420 };
  const R = { init: 450, min: 410, max: 760 };
  const saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(PANES_KEY) ?? "{}");
    } catch {
      return {};
    }
  })();
  const fit = (v: unknown, d: { init: number; min: number; max: number }) => (typeof v === "number" ? Math.min(d.max, Math.max(d.min, v)) : d.init);
  let leftW = fit(saved.leftW, L);
  let rightW = fit(saved.rightW, R);
  let leftOff = !!saved.leftOff;
  let rightOff = !!saved.rightOff;
  $: try {
    localStorage.setItem(PANES_KEY, JSON.stringify({ leftW, rightW, leftOff, rightOff }));
  } catch {
    // sen almacenamento: vale só mentres a app está aberta
  }

  onMount(async () => {
    void primeEncoders();
    if ((await engine.startupJob().catch(() => null)) === null) {
      // Apertura normal: a xanela móstrase cando a interface xa está pintada.
      requestAnimationFrame(() => getCurrentWindow().show().catch(() => {}));
      // Na primeira execución, primeiro a benvida (e o titorial se a persoa quere); despois (se falta algo) a xanela de extensións.
      if (tutorialSeen()) welcomeIfNeeded();
      else {
        openTutorial("welcome");
        const off = tutorialOpen.subscribe((open) => {
          if (open) return;
          queueMicrotask(() => off());
          welcomeIfNeeded();
        });
      }
      // O menú do clic dereito ponse ao día soo con cada versión e idioma (nunca se mete por riba doutra copia da app).
      watchExplorerMenu();
      // Busca de versións novas un pouco despois de abrir, para non estorbar; se hai unha, descárgase e instálase soa.
      setTimeout(() => void autoUpdate(), 6000);
    }
    // Primeiro volve a lista da última vez; despois entran os ficheiros co que se abriu a aplicación.
    engine.startupJob().then((j) => {
      if (j !== null) return; // xanela rápida do clic dereito: non toca a lista
      restoreSession().then(() => engine.startupFiles().then((paths) => { if (paths.length) addPaths(paths); }));
    });
    // Outra apertura (clic dereito → «Abrir», «Abrir con») manda aquí os ficheiros en vez de abrir outra app.
    unlistenOpen = await listen<string[]>("trasno://open", (e) => {
      if (e.payload?.length) addPaths(e.payload);
    });
    // Avance real dos traballos desta aplicación e lista de procesos (tamén os das xanelas rápidas).
    if ((await engine.startupJob().catch(() => null)) === null) {
      engine.enableProgress().catch(() => {});
      unlistenProgress = await listen<number>("trasno://progress", (e) => reportProgress(e.payload));
      refreshProcs();
      startWatching();
      scheduleTip(true);
      procTimer = setInterval(refreshProcs, 2000);
    }
    // Co zoom do navegador activado (necesario para recibir a pinza do touchpad), Ctrl + roda e Ctrl +/−/0 non poden
    // facer zoom da xanela enteira: o zoom da interface escóllese en Axustes e o das imaxes xestiónao o visor.
    window.addEventListener("wheel", (e) => e.ctrlKey && e.preventDefault(), { passive: false });
    installAutoscroll();
    // Primeira vez: o idioma que se escolleu no instalador (se non, galego).
    if (firstRun) void engine.installerLang().then((l) => (l === "gl" || l === "es" || l === "en") && lang.set(l)).catch(() => {});
    window.addEventListener("focus", () => void checkFfmpeg());
    window.addEventListener("keydown", (e) => (e.ctrlKey || e.metaKey) && ["+", "=", "-", "_", "0"].includes(e.key) && e.preventDefault());
    // Pechar co traballo a medias: avísase antes, e se se confirma páranse os procesos sen deixar ficheiros rotos.
    unlistenClose = await getCurrentWindow().onCloseRequested(async (e) => {
      const busy = $procs.some((p) => p.state === "running" || p.state === "queued");
      if (!busy) return;
      e.preventDefault();
      const ok = await ask($t("Hai procesos en marcha. Se pechas agora, cancelaranse e non quedará ningún ficheiro a medias."), { title: $t("Pechar a aplicación?"), kind: "warning", okLabel: $t("Pechar igualmente"), cancelLabel: $t("Seguir") }).catch(() => false);
      if (!ok) return;
      pausedId.set(null);
      await engine.cancelJob().catch(() => false);
      await getCurrentWindow().destroy();
    });
    unlisten = await getCurrentWebview().onDragDropEvent((event) => {
      const p = event.payload;
      if (p.type === "drop") {
        dragging = false;
        if (p.paths.length) addPaths(p.paths);
      } else if (p.type === "enter") {
        // Arrastrar texto ou elementos da propia interface non trae ficheiros: nese caso non se amosa nada.
        dragging = p.paths.length > 0;
      } else if (p.type === "over") {
        // mantense o que decidiu «enter»
      } else {
        dragging = false;
      }
    });
  });

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    const id = actionFor(e, "general");
    if (id === "g.palette") {
      e.preventDefault();
      dialog.update((d) => (d === "palette" ? null : "palette"));
      return;
    }
    if (!id || t.closest("input, select, textarea")) return;
    if (id === "g.undo") {
      e.preventDefault();
      get(activeForm)?.undo();
    } else if (id === "g.redo") {
      e.preventDefault();
      get(activeForm)?.redo();
    } else if (id === "g.open") {
      e.preventDefault();
      escoller();
    } else if (id === "g.remove" && $activePath) {
      removeFile($activePath);
    } else if (id === "g.paste") {
      e.preventDefault();
      void pegar();
    }
  }

  onDestroy(() => {
    unlisten?.();
    unlistenOpen?.();
    unlistenProgress?.();
    unlistenClose?.();
    clearInterval(procTimer);
  });

  $: active = $files.find((f) => f.path === $activePath) ?? null;
  // Con dous ou máis ficheiros marcados, as ferramentas traballan co lote;
  // se non, co ficheiro que se está vendo.
  $: batch = $files.filter((f) => $checked.has(f.path));
  $: selection = batch.length > 1 ? batch : active ? [active] : [];
  $: needsFfmpeg = selection.some((f) => f.category === "audio" || f.category === "video");
</script>

<svelte:window bind:innerHeight={winH} on:keydown={onKey} on:pointermove={dockTrack} on:blur={dockClose} on:pointerdown={(e) => { if (histOpen && !(e.target as HTMLElement | null)?.closest?.(".hist, .voice")) histOpen = false; }} on:keydown={(e) => e.key === "Escape" && (histOpen = false)} />
<svelte:document on:mouseleave={dockClose} />

{#if quickJob === undefined}
  <div class="app"></div>
{:else if quickJob}
  <QuickJob job={quickJob} />
{:else}
<div class="app" class:dragging>

  <div class="frame">
  <div class="stage">
  {#if $files.length === 0}
    <main class="home">
      <div class="drop">
        <h1>{$t("Arrastra os ficheiros aquí")}</h1>
        <button class="btn primary" on:click={escoller}><Icon name="folder" size={16} /> {$t("Escoller ficheiros")}</button>
        <p class="muted formatos">
          PNG · JPG · WEBP · GIF · MP3 · WAV · FLAC · MP4 · MKV · WEBM · PDF · TXT · FBX · GLB · OBJ · STL · PLY
        </p>
      </div>
    </main>
  {:else}
    <main class="work" style={`--lw:${leftOff ? 0 : leftW}px; --rw:${rightOff ? 0 : rightW}px`}>
      <aside class="left" class:off={leftOff} inert={leftOff}><FileList onAdd={escoller} /></aside>
      <Splitter side="left" bind:width={leftW} min={L.min} max={L.max} initial={L.init} collapsed={leftOff} on:toggle={() => (leftOff = !leftOff)} />
      <section class="center" class:clear={leftOff}>
        {#if active}<Viewer file={active} />{/if}
      </section>
      <Splitter side="right" bind:width={rightW} min={R.min} max={R.max} initial={R.init} collapsed={rightOff} on:toggle={() => (rightOff = !rightOff)} />
      <aside class="right" class:off={rightOff} inert={rightOff}>{#key $reloadTick}<Tools {selection} />{/key}</aside>
    </main>
  {/if}

  </div>
  </div>

  <!-- O que di o trasno (resultados, avisos, erros) lese en voz alta aos lectores de pantalla; os comentarios de compañía non. -->
  <Tooltips />
  <div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{#if $bubble && $bubble.kind === "info" && !$bubble.quiet}{$t($bubble.text)}{/if}</div>
  <div class="sr-only" role="alert" aria-live="assertive" aria-atomic="true">{#if $bubble?.kind === "warn"}{$t($bubble.text)}{/if}</div>

  <footer class="status">
    {#if !dockOpen && !$trasnoCovered}
      {#if $bubble}
        <Bubble b={$bubble} />
      {:else if important}
        <Bubble b={{ id: 0, text: important.text, kind: "warn" }} press={important.run} onClose={() => dismiss(important.kind)} />
      {/if}
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div class="dock" class:open={dockOpen} class:covered={$dialog === "download" || $dialog === "disc" || $trasnoFlying} bind:this={dockEl} on:pointerenter={dockShow} on:focusout={(e) => { if (!dockEl.contains(e.relatedTarget as Node)) dockClose(); }} on:keydown={(e) => e.key === "Escape" && dockClose()} role="group" aria-label="Arquivos do Trasno">
      {#each DOCK as it, i}
        <button
          class="rd"
          class:hot={hov === i}
          style={`left:${HALF + allPos[i].x - BTN / 2}px;bottom:${HALF + allPos[i].y - BTN / 2}px;--dx:${-allPos[i].x}px;--dy:${allPos[i].y}px;--n:${i};--c:${it.tone}`}
          tabindex={dockOpen ? 0 : -1}
          on:click={() => pickDock(it.id)}
          on:pointerenter={() => (hov = i)}
          on:pointerleave={() => (hov = -1)}
          on:focus={() => (hov = i)}
          on:blur={() => (hov = -1)}
          aria-label={$t(it.label)}
        >
          <Icon name={it.icon} size={28} strokeWidth={1.7} />
          {#if it.id === "procs" && runningProcs}<span class="badge">{runningProcs}</span>{/if}
          <span class="rl">{$t(it.label)}{#if it.actionId && slotsOf(it.actionId, $custom)[0]}<kbd>{slotsOf(it.actionId, $custom)[0]}</kbd>{/if}</span>
        </button>
      {/each}
      <button class="trasno" class:away={$trasnoAway} class:shrug on:click={clickTrasno} on:focus={(e) => e.currentTarget.matches(":focus-visible") && dockShow()} aria-label={$t("Procesos")}>
        <TrasnoSprite state={important || $bubble?.kind === "warn" || $bubble?.notify ? "notice" : celebrate ? "done" : lastRun ? "working" : "idle"} size={96} />
        {#key `${$bubble?.id ?? 0}|${important?.kind ?? ""}`}
          {#if alertIcon}<span class="alert" aria-hidden="true"><AlertMark kind={alertIcon} /></span>{/if}
        {/key}
      </button>
    </div>
    <button class="voice" class:on={histOpen} on:click={() => (histOpen = !histOpen)} aria-expanded={histOpen} aria-haspopup="dialog" title={$t("Últimas accións")}>
      <span class="vt">{voice}</span>
      {#if !lastRun && lastAct}<span class="muted vh">{hhmm(lastAct.at)}</span>{/if}
    </button>
    {#if histOpen}
      <div class="hist" role="dialog" aria-label={$t("Últimas accións")}>
        <div class="hhead">
          <h4>{$t("Últimas accións")}</h4>
          <button class="hclock" on:click={() => { histOpen = false; openHub("procs.history"); }} title={$t("Ver historial completo")} aria-label={$t("Ver historial completo")}><Icon name="clock" size={15} /></button>
        </div>
        <ActionList limit={histLimit} />
      </div>
    {/if}
    <div class="mid">
      {#if lastRun}
        {#if !$trasnoAway}
          <div class="jobs">
            <JobBar proc={lastRun} {pct} more={running.length - 1} onOpen={() => openHub("procs.running")} onCancel={doCancel} />
          </div>
        {/if}
      {:else if endFlash}
        <div class={`jobs end ${endFlash.kind}`} class:leaving={endLeaving} role="status">
          <span class="jfill" class:zero={endFill === 0} style={`width:${endFill}%`} aria-hidden="true"></span>
          <span class="jtext"><Icon name={endFlash.kind === "done" ? "check" : endFlash.kind === "error" ? "exclamation" : "close"} size={14} /> {endFlash.kind === "done" ? $t("Feito") : endFlash.kind === "error" ? $t("Con erro") : $t("Cancelado")}<span class="jt2">{endFlash.title}</span></span>
        </div>
      {:else}
        <button class="idle" on:click={() => openHub("procs.running")} title={$t("Ver procesos activos")}>
          <Icon name="layers" size={16} /><span>{$t("Sen procesos activos")}</span>
        </button>
      {/if}
    </div>
    <div class="rside">
      {#if ffmpegOk === false && needsFfmpeg}
        <button class="aviso" on:click={() => void askFfmpeg()}><Icon name="warning" size={14} /> {$t("Falta ffmpeg: instalalo agora")}</button>
      {/if}
      {#if $updateAvailable}
        <button class="aviso up" on:click={() => openHub("news.updates")}><Icon name="download" size={14} /> {$t("Hai unha versión nova")}</button>
      {/if}
      <button class="ver" on:click={() => openHub("news.changelog")} title={$t("Novidades")} aria-label={$t("Novidades")}>v{$appVersion || "…"}{#if $updateAvailable}<span class="vdot" aria-hidden="true"></span>{/if}</button>
    </div>
  </footer>


  {#if $dialog === "hub"}<HubDialog />{:else if $dialog === "palette"}<CommandPalette onAdd={escoller} onPaste={pegar} />{:else if $dialog === "download"}<DownloadDialog />{:else if $dialog === "disc"}<DiscDialog />{/if}
  {#if $tutorialOpen}<Tutorial />{/if}
  <ToolNeedDialog />

  {#if dragging}
    <div class="veil"><span>{$t("Solta os ficheiros e collo eu")}</span></div>
  {/if}
</div>
{/if}

<style>
  .app { position: relative; display: flex; flex-direction: column; width: 100%; height: 100vh; overflow: clip; }
  .frame { flex: 1; min-height: 0; display: flex; }
  .stage { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .status { position: relative; z-index: 20; flex: 0 0 auto; display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 0.7rem; height: 44px; padding: 0 0.9rem; background: var(--bg-rail); border-top: 1px solid var(--border); font-size: var(--fs-sm); }
  .rside { justify-self: end; display: flex; align-items: center; gap: 0.5rem; }
  .ver { position: relative; height: 28px; padding: 0 0.65rem; background: none; border: 1px solid transparent; border-radius: var(--radius-sm); color: var(--text-muted); font-size: var(--fs-xs); font-variant-numeric: tabular-nums; }
  .ver:hover { background: var(--bg-hover); color: var(--text); }
  .vdot { position: absolute; top: 3px; right: 3px; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); }
  .dock.covered { visibility: hidden; }
  .dock { position: absolute; left: 6px; bottom: 0; width: 96px; height: 96px; }
  .trasno { position: absolute; inset: 0; z-index: 4; display: grid; place-items: center; background: none; border: none; border-radius: var(--radius-md); padding: 0; filter: drop-shadow(0 2px 0 rgba(0, 0, 0, 0.35)); transition: transform 0.38s cubic-bezier(0.3, 1.5, 0.5, 1), opacity 0.2s; }
  .trasno:hover:not(.away) { transform: translateY(-2px); }
  .trasno.shrug { animation: shrug 0.6s ease-in-out; }
  @keyframes shrug { 20% { transform: translateX(-5px) rotate(-3deg); } 40% { transform: translateX(5px) rotate(3deg); } 60% { transform: translateX(-3px); } 80% { transform: translateX(2px); } }
  .trasno.away { transform: translateY(115%); opacity: 0; transition: transform 0.2s ease-in, opacity 0.2s; pointer-events: none; }
  .rd { --c: var(--accent); position: absolute; z-index: 1; display: grid; place-items: center; width: 52px; height: 52px; margin: 0; padding: 0; border-radius: 50%; color: var(--text-muted); background: radial-gradient(circle at 32% 24%, color-mix(in srgb, var(--text-muted) 14%, var(--bg-elevated)), var(--bg-elevated) 74%); border: 1px solid var(--border-strong); box-shadow: var(--shadow-pop), inset 0 0 0 4px var(--bg-elevated), inset 0 0 0 5px transparent; opacity: 0; pointer-events: none; transform: translate(var(--dx), var(--dy)) scale(0.3); transition: opacity 0.16s, transform 0.26s cubic-bezier(0.3, 1.25, 0.5, 1), color 0.14s, border-color 0.14s, box-shadow 0.14s, background 0.14s; transition-delay: calc(var(--n) * 22ms), calc(var(--n) * 22ms), 0s, 0s, 0s, 0s; }
  .dock.open .rd { opacity: 1; pointer-events: auto; transform: none; }
  .dock.open .rd.hot { z-index: 3; transform: scale(1.08); color: var(--c); border-color: color-mix(in srgb, var(--c) 55%, var(--border-strong)); background: radial-gradient(circle at 32% 24%, color-mix(in srgb, var(--c) 26%, var(--bg-elevated)), var(--bg-elevated) 74%); box-shadow: 0 0 0 3px color-mix(in srgb, var(--c) 20%, transparent), var(--shadow-pop), inset 0 0 0 4px var(--bg-elevated), inset 0 0 0 5px color-mix(in srgb, var(--c) 50%, transparent); transition-delay: 0s; }
  .rl { position: absolute; left: calc(100% + 12px); top: 50%; display: flex; align-items: center; padding: 0.3rem 0.7rem; background: var(--bg-elevated); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); box-shadow: var(--shadow-pop); color: var(--text); font-size: var(--fs-sm); font-weight: var(--fw-medium); white-space: nowrap; pointer-events: none; opacity: 0; transform: translate(-6px, -50%); transition: opacity 0.14s, transform 0.18s ease; }
  .rd.hot .rl { opacity: 1; transform: translate(0, -50%); }
  .rl kbd { margin-left: 0.55rem; padding: 0 5px; font: inherit; font-size: var(--fs-xs); color: var(--text-muted); background: var(--bg-input); border: 1px solid var(--border-strong); border-radius: 4px; }
  /* Número de procesos: dentro do círculo, na esquina superior dereita do icono. */
  .badge { position: absolute; top: 5px; right: 5px; display: grid; place-items: center; min-width: 20px; height: 20px; padding: 0 5px; box-sizing: border-box; background: var(--accent); color: var(--on-accent); border-radius: 99px; font-size: var(--fs-sm); font-weight: var(--fw-strong); line-height: 1; font-variant-numeric: tabular-nums; }
  .alert { position: absolute; top: -30px; right: -22px; z-index: 5; pointer-events: none; }
  @keyframes hop { 50% { transform: translateY(-3px); } }
  @keyframes rise { from { opacity: 0; transform: translateY(6px); } }
  .voice { justify-self: start; margin-left: 108px; max-width: calc(100% - 108px); min-width: 0; display: flex; align-items: center; gap: 0.6rem; height: 28px; padding: 0 0.6rem; background: none; border: 1px solid transparent; border-radius: var(--radius-sm); color: var(--text); text-align: left; font-size: var(--fs-sm); }
  .voice:hover, .voice.on { background: var(--bg-hover); }
  .hist { position: absolute; left: 118px; bottom: calc(100% + 0.4rem); width: min(30rem, calc(100vw - 8rem)); overflow: visible; padding: 0.6rem 0.2rem 0.4rem; background: var(--bg-elevated); border: 1px solid var(--border-strong); border-radius: var(--radius-md); box-shadow: var(--shadow-pop); animation: rise 0.18s ease-out; }
  .hhead { display: flex; align-items: center; justify-content: space-between; padding: 0 0.5rem 0.2rem 0.8rem; }
  .hhead h4 { margin: 0; font-size: var(--fs-xs); font-weight: var(--fw-strong); letter-spacing: 0.07em; text-transform: uppercase; color: var(--text-muted); }
  .hclock { display: grid; place-items: center; width: 28px; height: 28px; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .hclock:hover { background: var(--bg-hover); color: var(--text); }
  .vt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .vh { flex: none; font-size: var(--fs-xs); font-variant-numeric: tabular-nums; }
  .jobs { --jc: var(--accent); position: relative; flex: 1 1 auto; min-width: 0; display: flex; align-items: stretch; height: 32px; transform-origin: left center; animation: grow 0.4s cubic-bezier(0.2, 0.8, 0.3, 1); }
  .jobs.end { border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-input); overflow: hidden; animation: none; }
  @keyframes grow { from { opacity: 0; transform: scaleX(0.15); } }
  .jfill { position: absolute; left: 0; top: 0; bottom: 0; z-index: 0; background: color-mix(in srgb, var(--jc) 30%, transparent); border-right: 2px solid var(--jc); box-sizing: border-box; }
  .jobs.end.cancelled { --jc: var(--accent-pdf); }
  .jobs.end.error { --jc: var(--accent-video); }
  .jfill.zero { border-right-width: 0; }
  .jobs.end .jfill { transition: width 0.45s ease-out, background 0.25s; }
  .jobs.end.leaving { animation: leave 0.32s ease-in forwards; transform-origin: right center; }
  @keyframes leave { to { opacity: 0; transform: scaleX(0.2); } }
  .jtext { position: relative; z-index: 1; flex: 1; min-width: 0; display: flex; align-items: center; gap: 0.5rem; padding: 0 0.7rem; color: var(--text); font-size: var(--fs-sm); white-space: nowrap; overflow: hidden; }
  .jt2 { margin-left: 0.5rem; overflow: hidden; text-overflow: ellipsis; color: var(--text-muted); }
  .mid { display: flex; align-items: center; gap: 0.6rem; }
  .mid:has(.jobs) { width: min(32rem, 44vw); }
  .idle { display: inline-flex; align-items: center; gap: 0.5rem; height: 32px; background: none; border: 1px solid transparent; border-radius: var(--radius-sm); color: var(--text-muted); font-size: var(--fs-sm); }
  .idle { padding: 0 0.9rem; }
  .idle:hover { border-color: var(--accent); color: var(--text); }
  .aviso { background: none; border: none; display: inline-flex; align-items: center; gap: 0.4rem; color: var(--accent-pdf); font-size: var(--fs-sm); font-weight: var(--fw-medium); padding: 0.2rem 0.4rem; border-radius: var(--radius-sm); }
  .aviso:hover { background: var(--bg-hover); }
  .aviso.up { color: var(--accent); }

  .home { flex: 1; min-height: 0; display: flex; padding: 1.2rem; }
  .drop {
    flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 1rem;
    text-align: center; padding: 2rem; border: 1px dashed var(--border-strong); border-radius: var(--radius-lg);
    background: radial-gradient(ellipse at 50% 38%, color-mix(in srgb, var(--accent) 7%, transparent), transparent 62%);
  }
  .drop h1 { margin: 0.4rem 0 0; font-size: var(--fs-xl); font-weight: var(--fw-strong); letter-spacing: -0.01em; }
  .drop p { margin: 0; max-width: 54ch; }
  .formatos { font-size: var(--fs-xs); letter-spacing: 0.04em; margin-top: 0.8rem !important; }

  .work { flex: 1; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr); grid-template-columns: var(--lw) 1px minmax(0, 1fr) 1px var(--rw); }
  .off { overflow: hidden; visibility: hidden; }
  .left, .right { min-height: 0; min-width: 0; background: var(--bg-rail); }
  .left { padding-bottom: 60px; box-sizing: border-box; }
  .center { background: var(--bg); }

  .center { min-width: 0; min-height: 0; overflow: hidden; }
  /* Co panel de ficheiros pregado, o trasno (que sobresae da barra) quedaría sobre o visor: os controis de abaixo dos visores
     déixanlle sitio á esquerda coa variable --dock-gap. */
  .center.clear { --dock-gap: 112px; }

  /* Co espazo xusto, os paneis ocupan o seu sitio de sempre e as divisorias agóchanse. */
  @media (max-width: 1050px) {
    /* A lista de ficheiros ocupa sempre a columna esquerda enteira (o trasno vive aí); as ferramentas van debaixo do visor. */
    .work { grid-template-columns: minmax(190px, 230px) minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) minmax(0, 42%); }
    .work > :global(.split) { display: none; }
    .left.off, .right.off { visibility: visible; }
    .left { grid-column: 1; grid-row: 1 / 3; border-right: 1px solid var(--border); }
    .center { grid-column: 2; grid-row: 1; }
    .center.clear { --dock-gap: 0px; }
    .right { grid-column: 2; grid-row: 2; border-top: 1px solid var(--border); }
  }

  .veil {
    position: absolute; inset: 0; display: flex; align-items: center; justify-content: center;
    background: color-mix(in srgb, var(--bg) 82%, transparent); border: 2px dashed var(--accent-conversor);
    color: var(--text); font-size: var(--fs-lg); pointer-events: none;
  }
</style>
