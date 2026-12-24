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

  import { health } from '../../lib/health/health.svelte'
  import { boldParts } from '../../lib/health/health'
  import { plural } from '../../lib/format'
  import type { ConnectorInfo } from '../../lib/types'
  import Advanced from '../settings/Advanced.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'

  interface Props {
    info: ConnectorInfo
  }
  let { info }: Props = $props()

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
  <SettingsSection title={form.title}>
    <div class="set-pad body">
      <p>{form.lead}</p>
      <div class="set-buttons">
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
        <p class="set-problem" role="alert">{tooBig}</p>
      {/if}

      {#if problem}
        <p class="set-problem" role="alert">The import stopped: {problem}</p>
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
          <p role="status">
            {plural(skipped.length, 'kind')} of record left out, counted and still in the file: {skipped
              .map(([name, count]) => `${name} ${count.toLocaleString()}`)
              .join(', ')}.
          </p>
        {/if}
      {/if}
    </div>

    {#if form.steps.length > 0}
      <Advanced label={form.stepsTitle}>
        <ol class="set-pad how">
          {#each form.steps as step, i (i)}
            <li>{@render bold(step)}</li>
          {/each}
        </ol>
      </Advanced>
    {/if}
  </SettingsSection>
{/if}

<style>
  .body > * + * {
    margin-top: var(--sp-3);
  }
  .body {
    overflow-wrap: anywhere;
  }
  .hidden {
    display: none;
  }
  .how {
    margin: 0;
    padding-left: calc(var(--set-inset, var(--sp-4)) + 1.4em);
  }
  .how li + li {
    margin-top: var(--sp-1);
  }
  .how b {
    font-weight: 600;
    color: var(--fg);
  }
  .report {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3) var(--sp-6);
    margin-bottom: 0;
  }
  .report div {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  dt {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  dd {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  :global([data-phone]) .set-buttons .btn {
    flex: 1 1 10em;
  }
</style>
