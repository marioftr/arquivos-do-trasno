<script lang="ts">
  import { onMount } from "svelte";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import type { FileEntry } from "../../files";
  import { fileNameOf, formatBytes, TRASNO, fallo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob } from "../../job";
  import { askOutput } from "./shared";
  import Slider from "../ui/Slider.svelte";
  import NumberField from "../ui/NumberField.svelte";
  import JobStatus from "../ui/JobStatus.svelte";

  /** Baixa o peso dun EPUB ou dun CBZ recomprimindo as súas imaxes (JPEG e PNG), nunha copia nova. */
  export let file: FileEntry;

  const job = createJob();
  const busy = job.busy;
  const comic = file.ext === "cbz";
  const form = createForm({ quality: 70, maxSide: (comic ? 2000 : 1600) as number | null }, undefined, "bookcompress|" + file.path);
  onMount(() => useForm(form));

  async function run() {
    try {
      const out = await askOutput(file, tr("-lixeiro"), file.ext);
      if (!out) return;
      await job.run(TRASNO.comprimindo, fallo("comprimindo"), async () => {
        const r = await engine.imagesRecompress(file.path, out, $form.quality, $form.maxSide || null, true);
        if (!r.changed) return tr("Non puiden reducir ningunha imaxe: xa están moi comprimidas. Queda unha copia igual en {name}.", { name: fileNameOf(r.output_path) });
        return tr("Feito! {n} de {total} {total:imaxe|imaxes} máis pequenas: de {from} a {to}.", { n: r.changed, total: r.images, from: formatBytes(r.before), to: formatBytes(r.after) });
      });
    } catch (e) {
      job.say(false, `${fallo("comprimindo")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  <div class="group">
    <Slider label={$t("Calidade")} unit="%" min={10} max={100} bind:value={$form.quality} def={70} />
    <NumberField label={$t("Lado máximo")} unit="px" min={200} max={20000} bind:value={$form.maxSide} def={comic ? 2000 : 1600} placeholder={$t("Sen límite")} disabled={$busy} />
  </div>
  <button class="btn primary block" on:click={run} disabled={$busy}>{$t("Comprimir imaxes")}</button>
  <JobStatus {job} />
</div>
