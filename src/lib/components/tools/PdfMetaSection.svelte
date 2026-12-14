<script lang="ts">
  import { onMount } from "svelte";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import type { FileEntry } from "../../files";
  import { t } from "../../i18n";
  import PdfMetaForm from "./PdfMetaForm.svelte";

  /** Metadatos dun PDF: os do documento (Info), o idioma e a copia XMP, que cada programa le por separado. */
  export let file: FileEntry;

  let meta: engine.PdfMeta | null = null;
  let err = "";
  onMount(async () => {
    try {
      meta = await engine.pdfMetaRead(file.path);
    } catch (e) {
      err = errText(e);
    }
  });
</script>

{#if err}
  <div class="stack"><p class="warn" role="alert">{err}</p></div>
{:else if !meta}
  <div class="stack"><p class="muted small">{$t("Lendo os metadatos…")}</p></div>
{:else}
  {@const m = meta}
  <PdfMetaForm {file} {m} />
{/if}

<style>
  .small { margin: 0; font-size: var(--fs-sm); }
  .warn { margin: 0; font-size: var(--fs-sm); color: var(--accent-pdf); }
</style>
