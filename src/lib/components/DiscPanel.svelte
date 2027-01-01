<script lang="ts">
  import { onMount, tick } from "svelte";
  import { audioDir, videoDir, downloadDir, join } from "@tauri-apps/api/path";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open as pickFile } from "@tauri-apps/plugin-dialog";
  import { get } from "svelte/store";
  import { t, tr, lang } from "../i18n";
  import { dialog, tools, refreshTools, discSource } from "../settings";
  import { errText, outputHook } from "../errors";
  import * as engine from "../engine";
  import { addPaths } from "../files";
  import { toast } from "../toasts";
  import { fileNameOf, formatBytes, formatClock, TRASNO, fallo, listo } from "../formats";
  import { createJob } from "../job";
  import { trasnoLeave } from "../flight";
  import { missingOf, type Need } from "../models";
  import { VIDEO_LEVELS } from "../levels";
  import { askDir } from "./tools/shared";
  import TextField from "./ui/TextField.svelte";
  import NumberField from "./ui/NumberField.svelte";
  import SelectField from "./ui/SelectField.svelte";
  import Segmented from "./ui/Segmented.svelte";
  import Toggle from "./ui/Toggle.svelte";
  import Slider from "./ui/Slider.svelte";
  import Levels from "./ui/Levels.svelte";
  import ExtensionGate from "./ui/ExtensionGate.svelte";

  /** Discos: un CD de audio a ficheiros, un DVD a MKV ou MP4 e un disco de datos a ISO. A orixe é unha unidade, unha imaxe (ISO, CUE) ou un cartafol VIDEO_TS.
   *  O traballo segue en segundo plano (procesos) e o resultado entra na lista de ficheiros. */
  const KEY = "arquivos-do-trasno.disco";
  type Saved = { format?: string; kbps?: number; secure?: boolean; single?: boolean; dvdFormat?: string; codec?: string; crf?: number; deinterlace?: boolean };
  const saved: Saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? "{}");
    } catch {
      return {};
    }
  })();

  // ---- orixe
  let drives: engine.DriveInfo[] = [];
  let custom: string[] = [];
  let source = "";
  let info: engine.DiscInfo | null = null;
  let opening = false;
  let openErr = "";
  let round = 0;
  /** Nome co que se garda a copia: o do disco, pero cambiable (moitos discos caseiros teñen un nome que non di nada). */
  let discName = "";
  /** Nome de cada título do DVD (se se deixa baleiro, sae co nome do disco). */
  let titleNames: Record<number, string> = {};
  /** Os ficheiros que leva o disco (só unidades de datos e DVD): `null` mentres se len. */
  let files: engine.DiscFile[] | null = null;
  let pickedFiles = new Set<string>();
  const isDrive = (s: string) => /^[A-Za-z]:$/.test(s);
  const ownName = () => discName.trim() || info?.label || "";

  const job = createJob();
  const busy = job.busy;

  const mediaText = (m: engine.DiscMedia, tracks: number) =>
    m === "audio" ? tr("CD de audio · {n} {n:pista|pistas}", { n: tracks }) : m === "dvd" ? tr("DVD de vídeo") : m === "data" ? tr("Disco de datos") : tr("Sen disco");
  $: sourceOptions = [
    ...(!source ? [{ value: "", label: drives.length || custom.length ? $t("Elixe un disco") : $t("Non hai unidades nin imaxes") }] : []),
    ...drives.map((d) => ({ value: d.letter, label: `${d.letter} · ${d.label ? `${d.label} · ` : ""}${mediaText(d.media, d.tracks)}` })),
    ...custom.map((p) => ({ value: p, label: fileNameOf(p) })),
  ];

  async function refresh() {
    drives = await engine.discDrives().catch(() => []);
    // Se só hai un disco metido e aínda non se elixiu nada, ábrese.
    const loaded = drives.filter((d) => d.media !== "empty");
    if (!source && !custom.length && loaded.length === 1) void pick(loaded[0].letter);
    // Se o disco elixido saíu da unidade, esquécese.
    if (source && /^[A-Za-z]:$/.test(source) && drives.find((d) => d.letter === source)?.media === "empty") void pick("");
  }

  async function pick(v: string | number) {
    source = String(v);
    await load();
  }

  async function load() {
    const mine = ++round;
    info = null;
    files = null;
    pickedFiles = new Set();
    discName = "";
    titleNames = {};
    openErr = "";
    resetAudio();
    resetDvd();
    if (!source) return;
    opening = true;
    try {
      const r = await engine.discOpen(source);
      if (mine !== round) return;
      info = r;
      discName = r.label;
      if (r.audio) initAudio(r.audio);
      if (r.dvd) initDvd(r.dvd);
      // O que leva o disco ademais do vídeo (ou todo, se é de datos): léese sen facer agardar a xanela.
      if (isDrive(source) && (r.kind === "data" || r.kind === "dvd")) {
        void engine
          .discListFiles(source, r.kind === "dvd")
          .catch(() => [])
          .then((l) => {
            if (mine !== round) return;
            files = l;
            pickedFiles = new Set(l.map((f) => f.path));
          });
      }
    } catch (e) {
      if (mine === round) openErr = errText(e);
    } finally {
      if (mine === round) opening = false;
    }
  }

  async function chooseImage() {
    const p = await pickFile({ filters: [{ name: tr("Imaxe de disco"), extensions: ["iso", "cue", "img"] }] }).catch(() => null);
    if (typeof p === "string") await add(p);
  }
  async function chooseFolder() {
    const p = await pickFile({ directory: true }).catch(() => null);
    if (typeof p === "string") await add(p);
  }
  async function add(p: string) {
    if (!custom.includes(p)) custom = [...custom, p];
    await pick(p);
  }

  onMount(() => {
    void refreshTools().catch(() => {});
    void (async () => {
      const dropped = get(discSource);
      if (dropped) {
        discSource.set("");
        if (/^[A-Za-z]:\\?$/.test(dropped)) {
          await refresh();
          await pick(dropped.slice(0, 2).toUpperCase());
        } else await add(dropped);
      } else await refresh();
    })();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  $: try {
    localStorage.setItem(KEY, JSON.stringify({ format, kbps, secure, single, dvdFormat, codec, crf, deinterlace }));
  } catch {
    // sen almacenamento: vale mentres a app está aberta
  }

  // ---- CD de audio
  const FORMATS = [
    { value: "flac", label: "FLAC", lossless: true },
    { value: "mp3", label: "MP3", lossless: false },
    { value: "m4a", label: "M4A", lossless: false },
    { value: "opus", label: "Opus", lossless: false },
    { value: "ogg", label: "OGG", lossless: false },
    { value: "wav", label: "WAV", lossless: true },
  ];
  const KBPS: Record<string, { def: number; list: number[] }> = {
    mp3: { def: 320, list: [128, 192, 256, 320] },
    m4a: { def: 256, list: [128, 192, 256, 320] },
    opus: { def: 160, list: [96, 128, 160, 192] },
    ogg: { def: 192, list: [128, 192, 256, 320] },
  };
  let format = FORMATS.some((f) => f.value === saved.format) ? (saved.format as string) : "flac";
  let kbps = typeof saved.kbps === "number" ? saved.kbps : 0;
  let secure = saved.secure !== false;
  let single = !!saved.single;
  $: lossless = FORMATS.find((f) => f.value === format)?.lossless ?? true;
  $: kbpsList = KBPS[format]?.list ?? [];
  $: if (!lossless && !kbpsList.includes(kbps)) kbps = KBPS[format]?.def ?? 0;
  $: kbpsOptions = kbpsList.map((k) => ({ value: k, label: `${k} kbps` }));

  let album = "";
  let artist = "";
  let year: number | null = null;
  let titles: Record<number, string> = {};
  let trackArtists: Record<number, string> = {};
  let selected = new Set<number>();
  let releases: engine.BrainzRelease[] = [];
  let releaseId = "";
  let looking = false;
  let lookMsg = "";
  let cover = "";

  function resetAudio() {
    album = "";
    artist = "";
    year = null;
    titles = {};
    trackArtists = {};
    selected = new Set();
    releases = [];
    releaseId = "";
    lookMsg = "";
    cover = "";
  }
  function initAudio(a: engine.AudioDisc) {
    album = a.album;
    artist = a.artist;
    titles = Object.fromEntries(a.tracks.map((x) => [x.number, x.title]));
    trackArtists = Object.fromEntries(a.tracks.map((x) => [x.number, x.artist]));
    selected = new Set(a.tracks.map((x) => x.number));
  }
  function flip(n: number) {
    if (selected.has(n)) selected.delete(n);
    else selected.add(n);
    selected = new Set(selected);
  }
  $: audioNumbers = info?.audio?.tracks.map((x) => x.number) ?? [];
  $: allOn = audioNumbers.length > 0 && selected.size === audioNumbers.length;
  const toggleAll = () => (selected = allOn ? new Set() : new Set(audioNumbers));
  const some = (node: HTMLInputElement, on: boolean) => {
    node.indeterminate = on;
    return { update: (v: boolean) => (node.indeterminate = v) };
  };

  async function lookup() {
    const a = info?.audio;
    if (!a?.disc_id || looking) return;
    looking = true;
    lookMsg = "";
    try {
      releases = await engine.discLookup(a.disc_id, a.toc ?? "");
      if (!releases.length) lookMsg = tr("MusicBrainz non coñece este disco: escribe os nomes á man.");
      else {
        releaseId = releases[0].id;
        applyRelease(releaseId);
      }
    } catch (e) {
      lookMsg = errText(e);
    } finally {
      looking = false;
    }
  }
  async function applyRelease(id: string | number) {
    releaseId = String(id);
    const r = releases.find((x) => x.id === releaseId);
    if (!r) return;
    album = r.album;
    artist = r.artist;
    year = r.year;
    for (const tk of r.tracks) {
      if (tk.number in titles) {
        titles[tk.number] = tk.title;
        trackArtists[tk.number] = tk.artist && tk.artist !== r.artist ? tk.artist : "";
      }
    }
    titles = { ...titles };
    trackArtists = { ...trackArtists };
    cover = "";
    if (r.has_cover) {
      try {
        const p = await engine.discCover(r.id);
        if (releaseId === r.id) cover = p;
      } catch {
        // sen portada: non pasa nada
      }
    }
  }
  $: releaseOptions = releases.map((r) => ({ value: r.id, label: `${r.artist} – ${r.album}${r.year ? ` (${r.year})` : ""}` }));
  const hhmm = (s: number) => formatClock(s, 0);

  // ---- DVD
  let dvdFormat = saved.dvdFormat === "mkv" ? "mkv" : "mp4";
  let codec = saved.codec === "h265" ? "h265" : "h264";
  let crf = typeof saved.crf === "number" ? saved.crf : 23;
  let deinterlace = saved.deinterlace !== false;
  let picked = new Set<number>();
  let audioLang = "";
  let subLang = "";

  function resetDvd() {
    picked = new Set();
    audioLang = "";
    subLang = "";
  }
  /** Que títulos van marcados de primeiras: se un manda (unha película), só el; se non (un disco gravado con varios vídeos), todos os que non son un anaco solto. */
  function initDvd(d: engine.DvdInfo) {
    const main = [...d.titles].sort((a, b) => b.seconds - a.seconds)[0];
    const real = d.titles.filter((x) => x.seconds >= 20);
    const total = real.reduce((a, x) => a + x.seconds, 0);
    picked = new Set(!main ? [] : real.length > 1 && main.seconds < total * 0.8 ? real.map((x) => x.number) : [main.number]);
  }
  $: mainTitle = info?.dvd ? [...info.dvd.titles].sort((a, b) => b.seconds - a.seconds)[0]?.number : undefined;
  function flipTitle(n: number) {
    if (picked.has(n)) picked.delete(n);
    else picked.add(n);
    picked = new Set(picked);
  }
  $: titleNumbers = info?.dvd?.titles.map((x) => x.number) ?? [];
  $: allTitles = titleNumbers.length > 0 && picked.size === titleNumbers.length;
  const toggleTitles = () => (picked = allTitles ? new Set() : new Set(titleNumbers));

  // Idiomas: os DVD dan «es» ou «spa» segundo o disco; aquí xúntanse polo código de dúas letras.
  const TWO: Record<string, string> = { spa: "es", eng: "en", glg: "gl", cat: "ca", eus: "eu", baq: "eu", fra: "fr", fre: "fr", deu: "de", ger: "de", ita: "it", por: "pt", jpn: "ja", zho: "zh", chi: "zh", rus: "ru", kor: "ko", nld: "nl", dut: "nl", swe: "sv", nor: "no", dan: "da", fin: "fi", pol: "pl", tur: "tr", ara: "ar", heb: "he", ell: "el", gre: "el", ces: "cs", cze: "cs", hun: "hu", ron: "ro", rum: "ro", ukr: "uk", hin: "hi", tha: "th" };
  const two = (c: string) => (c.length === 3 ? (TWO[c.toLowerCase()] ?? c.toLowerCase()) : c.toLowerCase());
  function langName(c: string): string {
    if (!c) return tr("Sen idioma");
    try {
      const n = new Intl.DisplayNames([$lang], { type: "language" }).of(two(c));
      if (n && n.toLowerCase() !== two(c)) return n.charAt(0).toUpperCase() + n.slice(1);
    } catch {
      // idioma descoñecido para o sistema
    }
    return c.toUpperCase();
  }
  /** Idiomas de son ou subtítulos que hai nos títulos elixidos (ou en todos, se non hai ningún). */
  function langsOf(kind: "audio" | "subs", _info: engine.DiscInfo | null, _picked: Set<number>): string[] {
    const ts = (info?.dvd?.titles ?? []).filter((x) => !picked.size || picked.has(x.number));
    const out: string[] = [];
    for (const x of ts) for (const s of x[kind]) if (s.lang && !out.includes(two(s.lang))) out.push(two(s.lang));
    return out;
  }
  $: audioLangs = langsOf("audio", info, picked);
  $: subLangs = langsOf("subs", info, picked);
  $: audioChoices = dvdFormat === "mp4" ? audioLangs.map((l) => ({ value: l, label: langName(l) })) : [{ value: "", label: $t("Todos") }, ...audioLangs.map((l) => ({ value: l, label: langName(l) }))];
  $: subChoices = dvdFormat === "mp4" ? [{ value: "", label: $t("Ningún") }, ...subLangs.map((l) => ({ value: l, label: langName(l) }))] : [{ value: "", label: $t("Ningún") }, ...(subLangs.length > 1 ? [{ value: "*", label: $t("Todos") }] : []), ...subLangs.map((l) => ({ value: l, label: langName(l) }))];
  $: if (dvdFormat === "mp4" && audioLangs.length && !audioLangs.includes(audioLang)) audioLang = audioLangs[0];
  $: if (dvdFormat === "mkv" && audioLang && !audioLangs.includes(audioLang)) audioLang = "";
  $: if (subLang && subLang !== "*" && !subLangs.includes(subLang)) subLang = "";
  $: if (subLang === "*" && (dvdFormat === "mp4" || subLangs.length < 2)) subLang = "";
  $: videoLevels = VIDEO_LEVELS.map((l) => ({ id: String(l.crf), label: $t(l.label), detail: `CRF ${l.crf}`, hint: $t(l.hint), values: { crf: l.crf } }));

  // ---- instalar o que falta
  const needDvd: Need[] = [{ kind: "tool", id: "ffmpegfull" }];
  $: needsFull = !!info?.needs_ffmpeg && missingOf(needDvd, $tools).length > 0;
  // Cando se instala o FFmpeg completo, o disco léese outra vez.
  $: if (info?.needs_ffmpeg && $tools?.ffmpegfull) void load();
  // Protegido só se os sectores do vídeo van cifrados de verdade; un disco que non se le por outra causa non é «protexido».
  $: needsCss = !!info && info.kind === "dvd" && !needsFull && info.css;
  $: unreadable = !!info?.dvd && !info.dvd.readable && !needsCss;
  /** VLC é un reprodutor libre e legal que leva a biblioteca: abre a súa páxina oficial e, unha vez instalado, a app úsao soa. */
  const getVlc = () => engine.openUrl("https://www.videolan.org/vlc/download-windows.html").catch(() => toast(tr("A ligazón non se abriu."), { kind: "warn" }));
  async function openCss() {
    await engine.discOpenCssFolder().catch(() => {});
  }

  // ---- copiar
  async function startDir(kind: "audio" | "dvd" | "iso" | "files") {
    const base = await (kind === "audio" ? audioDir() : kind === "dvd" ? videoDir() : downloadDir()).catch(() => "");
    // Unha unidade non se pode gardar «ao carón»: vai ao cartafol de música, vídeos ou descargas. Unha imaxe ou un cartafol, ao seu carón.
    const drive = /^[A-Za-z]:\\?$/.test(source);
    return askDir(drive && base ? await join(base, "x") : source, base || undefined);
  }

  async function runAudio() {
    const a = info?.audio;
    if (!a || !selected.size || $busy) return;
    const dir = await startDir("audio");
    if (!dir) return;
    const options: engine.RipOptions = {
      format,
      kbps: lossless ? 0 : kbps,
      tracks: [...selected].sort((x, y) => x - y),
      meta: a.tracks.map((x) => ({ number: x.number, title: titles[x.number] ?? "", artist: trackArtists[x.number] ?? "" })),
      album: album.trim(),
      artist: artist.trim(),
      year,
      genre: "",
      secure,
      single,
      cover: cover || null,
    };
    const name = [artist.trim(), album.trim()].filter(Boolean).join(" - ") || info!.label;
    await go(name, async () => {
      const r = await engine.discRipAudio(source, dir, options);
      for (const p of r.outputs) outputHook.fn?.(p);
      let text = `${listo()} ${tr("{n} {n:pista|pistas}", { n: options.tracks.length })} · ${formatBytes(r.bytes_written)}`;
      if (r.stats.lost) text += `\n${tr("{n} {n:sector|sectores} sen ler: quedaron en silencio.", { n: r.stats.lost })}`;
      if (r.stats.unstable) text += `\n${tr("{n} {n:anaco|anacos} non saíron iguais dúas veces: se hai cortes, limpa o disco e volve copialo.", { n: r.stats.unstable })}`;
      return { text, files: r.outputs.filter((p) => !/\.cue$/i.test(p)) };
    });
  }

  async function runDvd() {
    const d = info?.dvd;
    if (!d || !picked.size || $busy) return;
    const dir = await startDir("dvd");
    if (!dir) return;
    const mp4 = dvdFormat === "mp4";
    const options: engine.DvdOptions = {
      format: dvdFormat,
      codec,
      hw: "cpu",
      speed: "medium",
      crf,
      audio_kbps: 192,
      audio_langs: audioLang ? [audioLang] : [],
      sub_langs: mp4 ? [] : subLang === "*" ? subLangs : subLang ? [subLang] : [],
      burn_lang: mp4 ? subLang : "",
      deinterlace,
      name: ownName(),
      title_names: Object.fromEntries([...picked].map((n) => [n, (titleNames[n] ?? "").trim()]).filter(([, v]) => v)),
    };
    const list = [...picked].sort((x, y) => x - y);
    await go(ownName(), async () => {
      const r = await engine.discRipDvd(source, dir, list, options);
      for (const p of r.outputs) outputHook.fn?.(p);
      let text = `${listo()} ${tr("{n} {n:título|títulos}", { n: r.outputs.length })} · ${formatBytes(r.bytes_written)}`;
      if (r.locked) text += `\n${tr("O disco ía cifrado e non hai libdvdcss: se o vídeo sae roto, falta a biblioteca.")}`;
      for (const s of r.short) text += `\n${tr("O título {n} sae con {got} e o disco di {expected}: pode faltar o final.", { n: s.number, got: hhmm(s.got), expected: hhmm(s.expected) })}`;
      return { text, files: r.outputs };
    });
  }

  /** Os ficheiros elixidos do disco entran na lista como calquera outro. */
  async function addDiscFiles() {
    const list = (files ?? []).filter((f) => pickedFiles.has(f.path)).map((f) => f.path);
    if (!list.length) {
      toast(tr("Non hai ficheiros neste disco."), { kind: "warn" });
      return;
    }
    dialog.set(null);
    await addPaths(list);
  }
  function flipFile(p: string) {
    if (pickedFiles.has(p)) pickedFiles.delete(p);
    else pickedFiles.add(p);
    pickedFiles = new Set(pickedFiles);
  }
  $: allFiles = !!files?.length && pickedFiles.size === files.length;
  const toggleFiles = () => (pickedFiles = allFiles ? new Set() : new Set(files?.map((f) => f.path) ?? []));
  $: filesBytes = (files ?? []).filter((f) => pickedFiles.has(f.path)).reduce((a, f) => a + f.size, 0);

  /** Copia os ficheiros elixidos do disco a un cartafol novo, coa mesma estrutura, e di cales non saíron enteiros. */
  async function runFiles() {
    const list = (files ?? []).filter((f) => pickedFiles.has(f.path)).map((f) => f.path);
    if (!list.length || $busy) return;
    const dir = await startDir("files");
    if (!dir) return;
    await go(ownName(), async () => {
      const r = await engine.discCopyFiles(source, dir, ownName(), list);
      let text = `${listo()} ${tr("{n} {n:ficheiro|ficheiros}", { n: r.outputs.length })} · ${formatBytes(r.bytes_written)}`;
      for (const p of r.problems.slice(0, 5)) {
        text += `\n${p.missing ? tr("«{name}» non se puido ler e non está na copia.", { name: p.name }) : tr("«{name}» ten {n} {n:sector|sectores} sen ler: pode estar estragado.", { name: p.name, n: p.lost })}`;
      }
      if (r.problems.length > 5) text += `\n${tr("E {n} {n:ficheiro|ficheiros} máis con problemas.", { n: r.problems.length - 5 })}`;
      return { text, files: [] };
    });
  }

  async function runIso() {
    if (!info?.can_copy_iso || $busy) return;
    const dir = await startDir("iso");
    if (!dir) return;
    await go(ownName(), async () => {
      const r = await engine.discCopyIso(source, dir, ownName());
      outputHook.fn?.(r.output);
      let text = `${listo()} ${fileNameOf(r.output)} · ${formatBytes(r.bytes_written)}`;
      if (r.lost) text += `\n${tr("{n} {n:sector|sectores} sen ler: quedaron a cero.", { n: r.lost })}`;
      if (info?.kind === "dvd") text += `\n${tr("Solta o ISO na app para pasalo a MP4.")}`;
      return { text, files: [] };
    });
  }

  /** Pecha a xanela e o traballo segue en procesos; o que sae entra na lista de ficheiros. */
  async function go(title: string, work: () => Promise<{ text: string; files: string[] }>) {
    let files: string[] = [];
    trasnoLeave.set({ ticket: $t("Copiando…") });
    dialog.set(null);
    await job.run(
      TRASNO.traballando,
      fallo("editando"),
      async () => {
        const r = await work();
        files = r.files;
        return r.text;
      },
      title,
      [],
    );
    if (files.length) await addPaths(files);
  }

  $: audioCount = selected.size;
  $: dvdCount = picked.size;
  $: totalBytes = info?.bytes ? formatBytes(info.bytes) : "";
  /** Se o disco ten unha lista de pistas ou títulos: a xanela de fóra ponse máis ancha. */
  export let wide = false;
  $: wide = !!info && !opening && ((info.kind === "audio" && !!info.audio) || (info.kind === "dvd" && !!info.dvd && info.dvd.titles.length > 1) || (info.kind === "data" && !!files?.length));
</script>

  <div class="form" class:wide data-testid="disc-dialog">
    <div class="top">
      <SelectField label={$t("Disco")} value={source} options={sourceOptions} on:change={(e) => pick(e.detail)} />
      <div class="row">
        <button class="btn" on:click={refresh} disabled={$busy} data-testid="disc-refresh">{$t("Actualizar")}</button>
        <button class="btn" on:click={chooseImage} disabled={$busy} data-testid="disc-image">{$t("Elixir imaxe…")}</button>
        <button class="btn" on:click={chooseFolder} disabled={$busy}>{$t("Elixir cartafol…")}</button>
      </div>

      {#if opening}
        <p class="status muted" role="status">{$t("Lendo o disco…")}</p>
      {:else if openErr}
        <p class="status warn selectable" role="alert">{openErr}</p>
      {:else if info}
        <div class="card" data-testid="disc-info">
          <strong class="title">{info.label}</strong>
          <span class="facts muted">
            {#if info.kind === "audio" && info.audio}
              {[$t("CD de audio"), tr("{n} {n:pista|pistas}", { n: info.audio.tracks.length }), hhmm(info.audio.tracks.reduce((a, x) => a + x.seconds, 0))].join(" · ")}
            {:else if info.kind === "dvd"}
              {[$t("DVD de vídeo"), info.dvd ? tr("{n} {n:título|títulos}", { n: info.dvd.titles.length }) : "", totalBytes].filter(Boolean).join(" · ")}
            {:else}
              {[$t("Disco de datos"), totalBytes].filter(Boolean).join(" · ")}
            {/if}
          </span>
        </div>
      {/if}

      {#if info && !opening && (info.kind === "dvd" || info.kind === "data")}
        <TextField label={$t("Nome")} bind:value={discName} placeholder={info.label} disabled={$busy} hint={info.kind === "dvd" && picked.size > 1 ? $t("Nome do cartafol. Cada título pode ter o seu.") : $t("Co que se garda a copia.")} />
      {/if}

      {#if info?.kind === "audio" && info.audio}
        <div class="meta">
          <TextField label={$t("Álbum")} bind:value={album} disabled={$busy} />
          <TextField label={$t("Artista")} bind:value={artist} disabled={$busy} />
          <NumberField label={$t("Ano")} bind:value={year} min={1900} max={2100} placeholder="—" def={null} disabled={$busy} />
          {#if info.audio.disc_id}
            <div class="row">
              <button class="btn" on:click={lookup} disabled={looking || $busy} data-testid="disc-lookup">{looking ? $t("Buscando…") : $t("Buscar os nomes en internet")}</button>
            </div>
          {/if}
          {#if releases.length > 1}
            <SelectField label={$t("Edición")} value={releaseId} options={releaseOptions} on:change={(e) => applyRelease(e.detail)} />
          {/if}
          {#if lookMsg}<p class="status muted selectable">{lookMsg}</p>{/if}
          {#if cover}<img class="cover" src={convertFileSrc(cover)} alt="" />{/if}
        </div>
      {/if}
    </div>

    {#if wide && info}
      <div class="side">
        <div class="list" data-testid="disc-list">
          {#if info.kind === "audio" && info.audio}
            <label class="all"><input type="checkbox" checked={allOn} use:some={selected.size > 0 && !allOn} on:change={toggleAll} /> <span>{tr("{n} de {m} {m:pista|pistas}", { n: selected.size, m: audioNumbers.length })}</span></label>
            <ul class="scrollbar-thin">
              {#each info.audio.tracks as tk (tk.number)}
                <li>
                  <input type="checkbox" checked={selected.has(tk.number)} on:change={() => flip(tk.number)} aria-label={tr("Pista {n}", { n: tk.number })} />
                  <span class="num">{tk.number}</span>
                  <input class="name edit" type="text" bind:value={titles[tk.number]} placeholder={tr("Pista {n}", { n: tk.number })} aria-label={tr("Título da pista {n}", { n: tk.number })} disabled={$busy} />
                  <span class="dur muted">{hhmm(tk.seconds)}</span>
                </li>
              {/each}
            </ul>
          {:else if info.kind === "data" && files}
            <label class="all"><input type="checkbox" checked={allFiles} use:some={pickedFiles.size > 0 && !allFiles} on:change={toggleFiles} /> <span>{tr("{n} de {m} {m:ficheiro|ficheiros}", { n: pickedFiles.size, m: files.length })}{filesBytes ? ` · ${formatBytes(filesBytes)}` : ""}</span></label>
            <ul class="scrollbar-thin" data-testid="disc-file-list">
              {#each files as f (f.path)}
                <li>
                  <label>
                    <input type="checkbox" checked={pickedFiles.has(f.path)} on:change={() => flipFile(f.path)} />
                    <span class="name" title={f.name}>{f.name}</span>
                    <span class="dur muted">{formatBytes(f.size)}</span>
                  </label>
                </li>
              {/each}
            </ul>
          {:else if info.dvd}
            <label class="all"><input type="checkbox" checked={allTitles} use:some={picked.size > 0 && !allTitles} on:change={toggleTitles} /> <span>{tr("{n} de {m} {m:título|títulos}", { n: picked.size, m: titleNumbers.length })}</span></label>
            <ul class="scrollbar-thin">
              {#each info.dvd.titles as ti (ti.number)}
                <li>
                  <label>
                    <input type="checkbox" checked={picked.has(ti.number)} on:change={() => flipTitle(ti.number)} />
                    <span class="num">{ti.number}</span>
                    <span class="name">{tr("Título {n}", { n: ti.number })}{ti.number === mainTitle ? ` · ${tr("principal")}` : ""} <span class="muted">· {tr("{n} {n:capítulo|capítulos}", { n: ti.chapters })} · {ti.width}×{ti.height}</span></span>
                    <span class="dur muted">{hhmm(ti.seconds)}</span>
                  </label>
                  {#if picked.has(ti.number)}
                    <input class="edit own" type="text" bind:value={titleNames[ti.number]} placeholder={picked.size > 1 ? `${ownName()} - ${tr("Título {n}", { n: String(ti.number).padStart(2, "0") })}` : ownName()} aria-label={tr("Nome do título {n}", { n: ti.number })} disabled={$busy} />
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
    {/if}

    <div class="opts">
      {#if info?.kind === "audio" && info.audio}
        <SelectField label={$t("Formato")} bind:value={format} options={FORMATS.map((f) => ({ value: f.value, label: f.lossless ? `${f.label} (${$t("sen perdas")})` : f.label }))} def="flac" />
        {#if !lossless}
          <SelectField label={$t("Calidade")} bind:value={kbps} options={kbpsOptions} def={KBPS[format]?.def} hint={$t("Un bitrate máis alto pesa máis e soa máis fiel.")} />
        {/if}
        <Toggle label={$t("Lectura segura")} bind:checked={secure} hint={$t("Le cada anaco ata que dúas lecturas coinciden. Tarda máis pero detecta discos riscados.")} disabled={$busy} />
        <Toggle label={$t("Un só ficheiro e CUE")} bind:checked={single} hint={$t("O disco enteiro nun ficheiro, cunha folla CUE que marca onde empeza cada pista. Copia todas as pistas elixidas.")} disabled={$busy} />
        <button class="btn primary block" on:click={runAudio} disabled={!audioCount || $busy} data-testid="disc-go">
          {audioCount === 1 ? $t("Copiar 1 pista") : tr("Copiar {n} {n:pista|pistas}", { n: audioCount })}
        </button>
      {:else if info?.kind === "dvd"}
        {#if needsFull}
          <ExtensionGate needs={needDvd} />
        {:else}
          {#if needsCss}
            <div class="css" data-testid="disc-css">
              <p>{$t("Este DVD ten protección (CSS). Téntase copiar igual; se sae roto, instala VLC (a app usa a súa biblioteca) ou pon libdvdcss-2.dll (64 bits) neste cartafol:")}</p>
              <p class="path selectable">{info.dvd?.css_folder ?? ""}</p>
              <div class="row">
                <button class="btn primary" on:click={getVlc} data-testid="disc-vlc">{$t("Descargar VLC")}</button>
                <button class="btn" on:click={openCss}>{$t("Abrir o cartafol")}</button>
                <button class="btn" on:click={load}>{$t("Comprobar de novo")}</button>
              </div>
              <p class="muted small">{$t("Usar un disco protexido é responsabilidade de quen o usa, segundo os termos da aplicación.")}</p>
            </div>
          {/if}
          {#if info.problem}
            <p class="status warn selectable" role="alert">{errText(info.problem)}</p>
          {:else if unreadable}
            <p class="status warn" role="alert">{$t("Este DVD non se le. Limpa o disco e volve tentalo.")}</p>
          {/if}
          {#if info.dvd}
            <Segmented label={$t("Formato")} options={[{ value: "mp4", label: "MP4" }, { value: "mkv", label: "MKV" }]} bind:value={dvdFormat} info={$t("MP4 sae listo para ver en calquera sitio e pesa moito menos. MKV deixa o vídeo e o son tal cal están no disco.")} />
            {#if dvdFormat === "mp4"}
              <Segmented label={$t("Códec")} options={[{ value: "h264", label: "H.264" }, { value: "h265", label: "H.265" }]} bind:value={codec} info={$t("H.264 abre en todas partes; H.265 pesa menos a igual calidade.")} />
              <Levels label={$t("Nivel de calidade")} levels={videoLevels} values={{ crf }} on:apply={(e) => (crf = e.detail.crf)} />
              <Slider label={$t("Calidade (CRF)")} min={18} max={40} bind:value={crf} def={23} />
              <Toggle label={$t("Desentrelazar")} bind:checked={deinterlace} hint={$t("Quita as liñas de peine do vídeo entrelazado, típico dos DVD. Só actúa nas imaxes que o necesitan.")} disabled={$busy} />
            {/if}
            {#if audioLangs.length > 1}
              <SelectField label={$t("Son")} bind:value={audioLang} options={audioChoices} />
            {/if}
            {#if subChoices.length > 1}
              <SelectField label={dvdFormat === "mp4" ? $t("Subtítulos na imaxe") : $t("Subtítulos")} bind:value={subLang} options={subChoices} hint={dvdFormat === "mp4" ? $t("Queimar pon o subtítulo dentro da imaxe: non se pode quitar despois.") : undefined} />
            {/if}
            <button class="btn primary block" on:click={runDvd} disabled={!dvdCount || $busy} data-testid="disc-go">
              {dvdCount === 1 ? $t("Pasar 1 título") : tr("Pasar {n} {n:título|títulos}", { n: dvdCount })}
            </button>
          {/if}
        {/if}
        {#if files?.length}
          <button class="btn block" on:click={addDiscFiles} disabled={$busy} data-testid="disc-files">{tr("Engadir {n} {n:ficheiro|ficheiros} máis do disco", { n: files.length })}</button>
        {/if}
        {#if info.can_copy_iso && !needsFull}
          <button class="btn block" on:click={runIso} disabled={$busy} data-testid="disc-iso">{$t("Copiar o disco a un ISO")}</button>
        {/if}
      {:else if info?.kind === "data"}
        {#if isDrive(source)}
          {#if files === null}
            <p class="status muted" role="status">{$t("Lendo o disco…")}</p>
          {:else if files.length}
            <button class="btn primary block" on:click={runFiles} disabled={$busy || !pickedFiles.size} data-testid="disc-copy-files">{tr("Copiar {n} {n:ficheiro|ficheiros}", { n: pickedFiles.size })}</button>
            <button class="btn block" on:click={addDiscFiles} disabled={$busy || !pickedFiles.size} data-testid="disc-files">{$t("Engadir á lista")}</button>
          {:else}
            <p class="status muted">{$t("Non hai ficheiros neste disco.")}</p>
          {/if}
        {/if}
        {#if info.can_copy_iso}
          <button class="btn block" class:primary={!isDrive(source)} on:click={runIso} disabled={$busy} data-testid="disc-go">{$t("Gardar como ISO")}</button>
        {:else}
          <p class="status muted">{$t("Esta imaxe é un disco de datos: xa é un ISO.")}</p>
        {/if}
      {/if}
    </div>
  </div>

<style>
  .form { display: grid; grid-template-columns: minmax(0, 1fr); grid-template-areas: "top" "side" "opts"; gap: 0.85rem; width: 100%; }
  .form.wide { grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr); grid-template-areas: "top side" "opts side"; grid-template-rows: auto 1fr; column-gap: 1.1rem; }
  .top, .opts { display: flex; flex-direction: column; gap: 0.85rem; min-width: 0; }
  .top { grid-area: top; }
  .opts { grid-area: opts; }
  .side { grid-area: side; position: relative; min-width: 0; min-height: 0; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; }
  .status { margin: 0; font-size: var(--fs-md); }
  .warn { color: var(--accent-pdf); }
  .small { font-size: var(--fs-sm); margin: 0; }
  .card { display: flex; flex-direction: column; gap: 0.3rem; padding: 0.7rem 0.8rem; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); min-width: 0; }
  .title { font-size: var(--fs-md); line-height: 1.35; overflow-wrap: anywhere; }
  .facts { font-size: var(--fs-sm); }
  .meta { display: flex; flex-direction: column; gap: 0.6rem; }
  .cover { width: 7.5rem; height: 7.5rem; object-fit: cover; border-radius: var(--radius-sm); background: var(--bg-hover); }
  .css { display: flex; flex-direction: column; gap: 0.6rem; padding: 0.7rem 0.8rem; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); }
  .css p { margin: 0; font-size: var(--fs-md); }
  .path { font-family: var(--font-mono, monospace); font-size: var(--fs-sm); overflow-wrap: anywhere; }
  .list { display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); min-height: 0; overflow: hidden; }
  .wide .side { min-height: 16rem; }
  .wide .list { position: absolute; inset: 0; }
  .wide ul { flex: 1; min-height: 0; max-height: none; }
  .all { display: flex; align-items: center; gap: 0.5rem; padding: 0.5rem 0.7rem; font-size: var(--fs-md); font-weight: var(--fw-medium); border-bottom: 1px solid var(--border); cursor: pointer; }
  ul { list-style: none; margin: 0; padding: 0.2rem 0; max-height: 9.5rem; overflow-y: auto; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.55rem; padding: 0.25rem 0.7rem; font-size: var(--fs-md); }
  li label { display: flex; align-items: center; gap: 0.55rem; flex: 1; min-width: 0; cursor: pointer; }
  li:hover { background: var(--bg-hover); }
  input[type="checkbox"] { flex: none; }
  .num { flex: none; min-width: 1.6rem; text-align: right; color: var(--text-faint); font-size: var(--fs-sm); font-variant-numeric: tabular-nums; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .edit { padding: 0.15rem 0.4rem; }
  .own { flex: 1 1 100%; margin-left: 3.1rem; min-width: 0; }
  .dur { flex: none; font-size: var(--fs-sm); font-variant-numeric: tabular-nums; }
  @media (max-width: 820px) {
    .form.wide { grid-template-columns: minmax(0, 1fr); grid-template-areas: "top" "side" "opts"; grid-template-rows: none; }
    .wide .side { min-height: 0; }
    .wide .list { position: static; }
    .wide ul { flex: none; max-height: 12rem; }
  }
</style>
