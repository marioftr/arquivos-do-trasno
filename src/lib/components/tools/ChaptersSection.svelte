<script lang="ts">
  import { onMount } from "svelte";
  import { join } from "@tauri-apps/api/path";
  import * as engine from "../../engine";
  import { errText } from "../../errors";
  import type { FileEntry } from "../../files";
  import { fallo, fileNameOf, formatClock, TRASNO } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createForm, useForm } from "../../forms";
  import { createJob } from "../../job";
  import { askDir } from "./shared";
  import JobStatus from "../ui/JobStatus.svelte";
  import PanelInfo from "../ui/PanelInfo.svelte";
  import SelectField from "../ui/SelectField.svelte";

  /** Capítulos dun audiolibro: sácanse os que se elixan en ficheiros aparte. */
  export let file: FileEntry;

  const form = createForm({ format: "same" }, "capitulos");
  onMount(() => useForm(form));

  const job = createJob();
  const busy = job.busy;
  let list: engine.AudioChapter[] = [];
  let picked = new Set<number>();
  let loading = true;
  let loadErr = "";
  $: stem = file.name.replace(/\.[^.]+$/, "");

  $: load(file.path);
  async function load(path: string) {
    loading = true;
    loadErr = "";
    list = [];
    try {
      const c = await engine.audioChapters(path);
      if (path !== file.path) return;
      list = c;
      picked = new Set(c.map((x) => x.index));
    } catch (e) {
      if (path === file.path) loadErr = errText(e);
    } finally {
      if (path === file.path) loading = false;
    }
  }

  function toggle(i: number) {
    const s = new Set(picked);
    if (!s.delete(i)) s.add(i);
    picked = s;
  }
  $: allOn = list.length > 0 && picked.size === list.length;
  const flipAll = () => (picked = allOn ? new Set() : new Set(list.map((c) => c.index)));
  const name = (c: engine.AudioChapter) => c.title || tr("Capítulo {n}", { n: c.index + 1 });

  async function run() {
    try {
      const dir = await askDir(file.path);
      if (!dir) return;
      await job.run(TRASNO.traballando, fallo("convertendo"), async () => {
        const folder = await join(dir, `${stem}-${tr("capitulos")}`);
        const done = await engine.audioSplitChapters(file.path, folder, [...picked], $form.format);
        return tr("Feito! Gardei {n} {n:capítulo|capítulos} en {dir}.", { n: done.length, dir: fileNameOf(folder) });
      });
    } catch (e) {
      job.say(false, `${fallo("convertendo")}\n${errText(e)}`);
    }
  }
</script>

<div class="stack">
  <div class="group">
    <PanelInfo text={$t("Cada capítulo sae nun ficheiro co seu nome. Copiar o son é case ao instante e non perde calidade.")} />
    {#if loadErr}
      <p class="muted" role="alert">{loadErr}</p>
    {:else if loading}
      <p class="muted">{$t("Buscando…")}</p>
    {:else}
      <div class="list">
        <label class="all"><input type="checkbox" checked={allOn} on:change={flipAll} /> <span>{$t("{n} de {m} {m:capítulo|capítulos}", { n: picked.size, m: list.length })}</span></label>
        <ul class="scrollbar-thin">
          {#each list as c (c.index)}
            <li>
              <label>
                <input type="checkbox" checked={picked.has(c.index)} on:change={() => toggle(c.index)} />
                <span class="num">{c.index + 1}</span>
                <span class="name" title={name(c)}>{name(c)}</span>
                <span class="dur muted">{formatClock(c.end - c.start)}</span>
              </label>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
    <SelectField label={$t("Formato de saída")} bind:value={$form.format} options={[{ value: "same", label: $t("O mesmo (sen recodificar)") }, { value: "mp3", label: "MP3" }]} def="same" />
  </div>
  <button class="btn primary block" on:click={run} disabled={$busy || !picked.size}>{$t("Sacar {n} {n:capítulo|capítulos}", { n: picked.size })}</button>
  <JobStatus {job} />
</div>

<style>
  .list { display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-input); overflow: hidden; }
  .all { display: flex; align-items: center; gap: 0.55rem; padding: 0.4rem 0.7rem; border-bottom: 1px solid var(--border); font-size: var(--fs-sm); cursor: pointer; }
  ul { list-style: none; margin: 0; padding: 0; max-height: 20rem; overflow-y: auto; }
  li label { display: flex; align-items: center; gap: 0.55rem; padding: 0.3rem 0.7rem; cursor: pointer; font-size: var(--fs-md); }
  li label:hover { background: var(--bg-hover); }
  input[type="checkbox"] { flex: none; }
  .num { flex: none; min-width: 1.6rem; text-align: right; color: var(--text-faint); font-size: var(--fs-sm); font-variant-numeric: tabular-nums; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dur { flex: none; font-size: var(--fs-sm); font-variant-numeric: tabular-nums; }
</style>
