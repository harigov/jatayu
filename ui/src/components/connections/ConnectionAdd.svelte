<script lang="ts">
  // Adding a connection: pick what it is, then fill in what that needs.
  //
  // A preset is only a starting form -- its URL or command, its kind of
  // sign-in, and the few things it cannot work without -- and every field
  // stays editable afterwards, so a service nobody listed is the two "custom"
  // entries and a server that moved is a changed URL. Nothing is sent until
  // Save, and what Save needs is said beside the field that lacks it.

  import { connections } from '../../lib/connections/connections.svelte'
  import { app } from '../../lib/state.svelte'
  import {
    cleanPatch,
    formFromPreset,
    formProblem,
    type ConnectionForm,
  } from '../../lib/connections/connections'
  import { openExternal } from '../../lib/shell/open-external'
  import type { ConnectionPreset, ConnectionView } from '../../lib/types'
  import ConnectionFields from './ConnectionFields.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import TextRow from '../settings/TextRow.svelte'

  let {
    onadded,
    oncancel,
  }: {
    /** Saved: the new connection, to open. */
    onadded: (added: ConnectionView) => void
    oncancel: () => void
  } = $props()

  /** The services first, in the catalogue's order, and the two blanks last.
   *  Where programs can't be added from here, the ones that run one are not
   *  offered. */
  const presets = $derived(
    [...connections.presets]
      .filter((p) => p.transport.type !== 'stdio' || app.mayAddPrograms)
      .sort((a, b) => Number(a.key.startsWith('custom-')) - Number(b.key.startsWith('custom-'))),
  )

  let preset = $state<ConnectionPreset | null>(null)
  let form = $state<ConnectionForm | null>(null)
  let saving = $state(false)

  function choose(p: ConnectionPreset) {
    preset = p
    form = formFromPreset(
      p,
      connections.connections.map((v) => v.connection.name),
    )
  }
  function back() {
    preset = null
    form = null
  }

  const problem = $derived(form ? formProblem(form, preset) : null)

  async function save() {
    if (!form || problem || saving) return
    saving = true
    try {
      const sent: ConnectionForm = $state.snapshot(form)
      sent.secrets = cleanPatch(sent.secrets)
      const added = await connections.add(sent)
      if (added) onadded(added)
    } finally {
      saving = false
    }
  }

  function kindLabel(p: ConnectionPreset): string {
    return p.transport.type === 'stdio'
      ? `Runs a program on ${app.vaultPlaceShort}`
      : 'Over the web'
  }
</script>

{#if !form || !preset}
  <SettingsSection
    title="Choose a service"
    note="You can change it later. Add a service twice for two accounts."
    plain
  >
    <ul class="presets">
      {#each presets as p (p.key)}
        <li>
          <button class="preset" onclick={() => choose(p)}>
            <b>{p.name}</b>
            <span>{p.description}</span>
            <small>{kindLabel(p)}</small>
          </button>
        </li>
      {/each}
    </ul>
    {#if !app.mayAddPrograms && app.can('runPrograms')}
      <p class="hint left-out">
        {app.onSharedServer
          ? 'Connections that run a program aren’t available on a shared server.'
          : 'Add a connection that runs a program on the computer that holds your vault.'}
      </p>
    {/if}
    <div class="set-buttons end actions">
      <button class="btn" onclick={oncancel}>Cancel</button>
    </div>
  </SettingsSection>
{:else}
  {#snippet where()}
    {#if preset?.helpUrl}
      {@const url = preset.helpUrl}
      <button class="set-textlink" onclick={() => void openExternal(url)}>Where to find this</button
      >
    {/if}
  {/snippet}
  <SettingsSection
    title={preset.name}
    note={preset.help || undefined}
    aside={preset.helpUrl ? where : undefined}
  >
    <TextRow
      label="Name"
      hint="Jatayu calls it this. Give two accounts different names."
      value={form.name}
      placeholder="Work Slack"
      oninput={(name: string) => {
        if (form) form.name = name
      }}
    />

    {#key preset.key}
      <ConnectionFields
        bind:transport={form.transport}
        bind:auth={form.auth}
        bind:secrets={form.secrets}
        needs={preset.needs}
      />
    {/key}

    <div class="set-pad foot">
      {#if problem}<p class="problem" role="status">{problem}</p>{/if}
      {#if connections.error}<p class="error" role="alert">{connections.error}</p>{/if}
      <div class="set-buttons">
        <button class="btn" onclick={back}>Back</button>
        <span class="spacer"></span>
        <button class="btn" onclick={oncancel}>Cancel</button>
        <button class="btn btn-primary" disabled={!!problem || saving} onclick={() => void save()}>
          {saving ? 'Adding…' : 'Add connection'}
        </button>
      </div>
    </div>
  </SettingsSection>
{/if}

<style>
  .left-out {
    margin: var(--sp-3) 0 0;
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .preset {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    width: 100%;
    height: 100%;
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    text-align: left;
    transition: background var(--fast) var(--ease);
  }
  .preset:hover {
    background: var(--bg-active);
  }
  .preset b {
    font-size: var(--text-base);
    font-weight: 600;
  }
  .preset span {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-muted);
  }
  .preset small {
    margin-top: auto;
    padding-top: var(--sp-1);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .actions {
    margin-top: var(--sp-4);
  }
  .foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .spacer {
    flex: 1;
  }
</style>
