<script lang="ts">
  import { onMount } from "svelte";
  import * as engine from "../../engine";
  import { errText } from "../../errors";
  import { viewUrl, type FileEntry } from "../../files";
  import { fallo, fileNameOf, listo, TRASNO } from "../../formats";
  import { t } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob } from "../../job";
  import { rasterizeSvg, svgSize, SVG_MAX_SIDE } from "../../svg";
  import { askOutput } from "./shared";
  import JobStatus from "../ui/JobStatus.svelte";
  import NumberField from "../ui/NumberField.svelte";
  import PanelInfo from "../ui/PanelInfo.svelte";
  import SelectField from "../ui/SelectField.svelte";
  import Slider from "../ui/Slider.svelte";
  import BackgroundPicker from "../ui/BackgroundPicker.svelte";
  import { cssOf, type Bg } from "../../transparency";

  /** SVG a PNG, WebP ou JPG co ancho que se elixa. */
  export let file: FileEntry;

  const form = createForm({ format: "png", width: null as number | null, quality: 90, bg: "transparent" as Bg | "transparent", bgColor: "#ffffff" }, "svg", "svg|" + file.path);
  onMount(() => useForm(form));

  const job = createJob();
  const busy = job.busy;
  let natural: { w: number; h: number } | null = null;
  let text = "";
  let loadErr = "";

  $: load(file.path);
  async function load(path: string) {
    natural = null;
    loadErr = "";
    try {
      const src = await (await fetch(await viewUrl(path))).text();
      if (path !== file.path) return;
      natural = svgSize(src);
      text = src;
    } catch (e) {
      loadErr = errText(e);
    }
  }

  $: lossy = $form.format !== "png";
  // O JPG non admite transparencia: sempre leva fondo (se estaba en «Transparente», pasa a branco).
  $: jpg = $form.format === "jpg";
  $: if (jpg && $form.bg === "transparent") form.update((f) => ({ ...f, bg: "white" }));
  $: shownWidth = $form.width ?? natural?.w ?? null;

  async function run() {
    try {
      const f = $form;
      const out = await askOutput(file, "", f.format);
      if (!out) return;
      await job.run(TRASNO.traballando, fallo("convertendo"), async () => {
        const mime = f.format === "jpg" ? "image/jpeg" : f.format === "webp" ? "image/webp" : "image/png";
        const { blob } = await rasterizeSvg(text, shownWidth ?? 512, mime, f.bg === "transparent" ? (jpg ? "#ffffff" : null) : cssOf(f.bg, f.bgColor), f.quality / 100);
        const done = await engine.saveBytes(out, new Uint8Array(await blob.arrayBuffer()));
        return `${listo()} ${fileNameOf(done)}`;
      });
    } catch (e) {
      job.say(false, `${fallo("convertendo")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  <div class="group">
    <PanelInfo text={$t("O SVG é vectorial: pódese sacar a calquera tamaño sen perder nitidez.")} />
    <SelectField label={$t("Formato de saída")} bind:value={$form.format} options={[{ value: "png", label: "PNG" }, { value: "webp", label: "WebP" }, { value: "jpg", label: "JPG" }]} def="png" />
    <NumberField label={$t("Ancho")} unit="px" min={1} max={SVG_MAX_SIDE} bind:value={$form.width} placeholder={natural ? String(natural.w) : ""} def={null} hint={$t("O alto axústase soa, coa proporción do SVG.")} />
    <BackgroundPicker transparent={!jpg} bind:value={$form.bg} bind:color={$form.bgColor} info={jpg ? $t("O JPG non admite transparencia: hai que escoller un fondo.") : $t("O PNG e o WebP poden levar o fondo transparente.")} />
    {#if lossy}
      <Slider label={$t("Calidade")} unit="%" min={10} max={100} bind:value={$form.quality} def={90} hint={$t("Canto máis alta, menos borrón e máis peso: ao 90 % case non se nota.")} />
    {/if}
  </div>
  {#if loadErr}<p class="muted" role="alert">{loadErr}</p>{/if}
  <button class="btn primary block" on:click={run} disabled={$busy || !natural}>{$t("Converter a {ext}", { ext: $form.format.toUpperCase() })}</button>
  <JobStatus {job} />
</div>
