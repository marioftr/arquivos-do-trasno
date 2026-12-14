<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { fileNameOf, TRASNO, fallo, listo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob } from "../../job";
  import { askOutput } from "./shared";
  import TextField from "../ui/TextField.svelte";
  import GroupNote from "../ui/GroupNote.svelte";
  import JobStatus from "../ui/JobStatus.svelte";

  export let file: FileEntry;
  export let m: engine.BookMeta;
  /** Dirección para amosar a portada actual (baleira se o libro non ten). */
  export let cover: string;

  const job = createJob();
  const busy = job.busy;

  const form = createForm({ ...m, coverPath: "" }, undefined, "bookmeta|" + file.path);
  onMount(() => useForm(form));
  const dirty = form.dirty;

  let newCover = "";
  $: if ($form.coverPath) viewUrl($form.coverPath).then((u) => (newCover = u));
  $: if (!$form.coverPath) newCover = "";

  async function chooseCover() {
    const picked = await open({ multiple: false, filters: [{ name: tr("Imaxes"), extensions: ["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"] }] });
    if (typeof picked === "string") form.update((f) => ({ ...f, coverPath: picked }));
  }
  const keepCover = () => form.update((f) => ({ ...f, coverPath: "" }));

  async function save() {
    try {
      const out = await askOutput(file, tr("-etiquetado"), file.ext);
      if (!out) return;
      const { coverPath, ...meta } = $form;
      await job.run(TRASNO.traballando, fallo("editando"), async () => {
        const saved = await engine.bookMetaWrite(file.path, out, meta, coverPath ? { kind: "replace", path: coverPath } : { kind: "keep" }, true);
        return `${listo()} ${fileNameOf(saved)}`;
      });
    } catch (e) {
      job.say(false, `${fallo("editando")}\n${errText(e)}`);
    }
  }
  $: shown = newCover || cover;
</script>

<div class="stack">
  <div class="group">
    <h4 class="group-title">{$t("Libro")}</h4>
    <TextField label={$t("Título")} bind:value={$form.title} disabled={$busy} />
    <TextField label={$t("Autoría")} bind:value={$form.author} hint={$t("Varias persoas, separadas por comas.")} disabled={$busy} />
    <TextField label={$t("Idioma")} bind:value={$form.language} placeholder="gl" disabled={$busy} />
    <TextField label={$t("Editorial")} bind:value={$form.publisher} disabled={$busy} />
    <TextField label={$t("Data")} bind:value={$form.date} placeholder="2024-05-01" disabled={$busy} />
    <TextField label={$t("Palabras clave")} bind:value={$form.keywords} hint={$t("Separadas por comas.")} disabled={$busy} />
    <label class="field">
      <span class="lab">{$t("Descrición")}</span>
      <textarea rows="4" bind:value={$form.description} disabled={$busy} aria-label={$t("Descrición")}></textarea>
    </label>
  </div>

  <div class="group">
    <h4 class="group-title">{$t("Serie")}</h4>
    <TextField label={$t("Serie")} bind:value={$form.series} disabled={$busy} />
    <TextField label={$t("Número da serie")} bind:value={$form.series_index} placeholder="1" disabled={$busy} />
  </div>

  <div class="group">
    <h4 class="group-title">{$t("Portada")}</h4>
    <GroupNote text={$t("A portada nova substitúe á do libro; o resto do libro queda igual.")} />
    {#if shown}
      <img class="cover" src={shown} alt={$t("Portada")} />
    {:else}
      <p class="muted small">{$t("Este libro non ten portada.")}</p>
    {/if}
    <div class="acts">
      <button class="btn" on:click={chooseCover} disabled={$busy}>{$t("Cambiar a portada")}</button>
      {#if $form.coverPath}<button class="btn ghost" on:click={keepCover} disabled={$busy}>{$t("Deixar a de antes")}</button>{/if}
    </div>
  </div>

  <button class="btn primary block" on:click={save} disabled={$busy || !$dirty}>{$t("Gardar metadatos")}</button>
  <JobStatus {job} />
</div>

<style>
  .field { display: flex; flex-direction: column; gap: 0.2rem; }
  .lab { font-size: var(--fs-sm); color: var(--text-muted); }
  textarea { width: 100%; resize: vertical; font: inherit; background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; }
  textarea:focus { outline: none; border-color: var(--accent); }
  .cover { max-width: 140px; max-height: 210px; object-fit: contain; border: 1px solid var(--border); border-radius: var(--radius-sm); align-self: flex-start; }
  .small { margin: 0; font-size: var(--fs-sm); }
  .acts { display: flex; gap: 0.5rem; flex-wrap: wrap; }
</style>
