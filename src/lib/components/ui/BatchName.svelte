<script lang="ts">
  import { t } from "../../i18n";
  import TextField from "./TextField.svelte";
  import { batchName } from "../tools/shared";
  import type { FileEntry } from "../../files";

  /** Plantilla do nome dos ficheiros dun lote. Vai en todas as ferramentas que tratan varios ficheiros de golpe. */
  export let value: string;
  export let files: FileEntry[];
  export let ext: (f: FileEntry) => string;
  export let disabled = false;

  $: first = files[0];
  $: example = first ? `${batchName(value, first, 0, files.length)}.${ext(first)}` : "";
</script>

<TextField
  label={$t("Nome dos ficheiros")}
  bind:value
  {disabled}
  placeholder="{'{nome}'}"
  hint={$t("{nome} é o nome de cada orixinal e {n}, o número de orde. A extensión pónse soa. Ex.: {example}", { example })}
/>
