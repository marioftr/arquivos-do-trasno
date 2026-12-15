<script lang="ts">
  import PanelInfo from "../ui/PanelInfo.svelte";
  import { errText, isCancelled } from "../../errors";
  import type { FileEntry } from "../../files";
  import { fileNameOf, formatBytes, TRASNO, fallo } from "../../formats";
  import { t, tr } from "../../i18n";
  import { createJob } from "../../job";
  import { savedProfiles, workersFor } from "../../settings";
  import { toast } from "../../toasts";
  import { PROFILES, profileValues } from "../../videoProfiles";
  import { flows, runFlowOn, runFlowJoined, joinsBatch, newStep, stepText, STEPS_OF, isLastOnly, isFirstOnly, type Flow, type FlowKind, type Step } from "../../flows";
  import { askDir } from "./shared";
  import Icon from "../Icon.svelte";
  import SelectField from "../ui/SelectField.svelte";
  import Slider from "../ui/Slider.svelte";
  import NumberField from "../ui/NumberField.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import JobStatus from "../ui/JobStatus.svelte";

  export let selection: FileEntry[];
  export let category: FlowKind;

  const job = createJob();
  const busy = job.busy;

  // O que se edita é unha copia: «Gardar» é o que cambia o fluxo gardado.
  let currentId = "";
  let name = "";
  let steps: Step[] = [];
  $: mine = $flows.filter((f) => f.kind === category);
  $: fresh = !mine.some((f) => f.id === currentId);
  $: if (fresh && currentId) pick("");

  function pick(id: string) {
    currentId = id;
    const f = $flows.find((x) => x.id === id);
    name = f?.name ?? "";
    steps = f ? structuredClone(f.steps) : category === "imaxe" ? [newStep("resize"), newStep("compress")] : [{ ...newStep("profile"), ...profileStep("universal") } as Step];
  }
  pick("");

  function profileStep(id: string): Partial<Step> {
    const v = profileValues(id);
    const label = id.startsWith("user:") ? ($savedProfiles.find((x) => `user:${x.id}` === id)?.name ?? "") : $t(PROFILES[id]?.label ?? "");
    return { id, label, v: v ?? {} } as Partial<Step>;
  }
  $: profileOptions = [
    ...Object.entries(PROFILES).filter(([id]) => id !== "custom").map(([id, p]) => ({ value: id, label: $t(p.label) })),
    ...$savedProfiles.map((x) => ({ value: `user:${x.id}`, label: `★ ${x.name}` })),
  ];
  function setProfile(i: number, id: string) {
    steps[i] = { ...(steps[i] as Step), ...profileStep(id) } as Step;
    steps = steps;
  }

  const FORMATS = ["jpg", "png", "webp", "avif"];
  // «Quedar só co son» pecha o fluxo (nada despois); «Unir os vídeos» só vai unha vez e ao principio.
  $: endsWithAudio = steps.length > 0 && isLastOnly(steps[steps.length - 1].t);
  $: addable = STEPS_OF[category].filter((x) => !((isLastOnly(x) || isFirstOnly(x)) && steps.some((s) => s.t === x)) && (isFirstOnly(x) || !endsWithAudio));
  const ADD_LABEL: Record<string, string> = { resize: "Redimensionar", compress: "Comprimir", convert: "Converter", profile: "Comprimir vídeo", mute: "Quitar o son", audio: "Quedar só co son", join: "Unir os vídeos" };
  $: addOptions = [{ value: "", label: $t("Engadir un paso…") }, ...addable.map((x) => ({ value: x, label: $t(ADD_LABEL[x]) }))];
  let addValue = "";
  function add(v: string | number) {
    const k = String(v) as Step["t"];
    addValue = "";
    if (!k) return;
    const s = newStep(k);
    // «Unir» vai sempre ao principio.
    if (k === "join") {
      steps = [s, ...steps];
      return;
    }
    steps = k === "profile" ? [...steps, { ...s, ...profileStep("universal") } as Step] : [...steps, s];
  }
  function move(i: number, by: -1 | 1) {
    const j = i + by;
    if (j < 0 || j >= steps.length) return;
    // «Só o son» vai sempre ao final e «Unir» ao principio.
    if (isLastOnly(steps[i].t) || isLastOnly(steps[j].t) || isFirstOnly(steps[i].t) || isFirstOnly(steps[j].t)) return;
    [steps[i], steps[j]] = [steps[j], steps[i]];
    steps = steps;
  }
  const remove = (i: number) => (steps = steps.filter((_, k) => k !== i));

  function save() {
    const n = name.trim();
    if (!n || !steps.length) return;
    const id = currentId || Math.random().toString(36).slice(2, 9);
    const f: Flow = { id, name: n, kind: category, steps: structuredClone(steps) };
    flows.update((l) => (l.some((x) => x.id === id) ? l.map((x) => (x.id === id ? f : x)) : [...l, f]));
    currentId = id;
    toast(tr("Fluxo «{name}» gardado.", { name: n }));
  }
  let asking = false;
  function del() {
    flows.update((l) => l.filter((x) => x.id !== currentId));
    asking = false;
    pick("");
  }

  let results: { name: string; state: "agarda" | "feito" | "erro"; text?: string }[] = [];
  $: canRun = steps.length > 0 && !$busy;

  async function run() {
    const dir = await askDir(selection[0].path);
    if (!dir) return;
    const flow: Flow = { id: currentId || "fluxo", name: name.trim() || tr("Fluxo"), kind: category, steps: structuredClone(steps) };
    const files = [...selection];
    const joined = category === "video" && joinsBatch(flow) && files.length > 1;
    results = joined ? [{ name: `${files[0].name} + ${files.length - 1}`, state: "agarda" }] : files.map((f) => ({ name: f.name, state: "agarda" }));
    await job.run(
      TRASNO.convertendo,
      fallo("convertendo"),
      async () => {
        if (joined) {
          const r = await runFlowJoined(flow, files, dir);
          const from = files.reduce((n, f) => n + (f.size ?? 0), 0);
          results = [{ name: results[0].name, state: "feito", text: `${from ? `${formatBytes(from)} → ` : ""}${formatBytes(r.bytes)}` }];
          return tr("Feito! Xuntei {n} vídeos e pasei o resultado polo fluxo en {dir}: de {from} a {to}.", { n: files.length, dir: fileNameOf(dir), from: formatBytes(from), to: formatBytes(r.bytes) });
        }
        let cursor = 0;
        let before = 0;
        let after = 0;
        const worker = async () => {
          while (cursor < files.length) {
            const i = cursor++;
            const f = files[i];
            try {
              const r = await runFlowOn(flow, f, dir);
              before += f.size ?? 0;
              after += r.bytes;
              results[i] = { name: f.name, state: "feito", text: `${f.size ? `${formatBytes(f.size)} → ` : ""}${formatBytes(r.bytes)}` };
            } catch (e) {
              if (isCancelled(e)) throw e;
              results[i] = { name: f.name, state: "erro", text: errText(e) };
            }
            results = results;
          }
        };
        await Promise.all(Array.from({ length: Math.min(workersFor(category === "imaxe" ? 3 : 1, category === "video"), files.length) }, worker));
        const bad = results.filter((r) => r.state === "erro").length;
        if (bad === files.length) throw new Error(results.find((r) => r.state === "erro")?.text ?? "");
        return bad
          ? tr("Vaites! {bad} de {total} {total:ficheiro|ficheiros} {bad:escapóuseme|escapáronseme}.", { bad, total: files.length })
          : tr("Feito! Pasei {n} {n:ficheiro|ficheiros} polo fluxo en {dir}: de {from} a {to}.", { n: files.length, dir: fileNameOf(dir), from: formatBytes(before), to: formatBytes(after) });
      },
      name.trim() || tr("Fluxo"),
    );
  }
</script>

<div class="stack">
  <PanelInfo text={$t("Un fluxo son varios pasos que se aplican seguidos a cada ficheiro. Exemplo: redimensionar, comprimir e pasar a WebP. Gárdase só o resultado final.")} />

  <div class="group">
    <SelectField
      label={$t("Fluxo")}
      value={currentId}
      on:change={(e) => pick(String(e.detail))}
      options={[{ value: "", label: $t("Novo fluxo") }, ...mine.map((f) => ({ value: f.id, label: `★ ${f.name}` }))]}
      disabled={$busy}
    />
    <label class="nm">
      <span class="lab">{$t("Nome")}</span>
      <input bind:value={name} maxlength="40" placeholder={$t("Nome do fluxo")} aria-label={$t("Nome do fluxo")} disabled={$busy} />
    </label>
  </div>

  <ol class="steps">
    {#each steps as s, i (i + s.t)}
      <li class="step">
        <div class="head">
          <span class="n">{i + 1}</span>
          <span class="st">{stepText(s)}</span>
          <button class="ib" on:click={() => move(i, -1)} disabled={$busy || i === 0 || isLastOnly(s.t) || isFirstOnly(s.t) || isFirstOnly(steps[i - 1]?.t)} title={$t("Adiantar")} aria-label={$t("Adiantar")}><Icon name="up" size={15} /></button>
          <button class="ib" on:click={() => move(i, 1)} disabled={$busy || i === steps.length - 1 || isLastOnly(s.t) || isFirstOnly(s.t) || isLastOnly(steps[i + 1]?.t)} title={$t("Atrasar")} aria-label={$t("Atrasar")}><Icon name="down" size={15} /></button>
          <button class="ib" on:click={() => remove(i)} disabled={$busy} title={$t("Quitar paso")} aria-label={$t("Quitar paso")}><Icon name="close" size={15} /></button>
        </div>
        {#if s.t === "resize"}
          <NumberField label={$t("Lado máximo")} unit="px" min={16} max={20000} bind:value={s.side} def={1920} disabled={$busy} />
        {:else if s.t === "compress"}
          <Slider label={$t("Calidade")} unit="%" min={10} max={100} bind:value={s.quality} def={80} />
        {:else if s.t === "convert"}
          <SelectField label={$t("Formato de saída")} bind:value={s.to} options={FORMATS.map((f) => ({ value: f, label: f.toUpperCase() }))} def="webp" disabled={$busy} />
          <Slider label={$t("Calidade")} unit="%" min={10} max={100} bind:value={s.quality} def={80} />
        {:else if s.t === "profile"}
          <SelectField label={$t("Perfil de saída")} value={s.id} on:change={(e) => setProfile(i, String(e.detail))} options={profileOptions} disabled={$busy} />
          <Toggle label={$t("Limitar o tamaño")} bind:checked={s.limit} hint={$t("O resultado non pasa deste tamaño. Se o orixinal xa o pasa, axusta a calidade ata que caiba.")} disabled={$busy} />
          {#if s.limit}
            <NumberField label={$t("Tamaño máximo")} unit="GB" min={0.01} max={500} step={0.01} bind:value={s.maxGb} def={2} disabled={$busy} />
          {/if}
        {:else if s.t === "join"}
          <SelectField label={$t("Como unir")} hint={$t("Os vídeos xúntanse na orde da lista de ficheiros; arrástraos para cambiala.")} value={s.recode ? "recode" : "copy"} on:change={(e) => (steps[i] = { t: "join", recode: e.detail === "recode" })} options={[{ value: "copy", label: $t("Sen recodificar (rápido, mesmo formato)") }, { value: "recode", label: $t("Recodificando (valen formatos e tamaños distintos)") }]} disabled={$busy} />
        {:else if s.t === "audio"}
          <SelectField label={$t("Formato de saída")} bind:value={s.to} options={[{ value: "mp3", label: "MP3" }, { value: "m4a", label: "M4A" }]} def="mp3" disabled={$busy} />
        {/if}
      </li>
    {/each}
  </ol>

  {#if addable.length}
    <SelectField label="" bind:value={addValue} on:change={(e) => add(e.detail)} options={addOptions} disabled={$busy} />
  {/if}

  <div class="acts">
    <button class="btn" on:click={save} disabled={$busy || !name.trim() || !steps.length}>{$t("Gardar fluxo")}</button>
    {#if currentId}
      {#if asking}
        <button class="btn danger" on:click={del}>{$t("Si, borrar")}</button>
        <button class="btn" on:click={() => (asking = false)}>{$t("Seguir")}</button>
      {:else}
        <button class="btn ghost" on:click={() => (asking = true)} disabled={$busy}>{$t("Borrar fluxo")}</button>
      {/if}
    {/if}
  </div>

  <button class="btn primary block" on:click={run} disabled={!canRun}>
    {$t("Pasar {n} {n:ficheiro|ficheiros} polo fluxo", { n: selection.length })}
  </button>

  {#if results.length}
    <ul class="results">
      {#each results as r}
        <li class={r.state}>
          <span class="rname" title={r.text}>{r.name}</span>
          <span class="rstate">{r.state === "feito" ? r.text : r.state === "erro" ? $t("erro") : "…"}</span>
        </li>
      {/each}
    </ul>
  {/if}

  <JobStatus {job} />
</div>

<style>
  .nm { display: flex; flex-direction: column; gap: 0.2rem; }
  .lab { font-size: var(--fs-sm); color: var(--text-muted); }
  .nm input { height: var(--control-h); background: var(--bg-input); color: var(--text); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); padding: 0 0.6rem; font: inherit; }
  .nm input:focus { outline: none; border-color: var(--accent); }
  .steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.6rem; }
  .step { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.6rem 0.7rem; border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-card); }
  .head { display: flex; align-items: center; gap: 0.4rem; }
  .n { width: 1.2rem; color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .st { flex: 1; min-width: 0; font-weight: var(--fw-medium); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ib { display: grid; place-items: center; width: 32px; height: 32px; padding: 0; background: none; border: none; border-radius: var(--radius-sm); color: var(--text-muted); }
  .ib:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
  .ib:disabled { opacity: 0.35; }
  .acts { display: flex; gap: 0.5rem; flex-wrap: wrap; }
</style>
