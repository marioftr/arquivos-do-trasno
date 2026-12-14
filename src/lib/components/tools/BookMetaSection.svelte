<script lang="ts">
  import { onMount } from "svelte";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import { viewUrl, type FileEntry } from "../../files";
  import { t } from "../../i18n";
  import BookMetaForm from "./BookMetaForm.svelte";

  /** Datos dun EPUB (título, autoría, idioma, editorial, serie, descrición…) e a súa portada, nunha copia nova. */
  export let file: FileEntry;

  let meta: engine.BookMeta | null = null;
  let err = "";
  let cover = "";
  onMount(async () => {
    try {
      meta = await engine.bookMetaRead(file.path);
    } catch (e) {
      err = errText(e);
      return;
    }
    try {
      const c = await engine.bookCover(file.path);
      if (c) cover = await viewUrl(c);
    } catch {
      /* sen portada */
    }
  });
</script>

{#if err}
  <div class="stack"><p class="warn" role="alert">{err}</p></div>
{:else if !meta}
  <div class="stack"><p class="muted small">{$t("Lendo os datos do libro…")}</p></div>
{:else}
  {@const m = meta}
  <BookMetaForm {file} {m} {cover} />
{/if}

<style>
  .small { margin: 0; font-size: var(--fs-sm); }
  .warn { margin: 0; font-size: var(--fs-sm); color: var(--accent-pdf); }
</style>
