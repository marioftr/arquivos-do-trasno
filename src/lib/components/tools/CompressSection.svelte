<script lang="ts">
  import InfoTip from "../ui/InfoTip.svelte";
    import { errText } from "../../errors";
  import { onMount, onDestroy } from "svelte";
  import { get } from "svelte/store";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { join } from "@tauri-apps/api/path";
  import * as engine from "../../engine";
  import { claim } from "../../claim";
  import { videoDar, viewUrl, type FileEntry } from "../../files";
  import { cutoutView } from "../../transparency";
  import { fileNameOf, formatBytes, withExtension, TRASNO, fallo, sameFormat, cannotSaveNotice, noCompressionNotice, animatedNotice, readOnlyLabel } from "../../formats";
  import LockNote from "../ui/LockNote.svelte";
  import { t, tr } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob, runPool } from "../../job";
  import { savedProfiles, workersFor, lastVideoProfile } from "../../settings";
  import { PROFILES, profileValues } from "../../videoProfiles";
  import { toast } from "../../toasts";
  import { samePath, askPath, askDir, batchName } from "./shared";
  import Icon from "../Icon.svelte";
  import Slider from "../ui/Slider.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import NumberField from "../ui/NumberField.svelte";
  import PhotoMeta from "../ui/PhotoMeta.svelte";
  import SelectField from "../ui/SelectField.svelte";
  import Segmented from "../ui/Segmented.svelte";
  import { IMAGE_LEVELS, VIDEO_LEVELS } from "../../levels";
  import Levels from "../ui/Levels.svelte";
  import JobStatus from "../ui/JobStatus.svelte";
  import BatchName from "../ui/BatchName.svelte";

  export let selection: FileEntry[];
  export let category: "imaxe" | "video";

  const multi = selection.length > 1;
  const first = selection[0];
  const isImage = category === "imaxe";

  const HEIGHTS = [0, 1080, 720, 480, 360];

  // Perfís de saída para vídeo: cada un fixa a calidade e os axustes de compatibilidade.
  // `deinterlace`: 0 non, 1 só se está entrelazado, 2 sempre (cadencia dobre, como facía o DV orixinal).
  // Un vídeo novo arranca co último perfil que se usou (e, sen ningún, con «Universal»): non hai que elixilo cada vez.
  const initialProfile = isImage ? "custom" : (() => {
    const last = get(lastVideoProfile);
    return last && last !== "custom" && profileValues(last) ? last : "universal";
  })();
  const base = profileValues(initialProfile) ?? PROFILES.custom.v;
  // Opcións segundo a orientación do vídeo: en vertical, as proporcións «de pé».
  $: portrait = !!first && (first as any).width && (first as any).height ? (first as any).height > (first as any).width : false;
  $: DARS = portrait ? ["", "3/4", "9/16", "1/1"] : ["", "4/3", "16/9", "21/9"];
  const UNITS = [
    { id: "KB", mult: 1024 },
    { id: "MB", mult: 1024 ** 2 },
    { id: "GB", mult: 1024 ** 3 },
  ];

  const form = createForm({
    mode: "quality" as "quality" | "bitrate" | "size",
    quality: 75,
    pngQuality: 100,
    maxSide: null as number | null,
    profile: initialProfile,
    deinterlace: base.deinterlace,
    compat: base.compat,
    dar: "",
    codec: base.codec,
    preset: base.preset,
    encoder: base.encoder,
    twoPass: base.twoPass,
    crf: base.crf,
    maxHeight: base.maxHeight,
    audioKbps: base.audioKbps,
    videoKbps: 2000,
    sizeValue: 10,
    unit: "MB",
    keepMeta: true,
    keepGps: true,
    nameTpl: `{nome}${tr("-comprimido")}`,
  }, `comprimir2-${category}`, "compress|" + selection.map((f) => f.path).join("|"));
  $: videoDar.set(isImage ? "" : v.dar ?? "");
  const own = claim("videoDar");
  onDestroy(() => own.release(() => videoDar.set("")));
  onMount(() => {
    return useForm(form);
  });

  const job = createJob();
  const busy = job.busy;
  let estimating = false;
  let estimate: number | null = null;
  let results: { name: string; state: "agarda" | "feito" | "erro"; text?: string }[] = [];

  // Se os axustes xa non son os do perfil, pasa a «Personalizado». Faise despois desta volta (non dentro dela): se non, `v` quedaba co perfil vello.
  const leaveProfileIfChanged = () => {
    const f = get(form);
    if (isImage || f.profile === "custom") return;
    const want = valuesOf(f.profile);
    if (!want || keyOf(f) !== keyOf({ ...f, ...want })) form.update((x) => ({ ...x, profile: "custom" }));
  };
  $: if (!isImage && $form) queueMicrotask(leaveProfileIfChanged);
  $: v = $form;
  // Cada formato ten a súa calidade: en PNG, 100 é sen perdas (por defecto) e menos reduce a paleta de cores.
  const isPngExt = (ext: string) => engine.compressExt(ext) === "png";
  // O resultado mantén sempre o formato do orixinal (para cambiar de formato está Converter). Hai ficheiros que non se poden
  // comprimir así: formatos sen compresión propia (BMP, TIFF…), que só se saben ler (HEIC…) e imaxes animadas que non son GIF.
  let animatedPaths = new Set<string>();
  $: void checkAnimated(isImage ? selection : []);
  async function checkAnimated(list: FileEntry[]) {
    const found = new Set<string>();
    await Promise.all(
      list
        .filter((f) => ["webp", "png", "apng", "gif"].includes(f.ext.toLowerCase()))
        .map((f) => engine.imageIsAnimated(f.path).then((a) => a && found.add(f.path)).catch(() => {})),
    );
    if (list === selection || !isImage) animatedPaths = found;
  }
  const keepsFormat = (f: FileEntry) => engine.COMPRESS_KEEP.includes(f.ext.toLowerCase());
  const isBlocked = (f: FileEntry, anim: Set<string>) => isImage && (!keepsFormat(f) || (anim.has(f.path) && f.ext.toLowerCase() !== "gif"));
  $: blocked = selection.filter((f) => isBlocked(f, animatedPaths));
  $: usable = selection.filter((f) => !isBlocked(f, animatedPaths));
  $: allBlocked = isImage && usable.length === 0;
  function whyBlocked(f: FileEntry): string {
    if (!sameFormat(f.ext)) return cannotSaveNotice(f.ext, "comprimir");
    if (!keepsFormat(f)) return noCompressionNotice(f.ext);
    return animatedNotice(f.ext, "comprimir");
  }
  $: blockedText = blocked.length === 1 ? whyBlocked(blocked[0]) : tr("{n} {n:ficheiro|ficheiros} non se comprimen: ou o seu formato non ten compresión propia, ou só se saben ler, ou son imaxes animadas que non son GIF. Convérteos antes a PNG ou JPG na pestana Converter.", { n: blocked.length }) + " " + [...new Set(blocked.map((f) => f.ext.toUpperCase()))].join(", ");
  $: hasPng = isImage && usable.some((f) => isPngExt(f.ext));
  $: hasLossy = isImage && usable.some((f) => !isPngExt(f.ext));
  $: hasGif = isImage && usable.some((f) => f.ext.toLowerCase() === "gif");
  $: targetBytes = Math.max(1, Math.round((v.sizeValue || 1) * (UNITS.find((u) => u.id === v.unit)?.mult ?? 1)));
  $: paramsKey = `${v.mode}|${v.quality}|${v.pngQuality}|${v.maxSide}|${v.crf}|${v.maxHeight}|${v.audioKbps}|${v.videoKbps}|${v.deinterlace}|${v.compat}|${v.dar}|${v.codec}|${v.preset}|${v.encoder}`;
  $: invalidate(paramsKey);
  $: if (isImage && !multi && !allBlocked && v.mode === "quality") scheduleImageEstimate(paramsKey);

  // Ao escoller un perfil aplícanse os seus valores; despois pódese seguir afinando.
  // Os valores que definen un perfil. Se non coinciden cos do perfil elixido, o perfil pasa a «Personalizado».
  const keyOf = (f: any) => JSON.stringify([f.mode, f.crf, f.maxHeight, f.audioKbps, f.deinterlace, f.compat, f.dar, f.codec, f.preset, f.mode === "bitrate" ? [f.videoKbps, f.twoPass] : 0]);
  const valuesOf = profileValues;
  /** Elixe un perfil: cambia o perfil e os seus valores dunha soa vez. */
  function pickProfile(id: string) {
    if (isImage) return;
    form.update((f) => ({ ...f, ...(valuesOf(id) ?? {}), profile: id }));
    lastVideoProfile.set(id);
  }

  // ---- perfís gardados polo usuario
  let naming = false;
  let newName = "";
  function saveProfile() {
    const name = newName.trim();
    if (!name) return;
    const f = get(form);
    const id = Math.random().toString(36).slice(2, 9);
    savedProfiles.update((l) => [
      ...l,
      { id, name, v: { mode: f.mode === "bitrate" ? "bitrate" : "quality", crf: f.crf, videoKbps: f.videoKbps, maxHeight: f.maxHeight, audioKbps: f.audioKbps, deinterlace: f.deinterlace, compat: f.compat, dar: f.dar, codec: f.codec, preset: f.preset, encoder: f.encoder, twoPass: f.twoPass } },
    ]);
    form.update((x) => ({ ...x, profile: `user:${id}` }));
    toast(tr("Perfil «{name}» gardado.", { name }));
    naming = false;
    newName = "";
  }
  $: profileOptions = [
    ...Object.entries(PROFILES).map(([id, p]) => ({ value: id, label: $t(p.label) })),
    ...$savedProfiles.map((x) => ({ value: `user:${x.id}`, label: `★ ${x.name}` })),
  ];
  // A «i» do perfil explica cada perfil fixo, un por liña (Personalizado e os teus perfís non levan texto).
  // Cos perfís fixos (e os gardados) os axustes finos quedan recollidos: elixes o perfil e xa está. «Personalizado» ábreos.
  let advOpen = false;
  $: advanced = isImage || v.profile === "custom" || advOpen;
  $: profileSummary = [
    v.mode === "bitrate" ? `${v.videoKbps} kbps` : `CRF ${v.crf}`,
    v.maxHeight ? `${v.maxHeight}p` : $t("tamaño orixinal"),
    v.deinterlace ? $t("desentrelazado") : "",
    CODEC_NAMES[v.codec] ?? v.codec,
    v.encoder !== "cpu" ? encoderName(v.encoder, $t) : "",
  ].filter(Boolean).join(" · ");
  $: profilesTip = Object.values(PROFILES).filter((p) => p.hint).map((p) => `${$t(p.label)}: ${$t(p.hint ?? "")}`).join(String.fromCharCode(10));

  // Nivel de calidade con nome: só conta o valor dos formatos que hai na selección.
  $: imageValues = { ...(hasLossy ? { quality: v.quality } : {}), ...(hasPng ? { pngQuality: v.pngQuality } : {}) };
  $: imageLevels = IMAGE_LEVELS.map((l) => ({ id: l.id, label: $t(l.label), detail: `${l.q} %`, hint: $t(l.hint), values: { ...(hasLossy ? { quality: l.q } : {}), ...(hasPng ? { pngQuality: l.q } : {}) } }));
  $: videoLevels = VIDEO_LEVELS.map((l) => ({ id: String(l.crf), label: $t(l.label), detail: `CRF ${l.crf}`, hint: $t(l.hint), values: { crf: l.crf } }));

  // Códecs e codificadores que o equipo sabe usar (o procesador e, se hai, a GPU). Mentres se proban, só H.264 co procesador.
  const FALLBACK: engine.VideoEncoder[] = [{ codec: "h264", encoder: "cpu" }];
  let encoders: engine.VideoEncoder[] = FALLBACK;
  let probed = false;
  onMount(() => {
    if (isImage) return;
    void engine.videoEncoders().then((l) => {
      encoders = l.length ? l : FALLBACK;
      probed = true;
    });
  });
  const CODEC_NAMES: Record<string, string> = { h264: "H.264", h265: "H.265", av1: "AV1" };
  const encoderName = (id: string, tt: (k: string) => string) => (id === "nvenc" ? tt("GPU NVIDIA") : id === "qsv" ? tt("GPU Intel") : id === "amf" ? tt("GPU AMD") : tt("Procesador"));
  $: codecOptions = (["h264", "h265", "av1"] as const).filter((c) => encoders.some((e) => e.codec === c)).map((c) => ({ value: c, label: CODEC_NAMES[c] }));
  $: encoderOptions = encoders.filter((e) => e.codec === v.codec).map((e) => ({ value: e.encoder, label: encoderName(e.encoder, $t) }));
  // Un perfil gardado (ou un valor lembrado) pode pedir algo que este equipo non ten: volve ao que si.
  $: if (!isImage && probed) {
    if (!encoders.some((e) => e.codec === v.codec)) form.update((f) => ({ ...f, codec: "h264", encoder: "cpu" }));
    else if (!encoders.some((e) => e.codec === v.codec && e.encoder === v.encoder)) form.update((f) => ({ ...f, encoder: "cpu" }));
  }
  $: speedOptions = [
    { value: "fast", label: $t("Rápida") },
    { value: "medium", label: $t("Equilibrada") },
    { value: "slow", label: $t("Lenta") },
  ];
  // O procesador con H.264 ou H.265 é o único que sabe repartir o bitrate en dúas pasadas.
  $: canTwoPass = v.encoder === "cpu" && (v.codec === "h264" || v.codec === "h265");

  let lastKey = "";
  function invalidate(key: string) {
    if (key !== lastKey) {
      lastKey = key;
      estimate = null;
    }
  }

  // Vista previa no visor: o resultado de comprimir (nos formatos que o visor sabe amosar). «Ver orixinal» e «Comparar» miran o antes.
  const PREVIEWABLE = ["jpg", "jpeg", "png", "webp", "avif"];
  let original = false;
  let ready: string | null = null;
  let seq = 0;
  $: canPreview = isImage && !multi && !allBlocked && PREVIEWABLE.includes(first.ext.toLowerCase());
  $: if (!canPreview || v.mode !== "quality") ready = null;
  $: cutoutView.set(original ? null : ready);
  onDestroy(() => {
    clearTimeout(timer);
    cutoutView.set(null);
    if (canPreview) void engine.forgetPreviews(first.path).catch(() => {});
  });
  function hold(e: PointerEvent) {
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      // sen captura: vale igualmente ata soltar ou saír do botón
    }
    original = true;
  }

  let timer: ReturnType<typeof setTimeout>;
  function scheduleImageEstimate(key: string) {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        const q = isPngExt(first.ext) ? v.pngQuality : v.quality;
        if (canPreview) {
          const [path, bytes] = await engine.compressImagePreview(first.path, ++seq, { quality: q, maxSide: v.maxSide || undefined });
          if (key !== paramsKey) return;
          estimate = bytes;
          const url = await viewUrl(path);
          if (key === paramsKey) ready = url;
          return;
        }
        const bytes = await engine.estimateImage(first.path, first.ext.toLowerCase(), q, v.maxSide || undefined);
        if (key === paramsKey) estimate = bytes;
      } catch {
        estimate = null;
      }
    }, 350);
  }

  async function estimateVideo() {
    estimating = true;
    try {
      estimate = await engine.estimateVideo(first.path, v.crf, v.maxHeight || undefined, v.audioKbps, { deinterlace: v.deinterlace, compat: v.compat, dar: v.dar, codec: v.codec, preset: v.preset, encoder: v.encoder });
    } catch (e) {
      job.say(false, errText(e));
    } finally {
      estimating = false;
    }
  }

  const pct = (from: number, to: number) => (from > 0 ? `${to <= from ? "−" : "+"}${Math.abs(Math.round((1 - to / from) * 100))} %` : "");

  // Un vídeo con pouquísimo bitrate queda moi feo: avísase antes de comezar.
  $: tooSmall = !isImage && v.mode === "size" && !multi && !!first.duration && (targetBytes * 8 * 0.97) / first.duration / 1000 - v.audioKbps < 150;

  async function compressOne(f: FileEntry, out: string, overwrite: boolean): Promise<number> {
    if (isImage) {
      const r = await engine.compressImage(
        f.path,
        out,
        { quality: v.mode === "quality" ? (isPngExt(f.ext) ? v.pngQuality : v.quality) : undefined, targetBytes: v.mode === "size" ? targetBytes : undefined, maxSide: v.maxSide || undefined, metadata: engine.photoMetadata(v.keepMeta, v.keepGps) },
        overwrite,
      );
      return r.bytes_written;
    }
    const done = await engine.compressVideo(
      f.path,
      out,
      {
        crf: v.crf,
        targetBytes: v.mode === "size" ? targetBytes : undefined,
        maxHeight: v.maxHeight || undefined,
        audioKbps: v.audioKbps,
        videoKbps: v.mode === "bitrate" ? v.videoKbps : undefined,
        deinterlace: v.deinterlace as 0 | 1 | 2,
        compat: v.compat,
        dar: v.dar || undefined,
        codec: v.codec,
        preset: v.preset,
        encoder: v.encoder,
        twoPass: v.twoPass,
      },
      overwrite,
    );
    return await engine.fileSize(done);
  }

  const outExt = (f: FileEntry) => (isImage ? f.ext.toLowerCase() : "mp4");

  async function runSingle() {
    const stem = first.path.replace(/\.[^.\\/]+$/, "");
    const out = await askPath(withExtension(`${stem}${tr("-comprimido")}`, outExt(first)));
    if (!out) return;
    if (samePath(out, first.path)) {
      job.say(false, tr("Non vou sobrescribir o ficheiro orixinal. Escolle outro nome."));
      return;
    }
    await job.run(TRASNO.comprimindo, fallo("comprimindo"), async () => {
      const before = (await engine.fileSize(first.path).catch(() => 0)) || (first.size ?? 0);
      const bytes = await compressOne(first, out, true);
      if (!before) return tr("Listo! Deixei o ficheiro en {to}.", { to: formatBytes(bytes) });
      return tr("Listo! Deixei o ficheiro en {to} ({pct}; antes eran {from}).", { from: formatBytes(before), to: formatBytes(bytes), pct: pct(before, bytes) });
    });
  }

  async function runBatch() {
    // As imaxes que non se poden comprimir mantendo o formato quedan fóra do lote (avísase arriba).
    const files = isImage ? usable : selection;
    const dir = await askDir(files[0].path);
    if (!dir) return;
    const tpl = v.nameTpl;
    results = files.map((f) => ({ name: f.name, state: "agarda" }));
    job.clear();
    let before = 0;
    let after = 0;
    await job.run(
      TRASNO.comprimindo,
      fallo("comprimindo"),
      async () => {
        // As imaxes van de tres en tres; o vídeo codifica de un en un (xa usa todos os núcleos).
        await runPool(
          files.length,
          workersFor(isImage ? 3 : 1, !isImage),
          async (i) => {
            const f = files[i];
            let name = batchName(tpl, f, i, files.length);
            if (samePath(await join(dir, `${name}.${outExt(f)}`), f.path)) name += tr("-comprimido");
            const out = await engine.uniquePath(await join(dir, `${name}.${outExt(f)}`));
            const bytes = await compressOne(f, out, false);
            before += f.size ?? 0;
            after += bytes;
            const text = `${formatBytes(f.size ?? 0)} → ${formatBytes(bytes)}`;
            results[i] = { name: f.name, state: "feito", text };
            results = results;
            return text;
          },
          (i, e) => {
            results[i] = { name: files[i].name, state: "erro", text: errText(e) };
            results = results;
          },
          files.map((f) => f.name),
        );
        const bad = results.filter((r) => r.state === "erro").length;
        if (bad) throw new Error(tr("{bad} de {total} {total:ficheiro|ficheiros} non {bad:saíu|saíron}. Na lista de abaixo ves cales.", { bad, total: files.length }));
        return tr("Feito! Comprimín {n} {n:ficheiro|ficheiros} en {dir}: de {from} a {to}.", { n: files.length, dir: fileNameOf(dir), from: formatBytes(before), to: formatBytes(after) });
      },
      tr("{n} {n:ficheiro|ficheiros}", { n: files.length }),
      files.map((f) => f.path),
    );
  }
</script>

<div class="stack">
  {#if isImage && blocked.length}<LockNote label={allBlocked ? readOnlyLabel() : tr("{n} sen comprimir", { n: blocked.length })} text={blockedText} />{/if}
  <div class="locked-tools" class:on={allBlocked} inert={allBlocked}>

  {#if !isImage}
    <div class="group">
      <SelectField
        label={$t("Perfil de saída")}
        value={v.profile}
        on:change={(e) => pickProfile(String(e.detail))}
        options={profileOptions}
        def={initialProfile}
        hint={profilesTip}
      />
      {#if !isImage}
        <Segmented
          label={$t("Relación de aspecto")}
          info={$t("Só para vídeos que se ven esticados ou aplastados.")}
          options={DARS.map((d) => ({ value: d, label: d ? d.replace("/", ":") : $t("orixinal") }))}
          bind:value={$form.dar}
        />
      {/if}
    </div>
  {/if}

  {#if !isImage && v.profile !== "custom"}
    <div class="profsum">
      <span class="muted">{profileSummary}</span>
      <button class="btn ghost" on:click={() => (advOpen = !advOpen)} aria-expanded={advOpen} data-testid="adv-toggle">
        <Icon name={advOpen ? "chevron-down" : "chevron-right"} size={14} /> {advOpen ? $t("Agochar os axustes avanzados") : $t("Axustes avanzados")}
      </button>
    </div>
  {/if}

  {#if advanced}
  <Segmented
    label={$t("Como se axusta o peso")}
    info={isImage
      ? $t("Por calidade: calidade fixa; o peso depende da imaxe. Tamaño máximo: búscase a calidade máis alta que quede por debaixo do límite.")
      : $t("Por calidade: calidade fixa; o peso depende do vídeo. Por bitrate: datos por segundo fixos. Tamaño máximo: búscase a calidade máis alta que quede por debaixo do límite.")}
    options={isImage
      ? [
          { value: "quality", label: $t("Por calidade") },
          { value: "size", label: $t("Tamaño máximo") },
        ]
      : [
          { value: "quality", label: $t("Por calidade") },
          { value: "bitrate", label: $t("Por bitrate") },
          { value: "size", label: $t("Tamaño máximo") },
        ]}
    bind:value={$form.mode}
  />

  <div class="group">
    {#if v.mode === "size"}
      <div class="pair">
        <NumberField label={$t("Pesar menos de")} min={1} step="any" bind:value={$form.sizeValue} def={form.defaults.sizeValue} />
        <SelectField label={$t("Unidade")} bind:value={$form.unit} options={UNITS.map((u) => ({ value: u.id, label: u.id }))} def={form.defaults.unit} />
      </div>
      {#if tooSmall}<p class="warn">{$t("Aviso: con este tamaño o vídeo quedará con moi pouca calidade.")}</p>{/if}
    {:else if v.mode === "bitrate" && !isImage}
      <Slider label={$t("Bitrate de vídeo")} unit="kbps" min={200} max={12000} step={100} bind:value={$form.videoKbps} def={form.defaults.videoKbps} hint={$t("Datos por segundo da imaxe: máis alto, máis calidade e máis peso.")} />
    {:else if isImage}
      <Levels label={$t("Nivel de calidade")} levels={imageLevels} values={imageValues} on:apply={(e) => form.update((f) => ({ ...f, ...e.detail }))} />
      {#if hasLossy}
        <Slider label={hasPng ? $t("Calidade (JPG, WebP…)") : $t("Calidade")} unit="%" min={10} max={100} bind:value={$form.quality} def={form.defaults.quality} hint={hasGif ? $t("Nos GIF, menos calidade son menos cores; os fotogramas non cambian.") : undefined} />
      {/if}
      {#if hasPng}
        <Slider label={hasLossy ? $t("Calidade do PNG") : $t("Calidade")} unit="%" min={10} max={100} bind:value={$form.pngQuality} def={form.defaults.pngQuality} hint={$t("100 %: non cambia ningún píxel. Menos: reduce as cores para pesar menos, sen perder a transparencia.")} />
      {/if}
    {:else}
      <Levels label={$t("Nivel de calidade")} levels={videoLevels} values={{ crf: v.crf }} on:apply={(e) => form.update((f) => ({ ...f, ...e.detail }))} />
      <Slider label={$t("Calidade (CRF)")} min={18} max={40} bind:value={$form.crf} def={form.defaults.crf} />
    {/if}

    {#if isImage}
      <NumberField label={$t("Lado máximo")} unit="px" min={1} placeholder={$t("orixinal")} bind:value={$form.maxSide} def={null} />
    {:else}
      <SelectField
        label={$t("Altura máxima")}
        bind:value={$form.maxHeight}
        options={HEIGHTS.map((h) => ({ value: h, label: h ? `${h}p` : $t("orixinal") }))}
        def={form.defaults.maxHeight}
      />
      <Slider label={$t("Bitrate de audio")} unit="kbps" min={48} max={256} step={8} bind:value={$form.audioKbps} def={form.defaults.audioKbps} />
    {/if}
  </div>

  {#if !isImage}
    <div class="group">
      <SelectField
        label={$t("Códec")}
        bind:value={$form.codec}
        options={codecOptions}
        def={form.defaults.codec}
        hint={$t("Como se comprime o vídeo. H.264 abre en todas partes; H.265 e AV1 pesan menos coa mesma calidade, pero non os len todos os aparellos.")}
      />
      <SelectField
        label={$t("Velocidade de compresión")}
        bind:value={$form.preset}
        options={speedOptions}
        def={form.defaults.preset}
        hint={$t("Canto máis lenta, máis tarda en comprimir e menos pesa o ficheiro coa mesma calidade.")}
      />
      {#if encoderOptions.length > 1}
        <SelectField
          label={$t("Codificar con")}
          bind:value={$form.encoder}
          options={encoderOptions}
          def={form.defaults.encoder}
          hint={$t("Procesador: máis compacto e vale en todos os equipos. GPU: moito máis rápido, pero pesa algo máis coa mesma calidade.")}
        />
      {/if}
      {#if v.mode === "bitrate"}
        <Toggle label={$t("Dúas pasadas")} bind:checked={$form.twoPass} disabled={!canTwoPass} hint={$t("Reparte o bitrate segundo o que pida cada escena. Só co procesador, en H.264 e H.265.")} />
      {/if}
    </div>
  {/if}

  {/if}

  {#if !multi && !allBlocked}
    <div class="estimate">
      {#if v.mode === "size"}
        <span class="est-main">≤ {v.sizeValue} {v.unit}</span>
        <span class="muted">{$t("orixinal {orig}, {pct}", { orig: formatBytes(first.size ?? 0), pct: pct(first.size ?? 0, targetBytes) })}</span>
      {:else if v.mode === "bitrate" && !isImage && first.duration}
        <span class="est-main">≈ {formatBytes(((v.videoKbps + v.audioKbps) * 1000 * first.duration) / 8)}</span>
        <span class="muted">{$t("orixinal {orig}, {pct}", { orig: formatBytes(first.size ?? 0), pct: pct(first.size ?? 0, ((v.videoKbps + v.audioKbps) * 1000 * first.duration) / 8) })}</span>
      {:else if estimate !== null}
        <span class="est-main">≈ {formatBytes(estimate)}</span>
        <span class="muted">{$t("orixinal {orig}, {pct}", { orig: formatBytes(first.size ?? 0), pct: pct(first.size ?? 0, estimate) })}</span>
        {#if isImage && ready}
          <button
            class="btn"
            class:on={original}
            on:pointerdown={hold}
            on:pointerup={() => (original = false)}
            on:pointercancel={() => (original = false)}
            on:lostpointercapture={() => (original = false)}
            on:keydown={(e) => (e.key === " " || e.key === "Enter") && ((original = true), e.preventDefault())}
            on:keyup={() => (original = false)}
            on:blur={() => (original = false)}
          >{$t("Ver orixinal")}</button>
        {/if}
        {#if !isImage}
          <span class="muted tiny">{$t("Estimación por mostra: pode variar un pouco.")}</span>
          <button class="btn ghost" on:click={estimateVideo} disabled={estimating || $busy}>{estimating ? $t("Estimando…") : $t("Estimar de novo")}</button>
        {/if}
      {:else if !isImage && v.mode === "quality"}
        <button class="btn" on:click={estimateVideo} disabled={estimating || $busy}>{estimating ? $t("Estimando…") : $t("Estimar tamaño")}</button>
      {:else}
        <span class="muted">{$t("Estimando…")}</span>
      {/if}
    </div>
  {/if}

  {#if !isImage && v.profile === "custom"}
    <div class="savewrap">
      {#if naming}
        <div class="savebox">
          <input class="nameinp" bind:value={newName} placeholder={$t("Nome do perfil")} aria-label={$t("Nome do perfil")} maxlength="40" on:keydown={(e) => e.key === "Enter" && saveProfile()} />
          <button class="btn primary" on:click={saveProfile} disabled={!newName.trim()}>{$t("Gardar")}</button>
          <button class="btn" on:click={() => ((naming = false), (newName = ""))}>{$t("Cancelar")}</button>
        </div>
      {:else}
        <button class="btn block" on:click={() => (naming = true)}><Icon name="plus" size={14} /> {$t("Gardar estes axustes como perfil…")}</button>
      {/if}
    </div>
  {/if}

  {#if multi}
    <BatchName bind:value={$form.nameTpl} files={isImage ? usable : selection} ext={outExt} disabled={$busy} />
    <button class="btn primary block" on:click={runBatch} disabled={$busy || allBlocked}>
      {isImage ? $t("Comprimir {n} {n:imaxe|imaxes}", { n: usable.length }) : $t("Converter {n} {n:vídeo|vídeos} a MP4", { n: selection.length })}
    </button>
  {:else}
    <button class="btn primary block" on:click={runSingle} disabled={$busy || allBlocked}>
      {isImage ? $t("Comprimir imaxe") : $t("Converter a MP4")}
    </button>
  {/if}
  {#if isImage && usable.some((f) => engine.META_EXTS.includes(f.ext.toLowerCase()))}
    <PhotoMeta bind:keep={$form.keepMeta} bind:gps={$form.keepGps} disabled={$busy} />
  {/if}

  </div>

  {#if results.length}
    <ul class="results">
      {#each results as r}
        <li class={r.state}>
          <span class="rname" title={r.text}>{r.name}</span>
          <span class="rstate">{r.state === "feito" ? r.text : r.state === "erro" ? $t("erro") : "…"}</span>
        </li>
      {/each}
    </ul>
  {/if}

  <JobStatus {job} />
</div>

<style>
  .warn { margin: 0; font-size: var(--fs-sm); color: var(--accent-pdf); }
  .savewrap { display: flex; flex-direction: column; }
  .profsum { display: flex; flex-direction: column; align-items: flex-start; gap: 0.2rem; font-size: var(--fs-sm); }
  .savebox { display: flex; gap: 0.4rem; align-items: center; }
  .nameinp { flex: 1; min-width: 0; height: var(--control-h); background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); padding: 0 0.6rem; font: inherit; }
  .nameinp:focus { outline: none; border-color: var(--accent); }
  .tiny { font-size: var(--fs-xs); }
</style>
