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
  import { api } from '../../../lib/api'
  import { notify } from '../../../lib/ui/notify.svelte'
  import { closesOnBack } from '../../../lib/phone/phone.svelte'
  import { proposals } from '../../../lib/assistant/proposals.svelte'
  import type { LibrarySkillEntry, Skill, SkillId } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import EmptyState from '../../ui/EmptyState.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'
  import ThingRow from '../ThingRow.svelte'
  import { SvelteSet } from 'svelte/reactivity'
  import { SEP, tidyMenu, type MenuItem } from '../../../lib/ui/menu'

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

  /** The ready-made ones whose shipped words are on show under their row. */
  const originals = new SvelteSet<SkillId>()

  function rowMenu(skill: Skill): MenuItem[] {
    const shipped = shippedAs(skill.id)
    const differs = shipped && !shipped.unchanged
    return tidyMenu([
      { label: 'Edit', icon: 'pencil', run: () => edit(skill) },
      differs && {
        label: originals.has(skill.id) ? 'Hide original' : 'Show original',
        run: () => {
          if (!originals.delete(skill.id)) originals.add(skill.id)
        },
      },
      differs && {
        label: 'Restore original…',
        disabled: restoring,
        run: () => (pendingRestore = shipped),
      },
      SEP,
      !shipped && {
        label: 'Delete…',
        icon: 'trash',
        danger: true,
        run: () => (pendingDelete = { id: skill.id, name: skill.name }),
      },
    ])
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
            label="When should Jatayu use it?"
            hint="Jatayu reads this to decide when the skill fits."
            placeholder="Use when asked to plan a trip or a multi-day journey."
            value={editing.description}
            oninput={(description: string) => write({ description })}
          />
          <TextRow
            label="Instructions"
            hint="Only read when the skill is used."
            lines={10}
            placeholder={'Check the calendar for the travel dates and flag any conflicts.\n' +
              'Check the weather for the destination over those dates.\n' +
              'Suggest time blocks for packing and travel.\n' +
              'Draft a task with a packing list suited to the weather and the trip.'}
            value={editing.instructions}
            oninput={(instructions: string) => write({ instructions })}
          />
          <SwitchRow
            label="On"
            hint="Off keeps it here without using it."
            info="Turn off a skill you don’t need right now."
            checked={editing.enabled}
            onchange={(enabled: boolean) => write({ enabled })}
          />
          {#if shippedAs(editing.id)}
            <p class="set-pad">
              Comes with Jatayu and improves with updates. If you edit it, your version stays.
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
    {:else}
      <div>
        <SettingsSection
          title="Your skills"
          info="Write how a kind of task should be done once. Jatayu follows it every time."
        >
          {#snippet aside()}
            <button class="btn btn-sm btn-outline" onclick={() => void draft()}>New skill</button>
          {/snippet}
          {#if loading && own.length === 0}
            <Loading />
          {:else if own.length === 0}
            <EmptyState lead="No skills of your own yet">
              {#snippet note()}
                Teach Jatayu how you like things done, like planning a trip: check the calendar and
                weather, then draft a packing list.
                {#if ready.length > 0}The ones below come ready-made.{/if}
              {/snippet}
              {#snippet action()}
                <button class="btn btn-outline" onclick={() => void draft()}>Write a skill</button>
              {/snippet}
            </EmptyState>
          {:else}
            <ul class="set-list">
              {#each own as skill (skill.id)}
                {@render row(skill)}
              {/each}
            </ul>
          {/if}
        </SettingsSection>
        {@render readyMade()}
      </div>
    {/if}
  </div>
</div>

{#snippet row(skill: Skill)}
  {@const shipped = shippedAs(skill.id)}
  {@const differs = shipped && !shipped.unchanged}
  <ThingRow
    name={skill.name}
    hint={skill.description}
    meta={differs ? 'Edited by you' : null}
    off={!skill.enabled}
    onopen={() => edit(skill)}
    items={() => rowMenu(skill)}
  >
    {#snippet control()}
      <input
        class="switch"
        type="checkbox"
        role="switch"
        aria-label="{skill.name} on"
        checked={skill.enabled}
        onchange={async (e) => {
          const box = e.currentTarget
          await toggle(skill)
          box.checked = skills.find((s) => s.id === skill.id)?.enabled ?? box.checked
        }}
      />
    {/snippet}
    {#if differs && originals.has(skill.id)}
      <pre class="original">{shipped.instructions}</pre>
    {/if}
  </ThingRow>
{/snippet}

{#snippet readyMade()}
  <!-- An older server, where they had to be added, matches neither list. -->
  {#if ready.length > 0 || aside.length > 0}
    <SettingsSection
      title="Ready-made skills"
      note="These come with Jatayu, already on. Edit one to make it your own."
    >
      <ul class="set-list">
        {#each ready as skill (skill.id)}
          {@render row(skill)}
        {/each}
        {#each aside as entry (entry.slug)}
          <ThingRow name={entry.name} hint={entry.description} meta="Name in use" off>
            <p class="set-note aside-why">
              Your skill with this name is used instead. Rename yours to have both.
            </p>
          </ThingRow>
        {/each}
      </ul>
    </SettingsSection>
  {/if}
{/snippet}

{#if pendingRestore}
  <ConfirmDialog
    title="Restore the original?"
    detail={'Your copy will be replaced by “' +
      pendingRestore.name +
      '” as it ships with this version of Jatayu. Any changes you made to it will be lost.'}
    confirmLabel="Restore original"
    danger={false}
    onconfirm={restore}
    oncancel={() => (pendingRestore = null)}
  />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this skill?"
    detail={'“' + pendingDelete.name + '” goes to Recently deleted, where you can restore it.'}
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

  .spacer {
    flex: 1;
  }

  .body {
    display: grid;
    align-content: start;
    gap: var(--sp-3);
    min-width: 0;
  }

  .original {
    margin-top: var(--sp-2);
    max-height: 14rem;
    overflow: auto;
    white-space: pre-wrap;
    font: inherit;
    font-size: var(--text-sm);
    line-height: 1.5;
    color: var(--fg-muted);
  }

  .aside-why {
    margin: 0;
  }

  .editorfoot {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
</style>
