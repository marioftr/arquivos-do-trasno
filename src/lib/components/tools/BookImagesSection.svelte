<script lang="ts">
  import { join } from "@tauri-apps/api/path";
  import { errText } from "../../errors";
  import * as engine from "../../engine";
  import type { FileEntry } from "../../files";
  import { fileNameOf, TRASNO, fallo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createJob } from "../../job";
  import { askDir } from "./shared";
  import JobStatus from "../ui/JobStatus.svelte";

  /** Saca a portada ou as imaxes dun libro (EPUB, FB2) ou as páxinas dun cómic (CBZ) a ficheiros. */
  export let file: FileEntry;
  export let mode: "cover" | "images";

  const job = createJob();
  const busy = job.busy;
  $: comic = file.ext === "cbz";
  $: only = !comic && mode === "cover";
  $: stem = file.name.replace(/\.[^.]+$/, "");

  async function run() {
    try {
      const dir = await askDir(file.path);
      if (!dir) return;
      await job.run(TRASNO.traballando, fallo("convertendo"), async () => {
        if (comic) {
          const folder = await join(dir, `${stem}-${tr("paxinas")}`);
          const list = await engine.comicExtract(file.path, folder);
          return tr("Feito! Gardei {n} {n:páxina|páxinas} en {dir}.", { n: list.length, dir: fileNameOf(folder) });
        }
        if (only) {
          const list = await engine.bookExtractImages(file.path, dir, true);
          return tr("Feito! Gardei a portada: {name}.", { name: fileNameOf(list[0]) });
        }
        const folder = await join(dir, `${stem}-${tr("imaxes")}`);
        const list = await engine.bookExtractImages(file.path, folder, false);
        return tr("Feito! Gardei {n} {n:imaxe|imaxes} en {dir}.", { n: list.length, dir: fileNameOf(folder) });
      });
    } catch (e) {
      job.say(false, `${fallo("convertendo")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  <button class="btn primary block" on:click={run} disabled={$busy}>
    {comic ? $t("Sacar as páxinas") : only ? $t("Sacar a portada") : $t("Sacar as imaxes")}
  </button>
  <JobStatus {job} />
</div>
