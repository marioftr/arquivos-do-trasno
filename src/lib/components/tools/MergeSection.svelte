<script lang="ts">
  import PanelInfo from "../ui/PanelInfo.svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { join } from "@tauri-apps/api/path";
  import * as engine from "../../engine";
  import type { Category } from "../../engine";
  import type { FileEntry } from "../../files";
  import { fileNameOf, TRASNO, fallo, listo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createJob } from "../../job";
  import { samePath, askPath } from "./shared";
  import OrderList from "../ui/OrderList.svelte";
  import SelectField from "../ui/SelectField.svelte";
  import TextField from "../ui/TextField.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import JobStatus from "../ui/JobStatus.svelte";

  export let selection: FileEntry[];
  export let category: Category;

  const first = selection[0];

  // A orde de partida é a da lista; aquí pódese cambiar sen mexer na lista de ficheiros.
  let items: FileEntry[] = [...selection];
  const isPdf = category === "documento";
  const job = createJob();
  const busy = job.busy;

  // Varios audios tamén se poden xuntar nun audiolibro (M4B), cun capítulo por ficheiro.
  let book = false;
  let bookTitle = "";
  let bookAuthor = "";
  let kbps = "64";

  $: title = isPdf ? $t("Unir PDF") : category === "imaxe" ? $t("Imaxes a PDF") : category === "video" ? $t("Xuntar vídeos") : $t("Xuntar audios");

  async function merge() {
    const asPdf = isPdf || category === "imaxe";
    const asBook = book && category === "audio";
    const out = await askPath(await join(first.path.replace(/[\\/][^\\/]*$/, ""), `${tr("unido")}.${asPdf ? "pdf" : asBook ? "m4b" : first.ext}`));
    if (!out) return;
    const inputs = items.map((s) => s.path);
    if (inputs.some((p) => samePath(p, out))) {
      job.say(false, tr("Non vou sobrescribir un dos ficheiros de orixe. Escolle outro nome."));
      return;
    }
    await job.run(TRASNO.unindo, fallo("unindo"), async () => {
      const done = isPdf
        ? await engine.pdfMerge(inputs, out, true)
        : category === "imaxe"
          ? await engine.imagesToPdf(inputs, out, true)
          : asBook
            ? await engine.joinAudiobook(inputs, out, true, bookTitle, bookAuthor, Number(kbps))
            : await engine.concatMedia(inputs, out, true);
      return `${listo()} ${fileNameOf(done)}`;
    });
  }
</script>

<div class="stack">
  <div class="group">
    <PanelInfo text={$t("Segue a orde da lista: cámbiase arrastrando, coas frechas ou escribindo a posición.")} />
    <OrderList bind:items />
  </div>
  {#if category === "audio"}
    <div class="group">
      <Toggle label={$t("Facer un audiolibro")} bind:checked={book} hint={$t("Xunta os audios nun M4B cun capítulo por ficheiro, co nome de cada un. Recodifícase a AAC.")} />
      {#if book}
        <TextField label={$t("Título")} bind:value={bookTitle} />
        <TextField label={$t("Autoría")} bind:value={bookAuthor} />
        <SelectField label={$t("Calidade")} bind:value={kbps} options={[{ value: "48", label: $t("Voz (48 kb/s)") }, { value: "64", label: $t("Normal (64 kb/s)") }, { value: "128", label: $t("Alta (128 kb/s)") }]} def="64" />
      {/if}
    </div>
  {/if}
  <button class="btn primary block" on:click={merge} disabled={$busy}>
    {isPdf ? $t("Unir nun só PDF") : category === "imaxe" ? $t("Facer PDF cunha imaxe por páxina") : book && category === "audio" ? $t("Facer o audiolibro") : $t("Xuntar nun só ficheiro")}
  </button>
  <JobStatus {job} />
</div>
