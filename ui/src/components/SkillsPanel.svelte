<script lang="ts">
  // Processes the assistant follows for a certain kind of request. Written
  // here by hand, or written by the assistant itself and left as a
  // proposal for a yes or a no -- see `AssistantPanes.svelte`'s "Waiting
  // for you" pane and `SkillProposalPreview.svelte` for that path. Either
  // way this is where every skill ends up, and where one already switched
  // off is turned back on: the assistant may create, change and delete a
  // skill, but never re-enable one, which is why `editing.enabled` here has
  // no counterpart in what it can ask for. See
  // `jatayu_core::agent::Skill`'s module docs, "Skills, and progressive
  // disclosure". A skill's name and description are the only part that
  // reaches every conversation, as an index the assistant is told to load
  // from before it acts on a matching request; the instructions themselves
  // are read in full only when it actually does, through `read_skill`.
  //
  // The shape here is Routines', not Memory's: a skill is a short form with
  // several fields rather than one sentence typed and blurred, so it gets an
  // explicit editor with a Save and a Cancel the same way a routine does,
  // not an autosaving line.
  //
  // Below the person's own skills sit the ready-made ones that ship with the
  // app, written as Markdown in `crates/jatayu-core/skills/`. They are on
  // from the start, and in `list_skills` like any other; `skill_library` says
  // which those are and what each ships as. One can be switched off or edited
  // but not deleted, and one the person changed can be put back.

  import { onDestroy } from 'svelte'
  import { api } from '../lib/api'
  import { notify } from '../lib/notify.svelte'
  import { closesOnBack } from '../lib/phone.svelte'
  import { proposals } from '../lib/proposals.svelte'
  import type { LibrarySkillEntry, Skill, SkillId } from '../lib/types'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import EmptyState from './EmptyState.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'
  import TextRow from './settings/TextRow.svelte'

  let skills = $state<Skill[]>([])
  let loading = $state(true)
  let library = $state<LibrarySkillEntry[]>([])
  let editing = $state<Skill | null>(null)
  let pendingRestore = $state<LibrarySkillEntry | null>(null)
  let restoring = $state(false)
  let pendingDelete = $state<{ id: SkillId; name: string } | null>(null)

  /** The shipped skill `id` is a copy of; undefined for one of the person's own. */
  const shippedAs = (id: SkillId) => library.find((entry) => entry.added === id)
  const own = $derived(skills.filter((s) => !shippedAs(s.id)))
  const ready = $derived(skills.filter((s) => shippedAs(s.id)))
  /** Shipped ones that have stepped aside for a skill of the same name. */
  const aside = $derived(library.filter((entry) => entry.nameTaken))

  // A skill being written takes the place of the list; on a phone, back is Cancel.
  closesOnBack(
    () => editing !== null,
    () => cancelEdit(),
  )

  async function load() {
    loading = true
    // Loaded apart: a server too old to know the ready-made skills still
    // lists the person's own, and only the section below goes missing.
    const [own, shipped] = await Promise.allSettled([api.skills(), api.skillLibrary()])
    if (own.status === 'fulfilled') skills = own.value
    else notify.error(own.reason instanceof Error ? own.reason.message : String(own.reason))
    library = shipped.status === 'fulfilled' ? shipped.value : []
    loading = false
  }
  void load()

  // A skill proposal accepted from "Waiting for you" -- a different tab of
  // Settings, open in the same window -- does not come back as a change
  // event this window raises itself; see `onAccepted` on
  // `proposals.svelte.ts`. This is the one list that record went into, so
  // it is the one store this view has to reload for itself.
  const unsubscribeSkillAccepted = proposals.onAccepted('skill', () => load())
  onDestroy(unsubscribeSkillAccepted)

  async function draft() {
    try {
      editing = await api.newSkill()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  function edit(skill: Skill) {
    editing = { ...skill }
  }

  function cancelEdit() {
    editing = null
  }

  async function save() {
    const current = editing
    if (!current) return
    try {
      await api.saveSkill($state.snapshot(current))
      editing = null
      await load()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  /** A field of the skill being written. */
  function write(change: Partial<Skill>) {
    if (editing) Object.assign(editing, change)
  }

  async function toggle(skill: Skill) {
    try {
      await api.saveSkill({ ...$state.snapshot(skill), enabled: !skill.enabled })
      await load()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  async function restore() {
    const target = pendingRestore
    pendingRestore = null
    if (!target || restoring) return
    restoring = true
    try {
      await api.addLibrarySkill(target.slug)
      await load()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      restoring = false
    }
  }

  async function remove() {
    const target = pendingDelete
    pendingDelete = null
    if (!target) return
    try {
      await api.deleteSkill(target.id)
      if (editing?.id === target.id) editing = null
      await load()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }
</script>

<div class="panel">
  {#if !editing}
    <header class="head">
      {#if loading}<Loading />{/if}
      <span class="spacer"></span>
      <button class="btn btn-primary" onclick={() => void draft()}>New skill</button>
    </header>
  {/if}

  <div class="body">
    {#if editing}
      <div>
        <SettingsSection title="Skill">
          <TextRow
            label="Name"
            placeholder="Plan a trip"
            value={editing.name}
            oninput={(name: string) => write({ name })}
          />
          <TextRow
            label="When should the assistant use this?"
            hint="It is told this about every skill, so say when it applies."
            placeholder="Use when asked to plan a trip or a multi-day journey."
            value={editing.description}
            oninput={(description: string) => write({ description })}
          />
          <TextRow
            label="Instructions"
            hint="Read only when the skill is used, so it costs nothing otherwise."
            lines={10}
            placeholder={'Check the calendar for the travel dates and flag any conflicts.\n' +
              'Check the weather for the destination over those dates.\n' +
              'Propose blocks of time for packing and for travel itself.\n' +
              'Draft a task with a packing list suited to the weather and the trip.'}
            value={editing.instructions}
            oninput={(instructions: string) => write({ instructions })}
          />
          <SwitchRow
            label="Switched on"
            hint="Off keeps it here without offering it."
            info="For a process written for an occasion that has passed."
            checked={editing.enabled}
            onchange={(enabled: boolean) => write({ enabled })}
          />
          {#if shippedAs(editing.id)}
            <p class="set-pad">
              This skill comes with Jatayu, and improves as Jatayu is updated. Once you change its
              words, yours stays as you wrote it.
            </p>
          {/if}
        </SettingsSection>

        <footer class="editorfoot">
          {#if own.some((s) => s.id === editing?.id)}
            <button
              class="btn btn-danger"
              onclick={() => editing && (pendingDelete = { id: editing.id, name: editing.name })}
            >
              Delete
            </button>
          {/if}
          <span class="spacer"></span>
          <button class="btn" onclick={cancelEdit}>Cancel</button>
          <button
            class="btn btn-primary"
            disabled={!editing.name.trim() ||
              !editing.description.trim() ||
              !editing.instructions.trim()}
            onclick={() => void save()}
          >
            Save
          </button>
        </footer>
      </div>
    {:else if own.length === 0 && !loading}
      <EmptyState lead="You have not written any skills yet">
        {#snippet icon()}<Icon name="book" size={34} weight={1.4} />{/snippet}
        {#snippet note()}
          A skill is a process to follow for a certain kind of request. "Plan a trip", for instance:
          check the calendar for conflicts, check the weather, propose blocks of time, and draft a
          packing-list task — written once, used whenever you ask.
          {#if ready.length > 0}The ones below come ready-made.{/if}
        {/snippet}
        {#snippet action()}
          <button class="btn btn-primary" onclick={() => void draft()}>Write a skill</button>
        {/snippet}
      </EmptyState>
      <div>{@render readyMade()}</div>
    {:else}
      <div>
        {#if own.length > 0}
          <SettingsSection
            title="Your skills"
            info="A skill is a process to follow for a certain kind of request, written once and used whenever it applies."
            plain
          >
            <div class="cards">
              {#each own as skill (skill.id)}
                {@render card(skill)}
              {/each}
            </div>
          </SettingsSection>
        {/if}
        {@render readyMade()}
      </div>
    {/if}
  </div>
</div>

{#snippet card(skill: Skill)}
  {@const shipped = shippedAs(skill.id)}
  {@const differs = shipped && !shipped.unchanged}
  <article class="card" class:off={!skill.enabled}>
    <header class="cardhead">
      <span class="name">{skill.name}</span>
      {#if !skill.enabled}<span class="tag">Switched off</span>{/if}
      {#if differs}<span class="tag">Yours differs</span>{/if}
      <span class="spacer"></span>
      <input
        class="switch"
        type="checkbox"
        role="switch"
        aria-label="{skill.name} switched on"
        checked={skill.enabled}
        onchange={async (e) => {
          const box = e.currentTarget
          await toggle(skill)
          box.checked = skills.find((s) => s.id === skill.id)?.enabled ?? box.checked
        }}
      />
    </header>
    {#if skill.description}<p class="said">{skill.description}</p>{/if}
    <footer class="cardfoot">
      <button class="btn btn-sm btn-outline" onclick={() => edit(skill)}>Edit</button>
      <span class="spacer"></span>
      {#if !shipped}
        <button
          class="btn btn-sm btn-ghost-danger"
          onclick={() => (pendingDelete = { id: skill.id, name: skill.name })}
        >
          Delete
        </button>
      {:else if differs}
        <button
          class="btn btn-sm btn-outline"
          disabled={restoring}
          onclick={() => (pendingRestore = shipped)}
        >
          Use Jatayu’s version
        </button>
      {/if}
    </footer>
    {#if differs}
      <details class="preview">
        <summary>See Jatayu’s version</summary>
        <pre>{shipped.instructions}</pre>
      </details>
    {/if}
  </article>
{/snippet}

{#snippet readyMade()}
  <!-- An older server, where they had to be added, matches neither list. -->
  {#if ready.length > 0 || aside.length > 0}
    <SettingsSection
      title="Ready-made skills"
      note="These come with Jatayu, already on. Edit one to make it your own."
      plain
    >
      <div class="cards">
        {#each ready as skill (skill.id)}
          {@render card(skill)}
        {/each}
        {#each aside as entry (entry.slug)}
          <article class="card off">
            <header class="cardhead">
              <span class="name">{entry.name}</span>
              <span class="tag">Name in use</span>
            </header>
            <p class="said">{entry.description}</p>
            <p class="hint">
              Another of your skills is already called this, so that one is used instead. Rename it
              to have both.
            </p>
          </article>
        {/each}
      </div>
    </SettingsSection>
  {/if}
{/snippet}

{#if pendingRestore}
  <ConfirmDialog
    title="Use Jatayu’s version?"
    detail={'Your copy will be replaced by “' +
      pendingRestore.name +
      '” as it ships with this version of Jatayu. Any changes you made to it will be lost.'}
    confirmLabel="Use Jatayu’s version"
    danger={false}
    onconfirm={restore}
    oncancel={() => (pendingRestore = null)}
  />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this skill?"
    detail={'“' +
      pendingDelete.name +
      '” will be removed. It goes to Recently deleted first, where it can be put back.'}
    confirmLabel="Delete"
    onconfirm={remove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .spacer {
    flex: 1;
  }

  .body {
    display: grid;
    align-content: start;
    gap: var(--sp-3);
    min-width: 0;
  }

  .card {
    display: grid;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .card.off .name,
  .card.off .said {
    color: var(--fg-muted);
  }

  .cardhead,
  .cardfoot {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }

  .name {
    font-weight: 600;
  }

  .said {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 1.55;
  }

  .cards {
    display: grid;
    gap: var(--sp-3);
  }

  .preview summary {
    cursor: pointer;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  .preview pre {
    margin-top: var(--sp-2);
    max-height: 14rem;
    overflow: auto;
    white-space: pre-wrap;
    font: inherit;
    font-size: var(--text-sm);
    line-height: 1.5;
  }

  .hint {
    color: var(--fg-faint);
    font-size: var(--text-xs);
    line-height: 1.5;
  }

  .editorfoot {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }

  :global([data-phone]) .cardfoot .btn {
    min-height: 44px;
  }
</style>
