<script lang="ts">
  // Settings → Import & export: leaving with your writing, and coming back with it.
  //
  // The page is deliberately two halves, and they are not symmetrical. Export is one press away: it is a read, it cannot
  // lose anything, and asking somebody to confirm a copy of their own diary
  // would be theatre. Import is three steps -- choose a file, be told what is
  // in it, then decide -- because `replace` overwrites records somebody
  // wrote, and a dialog that only says "are you sure?" is a dialog that gets
  // clicked through.
  //
  // Neither half knows what an app is. The list of things to tick comes from
  // `list_parts`, which every app answers for itself; adding a sixth app puts
  // a row here without this file being opened.

  import { giveWord } from '../../../lib/files/handoff'
  import { dateFormat, humanBytes, plural } from '../../../lib/format'
  import { practice } from '../../../lib/practice/practice.svelte'
  import { picksByDialog, transfer } from '../../../lib/settings/transfer.svelte'
  import { app } from '../../../lib/state.svelte'
  import Loading from '../../ui/Loading.svelte'
  import Icon from '../../ui/Icon.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let picker = $state<HTMLInputElement | null>(null)

  // Loaded once when the tab is first opened rather than on every mount:
  // `list_parts` counts records in every app, which is a handful of queries
  // and no reason to run them again for somebody switching tabs.
  if (transfer.parts === null) void transfer.load()

  const parts = $derived(transfer.parts ?? [])
  const chosen = $derived(parts.filter((p) => transfer.chosen.has(p.id)))
  const records = $derived(chosen.reduce((sum, p) => sum + p.records, 0))
  const anyMedia = $derived(chosen.some((p) => p.media))
  // How much the attachments come to, asked for once there is a reason to
  // say it: counting walks the whole media folder (`app.mediaBytes`).
  let mediaBytes = $state(0)
  let mediaAsked = false
  $effect(() => {
    if (!anyMedia || mediaAsked) return
    mediaAsked = true
    void app.mediaBytes().then((n) => (mediaBytes = n ?? 0))
  })
  const MODES: { value: typeof transfer.mode; label: string }[] = [
    { value: 'skip', label: 'Only add what’s missing' },
    { value: 'replace', label: 'Replace what’s here' },
  ]

  const stage = $derived(transfer.stage)
  const incoming = $derived(transfer.incoming)

  function offer(e: Event) {
    const file = (e.currentTarget as HTMLInputElement).files?.[0]
    if (file) void transfer.offerFile(file)
    // Cleared so that choosing the same file twice in a row still fires.
    ;(e.currentTarget as HTMLInputElement).value = ''
  }

  function startImport() {
    if (picksByDialog) void transfer.chooseFile()
    else picker?.click()
  }

  /** Cards are brought in by Practice's own sheet, which previews them. */
  async function importCards() {
    if (await app.goTo('practice')) {
      practice.sheet = { kind: 'import', topicId: null, fileId: null }
    }
  }
</script>

<!-- Said first, where somebody deciding between the two is looking, and with
     the way to the other one. -->
<div class="set-card set-notice">
  <LinkRow
    label="This is not a backup"
    hint="Backups are encrypted and keep everything. Exports are plain files."
    tab="backup"
  />
</div>

<SettingsSection
  title="Export"
  note="A zip of plain, unencrypted files. Keep it as safe as your diary."
  info="Journal and notes are Markdown, calendars .ics, shelves and tracking CSV. You don’t need Jatayu to open them."
>
  {#if transfer.parts === null}
    <div class="set-pad"><Loading label="Counting what you have…" /></div>
  {:else}
    <ul class="set-list">
      {#each parts as part (part.id)}
        <li>
          <label class="tick">
            <input
              type="checkbox"
              checked={transfer.chosen.has(part.id)}
              onchange={() => transfer.toggle(part.id)}
            />
            <span>
              <b>
                {part.label}
                <small class="records">{part.records.toLocaleString()}</small>
              </b>
              <small>{part.summary}</small>
            </span>
          </label>
        </li>
      {/each}
    </ul>

    {#if anyMedia}
      <SwitchRow
        label="Include photographs, video and cover art"
        hint={mediaBytes > 0
          ? `About ${humanBytes(mediaBytes)}. Without them you get the text only.`
          : 'Without them you get the text only.'}
        checked={transfer.media}
        onchange={(on: boolean) => (transfer.media = on)}
      />
    {/if}

    <div class="set-pad set-buttons">
      <button
        type="button"
        class="btn btn-outline"
        disabled={transfer.busy || chosen.length === 0}
        onclick={() => transfer.exportNow()}
      >
        {records ? `${giveWord} ${plural(records, 'item')}…` : `${giveWord}…`}
      </button>
      {#if chosen.length === 0}<span>Check at least one to {giveWord.toLowerCase()}.</span>{/if}
    </div>
  {/if}
</SettingsSection>

<SettingsSection
  title="Import"
  note="A Jatayu export or a zip of Markdown files. You preview it first."
>
  {#if incoming}
    <div class="set-pad">
      <p class="file"><Icon name="upload" size={14} /> {incoming.name}</p>
      {#if incoming.manifest.vault}
        <p>
          Exported from <b>{incoming.manifest.vault}</b>
          {#if incoming.manifest.exportedAt}
            on {dateFormat({}).format(new Date(incoming.manifest.exportedAt))}
          {/if}.
        </p>
      {/if}
    </div>

    <ul class="set-list">
      {#each incoming.manifest.parts as part (part.id)}
        <li>
          <label class="tick" class:off={!part.imports}>
            <input
              type="checkbox"
              disabled={!part.imports}
              checked={transfer.importing.has(part.id)}
              onchange={() => transfer.toggleImport(part.id)}
            />
            <span>
              <b>
                {part.label}
                <small class="records">
                  {part.records
                    ? part.records.toLocaleString()
                    : plural(part.files, 'file', 'files')}
                </small>
              </b>
              {#if !part.imports}
                <small>This part is for reading only and isn’t imported.</small>
              {/if}
            </span>
          </label>
        </li>
      {/each}
    </ul>

    <ChoiceRow
      label="If something is already here"
      hint={transfer.mode === 'skip'
        ? 'Keeps what you have. Nothing is overwritten.'
        : 'Replaces your copy with the one in the file.'}
      info={transfer.mode === 'replace'
        ? 'Use this after editing an export. It replaces what you have.'
        : undefined}
      value={transfer.mode}
      options={MODES}
      onchange={(mode: typeof transfer.mode) => (transfer.mode = mode)}
    />

    <div class="set-pad set-buttons end">
      <button
        type="button"
        class="btn"
        disabled={transfer.busy}
        onclick={() => transfer.cancelImport()}
      >
        Cancel
      </button>
      <button
        type="button"
        class="btn"
        class:btn-primary={transfer.mode === 'skip'}
        class:btn-danger={transfer.mode === 'replace'}
        disabled={transfer.busy || transfer.importing.size === 0}
        onclick={() => transfer.importNow()}
      >
        {transfer.mode === 'replace' ? 'Replace and import' : 'Import'}
      </button>
    </div>
  {:else}
    <ActionRow
      label="From a file"
      button="Choose a file…"
      disabled={transfer.busy}
      onclick={startImport}
    />
    {#if app.canShow('practice')}
      <ActionRow
        label="Cards"
        hint="An Anki deck, a spreadsheet or a list, into Practice."
        button="Import…"
        onclick={importCards}
      />
    {/if}
  {/if}

  {#if transfer.result}
    <div class="set-pad report">
      <p>
        <b>
          {transfer.result.added.toLocaleString()} added,
          {transfer.result.replaced.toLocaleString()} replaced,
          {transfer.result.skipped.toLocaleString()} unchanged.
        </b>
      </p>
      <!-- One unreadable file in four hundred should not have cost the other
           three hundred and ninety-nine, and it must not pass unmentioned
           either. Both halves of that are here. -->
      {#each transfer.result.reports.filter((r) => r.problems.length) as report (report.part)}
        <p class="problem">
          <b>{report.part}</b>
          {#each report.problems.slice(0, 5) as problem (problem)}
            <small>{problem}</small>
          {/each}
          {#if report.problems.length > 5}
            <small>…and {report.problems.length - 5} more.</small>
          {/if}
        </p>
      {/each}
    </div>
  {/if}
</SettingsSection>

<!-- The page's own picker, for a browser and a phone. Hidden
     rather than absent: it is what the button presses when there is no
     platform dialog to open. -->
<input
  hidden
  type="file"
  accept=".zip,application/zip,application/x-zip-compressed"
  bind:this={picker}
  onchange={offer}
/>

{#if stage.at === 'working'}
  <p class="working">
    {stage.what}…
    {#if stage.total > 0}
      <span>{humanBytes(stage.done)} of {humanBytes(stage.total)}</span>
    {/if}
  </p>
{:else if stage.at === 'failed'}
  <p class="notice">{stage.message}</p>
{:else if transfer.outcome}
  <p class="notice good">{transfer.outcome}</p>
{/if}

<style>
  .set-list > li {
    padding: 0;
  }
  .tick {
    display: flex;
    flex: 1;
    gap: var(--sp-3);
    align-items: start;
    min-width: 0;
    padding: var(--sp-2) var(--set-inset, var(--sp-4));
    cursor: pointer;
  }
  .tick:hover {
    background: var(--bg-hover);
  }
  .tick.off {
    cursor: default;
    opacity: 0.6;
  }
  .tick input {
    flex: none;
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .tick span {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .tick b {
    display: flex;
    gap: var(--sp-2);
    align-items: baseline;
    font-size: var(--text-base);
    font-weight: 500;
  }
  .tick small {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  /* The count reads as a fact about the row rather than as part of its name,
     which is what stops "Journal 412" being read as a title. */
  .tick .records {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 400;
  }
  .file {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    color: var(--fg);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .working {
    display: flex;
    gap: var(--sp-2);
    align-items: baseline;
    margin-top: var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .working span {
    font-variant-numeric: tabular-nums;
  }
  .notice {
    margin-top: var(--sp-3);
  }

  .report p + p {
    margin-top: var(--sp-2);
  }
  .problem {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--danger);
  }

  .good {
    color: var(--fg-subtle);
  }
</style>
