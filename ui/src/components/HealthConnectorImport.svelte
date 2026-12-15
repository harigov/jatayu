<script lang="ts">
  // Bringing in a file with an imported connector (LibreView's CSV is the
  // first): the section its own description draws.
  //
  // The file is read here, in the page, and its text sent with this window's
  // time zone, because the times in a file are written in the zone it was
  // downloaded in. A reading already here is recognised and skipped, so
  // importing twice, or a file that overlaps what a fetch brought, adds
  // nothing twice. A file over the connector's size cap is refused before it
  // is read.
  //
  // What was not readable and what was left out (insulin, food and other
  // notes a file carries) are counted and said, as the Apple import does.

  import { health } from '../lib/health.svelte'
  import { boldParts } from '../lib/health'
  import { plural } from '../lib/format'
  import type { ConnectorInfo } from '../lib/types'

  interface Props {
    info: ConnectorInfo
  }
  let { info }: Props = $props()

  const id = $props.id()

  const form = $derived(info.import)
  const report = $derived(health.importReports[info.id])
  const problem = $derived(health.importErrors[info.id])

  let working = $state(false)
  let tooBig = $state('')
  let chooser = $state<HTMLInputElement | null>(null)

  const skipped = $derived(
    Object.entries(report?.skipped ?? {}).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])),
  )

  function megabytes(bytes: number): string {
    return `${Math.max(1, Math.round(bytes / (1024 * 1024))).toLocaleString()} MB`
  }

  async function onChoose(e: Event & { currentTarget: EventTarget & HTMLInputElement }) {
    const file = e.currentTarget.files?.[0]
    e.currentTarget.value = ''
    if (!file || working || !form) return
    tooBig = ''
    if (file.size > form.maxBytes) {
      tooBig = `That file is larger than ${megabytes(form.maxBytes)}, more than an import takes.`
      return
    }
    working = true
    try {
      await health.importFile(info.id, file)
    } finally {
      working = false
    }
  }
</script>

{#snippet bold(text: string)}
  {#each boldParts(text) as part, i (i)}{#if part.bold}<b>{part.text}</b
      >{:else}{part.text}{/if}{/each}
{/snippet}

{#if form}
  <section class="import" aria-labelledby="import-head-{id}">
    <span class="eyebrow" id="import-head-{id}">{form.title}</span>

    <p class="hint">{form.lead}</p>

    {#if form.steps.length > 0}
      <details class="how">
        <summary>{form.stepsTitle}</summary>
        <ol>
          {#each form.steps as step, i (i)}
            <li>{@render bold(step)}</li>
          {/each}
        </ol>
      </details>
    {/if}

    <div class="row">
      <button class="btn btn-outline" disabled={working} onclick={() => chooser?.click()}>
        {working ? 'Importing…' : form.button}
      </button>
      <input
        class="hidden"
        type="file"
        accept={form.accept.join(',')}
        tabindex="-1"
        aria-hidden="true"
        bind:this={chooser}
        onchange={(e) => void onChoose(e)}
      />
    </div>

    {#if tooBig}
      <p class="error" role="alert">{tooBig}</p>
    {/if}

    {#if problem}
      <p class="error" role="alert">The import stopped: {problem}</p>
    {/if}

    {#if report}
      <dl class="report" aria-label="What came in">
        <div>
          <dt>Readings added</dt>
          <dd>{report.samplesAdded.toLocaleString()}</dd>
        </div>
        <div>
          <dt>Already here</dt>
          <dd>{report.samplesDuplicate.toLocaleString()}</dd>
        </div>
        <div>
          <dt>Not readable</dt>
          <dd>{report.samplesRejected.toLocaleString()}</dd>
        </div>
      </dl>
      {#if skipped.length > 0}
        <p class="hint" role="status">
          {plural(skipped.length, 'kind')} of record left out, counted and still in the file: {skipped
            .map(([name, count]) => `${name} ${count.toLocaleString()}`)
            .join(', ')}.
        </p>
      {/if}
    {/if}
  </section>
{/if}

<style>
  .import {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .error {
    margin: 0;
  }
  .hidden {
    display: none;
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .how summary {
    cursor: pointer;
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--accent);
  }
  .how ol {
    margin: var(--sp-2) 0 0;
    padding-left: 1.4em;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .how b {
    font-weight: 600;
    color: var(--fg);
  }
  .report {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3) var(--sp-6);
    margin: 0;
  }
  .report div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  dt {
    font-size: var(--text-xs);
    color: var(--fg-faint);
  }
  dd {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  :global([data-phone]) .how summary {
    display: flex;
    align-items: center;
    min-height: 44px;
  }
  :global([data-phone]) .row .btn {
    flex: 1 1 10em;
  }
</style>
