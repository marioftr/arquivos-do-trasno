<script lang="ts">
  import { onMount } from "svelte";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import type { FileEntry } from "../../files";
  import { fileNameOf, TRASNO, fallo, listo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob } from "../../job";
  import { askOutput } from "./shared";
  import TextField from "../ui/TextField.svelte";
  import GroupNote from "../ui/GroupNote.svelte";
  import JobStatus from "../ui/JobStatus.svelte";

  export let file: FileEntry;
  export let m: engine.PdfMeta;

  const job = createJob();
  const busy = job.busy;

  const { created, modified, has_xmp, ...fields } = m;
  const form = createForm({ ...fields }, undefined, "pdfmeta|" + file.path);
  onMount(() => useForm(form));
  const dirty = form.dirty;

  /** Pon no XMP os mesmos título, autoría, palabras clave e idioma que ten o documento. */
  function copyToXmp() {
    form.update((f) => ({ ...f, xmp_title: f.title, xmp_author: f.author, xmp_description: f.subject, xmp_keywords: f.keywords, xmp_language: f.language }));
  }

  async function save() {
    try {
      const out = await askOutput(file, tr("-etiquetado"), file.ext);
      if (!out) return;
      await job.run(TRASNO.traballando, fallo("editando"), async () => {
        const saved = await engine.pdfMetaWrite(file.path, out, { ...$form, created, modified, has_xmp }, true);
        return `${listo()} ${fileNameOf(saved)}`;
      });
    } catch (e) {
      job.say(false, `${fallo("editando")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  <div class="group">
    <h4 class="group-title">{$t("Documento")}</h4>
    <GroupNote text={$t("Datos clásicos do PDF. Case todos os lectores amosan o título que hai aquí.")} />
    <TextField label={$t("Título")} bind:value={$form.title} disabled={$busy} />
    <TextField label={$t("Autoría")} bind:value={$form.author} disabled={$busy} />
    <TextField label={$t("Asunto")} bind:value={$form.subject} disabled={$busy} />
    <TextField label={$t("Palabras clave")} bind:value={$form.keywords} disabled={$busy} />
    <TextField label={$t("Creado con")} bind:value={$form.creator} disabled={$busy} />
    <TextField label={$t("Convertido con")} bind:value={$form.producer} disabled={$busy} />
  </div>

  <div class="group">
    <h4 class="group-title">{$t("Idioma")}</h4>
    <GroupNote text={$t("Idioma do documento, como es-ES, en-GB ou gl-ES. Léno os lectores de pantalla e os navegadores.")} />
    <TextField label={$t("Idioma do documento")} bind:value={$form.language} placeholder="es-ES" disabled={$busy} />
  </div>

  <div class="group">
    <h4 class="group-title">{$t("XMP")}</h4>
    <GroupNote text={$t("Copia dos datos noutro formato, que len Acrobat e outros programas. Canva e Word escríbena á parte: pode non coincidir.")} />
    <TextField label={$t("Título (XMP)")} bind:value={$form.xmp_title} disabled={$busy} />
    <TextField label={$t("Autoría (XMP)")} bind:value={$form.xmp_author} disabled={$busy} />
    <TextField label={$t("Descrición (XMP)")} bind:value={$form.xmp_description} disabled={$busy} />
    <TextField label={$t("Palabras clave (XMP)")} bind:value={$form.xmp_keywords} disabled={$busy} />
    <TextField label={$t("Idioma (XMP)")} bind:value={$form.xmp_language} placeholder="es-ES" disabled={$busy} />
    <button class="btn" on:click={copyToXmp} disabled={$busy}>{$t("Copiar do documento")}</button>
  </div>

  <button class="btn primary block" on:click={save} disabled={$busy || !$dirty}>{$t("Gardar metadatos")}</button>
  <JobStatus {job} />
</div>
