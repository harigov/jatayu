<script lang="ts">
  // Adding a connection: pick what it is, then fill in what that needs.
  //
  // A preset is only a starting form -- its URL or command, its kind of
  // sign-in, and the few things it cannot work without -- and every field
  // stays editable afterwards, so a service nobody listed is the two "custom"
  // entries and a server that moved is a changed URL. Nothing is sent until
  // Save, and what Save needs is said beside the field that lacks it.
  //
  // There are more services than can be read at a glance, so the list is under
  // headings, each with its few best known until the rest are asked for, and
  // has a search, which also offers the blank forms: a service that is not
  // here is one address away.

  import { tick } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { connections } from '../../lib/connections/connections.svelte'
  import { app } from '../../lib/state.svelte'
  import {
    cleanPatch,
    effortLabel,
    formFromPreset,
    formProblem,
    isBlank,
    offeredPresets,
    presetGroups,
    presetNote,
    type ConnectionForm,
  } from '../../lib/connections/connections'
  import { phone } from '../../lib/phone/phone.svelte'
  import { openExternal } from '../../lib/shell/open-external'
  import type { ConnectionPreset, ConnectionView } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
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

  const presets = $derived(
    offeredPresets(connections.presets, {
      mayAddPrograms: app.mayAddPrograms,
      ownComputer: app.can('runPrograms') && !app.onSharedServer,
    }),
  )
  /** How many a heading has before "Show all": whole rows of one, two or
   *  three. */
  const FEW = 6
  /** Headings with all of theirs out. */
  const opened = new SvelteSet<string>()

  let query = $state('')
  const groups = $derived(presetGroups(presets, query))
  /** For a service that is not listed. */
  const blanks = $derived(presets.filter(isBlank))

  let preset = $state<ConnectionPreset | null>(null)
  let form = $state<ConnectionForm | null>(null)
  let saving = $state(false)
  let root = $state<HTMLElement | null>(null)

  /** `name` is what was searched for, when nothing was found under it. */
  async function choose(p: ConnectionPreset, name?: string) {
    preset = p
    form = formFromPreset(
      name ? { ...p, name } : p,
      connections.connections.map((v) => v.connection.name),
    )
    // The list is longer than the form: start the form at its top.
    await tick()
    root?.scrollIntoView({ block: 'nearest' })
  }
  async function back() {
    const left = preset?.key
    preset = null
    form = null
    await tick()
    root?.querySelector(`[data-preset="${left}"]`)?.scrollIntoView({ block: 'center' })
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      const first = groups[0]?.presets[0]
      if (query.trim() && first) void choose(first)
    } else if (e.key === 'Escape' && query) {
      // Claimed here, so that it does not also close what is behind.
      e.preventDefault()
      e.stopPropagation()
      query = ''
    }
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
</script>

<div class="add" bind:this={root}>
  {#if !form || !preset}
    {#snippet cancel()}
      <button class="btn btn-sm" onclick={oncancel}>Cancel</button>
    {/snippet}
    <SettingsSection
      title="Choose a service"
      note="You can change it later. Add a service twice for two accounts."
      aside={cancel}
      plain
    >
      <input
        class="field find"
        type="search"
        placeholder="Search services"
        aria-label="Search services"
        spellcheck="false"
        autocomplete="off"
        bind:value={query}
        use:focusOnMount={!phone.on}
        {onkeydown}
      />
      {#each groups as group (group.category)}
        {@const all = !group.category || opened.has(group.category)}
        {#if group.title}<h4 class="eyebrow">{group.title}</h4>{/if}
        <ul class="presets">
          {#each all ? group.presets : group.presets.slice(0, FEW) as p (p.key)}
            <li>
              <button class="preset" data-preset={p.key} onclick={() => void choose(p)}>
                <b>{p.name}</b>
                <span>{p.description}</span>
                <small>{effortLabel(p, app.vaultPlaceShort)}</small>
              </button>
            </li>
          {/each}
        </ul>
        {#if group.category && group.presets.length > FEW}
          {@const category = group.category}
          <button
            class="btn btn-sm more"
            aria-expanded={all}
            onclick={() => (all ? opened.delete(category) : opened.add(category))}
          >
            {all ? 'Show fewer' : `Show all ${group.presets.length}`}
          </button>
        {/if}
      {/each}
      {#if query.trim()}
        <div class="unlisted" role="status">
          <span>
            {groups.length === 0 ? `“${query.trim()}” isn’t listed.` : 'Not what you’re after?'}
            You can add a service yourself if it works with MCP.
          </span>
          {#each blanks as p (p.key)}
            <button
              class="btn btn-sm btn-outline"
              onclick={() => void choose(p, groups.length === 0 ? query.trim() : undefined)}
            >
              {p.transport.type === 'http' ? 'Add by address' : 'Add a program'}
            </button>
          {/each}
        </div>
      {/if}
      {#if !app.mayAddPrograms && app.can('runPrograms')}
        <p class="hint left-out">
          {app.onSharedServer
            ? 'Connections that run a program aren’t available on a shared server.'
            : 'Add a connection that runs a program on the computer that holds your vault.'}
        </p>
      {/if}
    </SettingsSection>
  {:else}
    {#snippet where()}
      {#if preset?.helpUrl}
        {@const url = preset.helpUrl}
        <button class="set-textlink" onclick={() => void openExternal(url)}
          >Where to find this</button
        >
      {/if}
    {/snippet}
    <SettingsSection
      title={preset.name}
      note={presetNote(preset) || undefined}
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
          {preset}
        />
      {/key}

      <div class="set-pad foot">
        {#if problem}<p class="problem" role="status">{problem}</p>{/if}
        {#if connections.error}<p class="error" role="alert">{connections.error}</p>{/if}
        <div class="set-buttons">
          <button class="btn" onclick={() => void back()}>Back</button>
          <span class="spacer"></span>
          <button class="btn" onclick={oncancel}>Cancel</button>
          <button
            class="btn btn-primary"
            disabled={!!problem || saving}
            onclick={() => void save()}
          >
            {saving ? 'Adding…' : 'Add connection'}
          </button>
        </div>
      </div>
    </SettingsSection>
  {/if}
</div>

<style>
  .find {
    width: 100%;
  }
  .eyebrow {
    margin: var(--sp-5) 0 var(--sp-2);
  }
  .more {
    margin-top: var(--sp-2);
  }
  .left-out {
    margin: var(--sp-3) 0 0;
  }
  .unlisted {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    margin-top: var(--sp-4);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .unlisted span {
    flex: 1;
    min-width: 14rem;
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .find + .presets {
    margin-top: var(--sp-4);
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

  .foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .spacer {
    flex: 1;
  }
</style>
