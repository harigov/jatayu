<script lang="ts">
  // Asking for a set of cards: what to learn, which is all it needs, and under
  // it, for whoever wants them, what they know, how many, what to work from
  // and which topic.

  import { api } from '../../lib/api'
  import { phone } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { errorMessage, quietly } from '../../lib/state.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { DocOutline, FileEntry, FileId, PracticeTopicId } from '../../lib/types'
  import FilePicker from '../files/FilePicker.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let {
    topicId,
    about,
    onclose,
  }: {
    topicId: PracticeTopicId | null
    /** Said already, for another set like one. */
    about: string
    onclose: () => void
  } = $props()

  practice.problem = null
  void models.load()

  /** No Deep model, of their own or the server's, to plan and review with. */
  const noDeep = $derived(
    !!models.settings && !models.settings.large && !models.serverOwns('large'),
  )

  // The sheet is made again each time it is opened, so these are read once.
  // svelte-ignore state_referenced_locally
  let wish = $state(about)
  // svelte-ignore state_referenced_locally
  let topic = $state<string>(topicId ?? '')
  let known = $state('')
  let many = $state<'jatayu' | 'number'>('jatayu')
  let number = $state<number | null>(100)
  let from = $state<'nothing' | 'web' | 'file'>('nothing')
  let straightOn = $state(false)
  let busy = $state(false)

  /** Whether Jatayu may use the web, asked once it is to work from there. */
  let mayUseWeb = $state<boolean | null>(null)
  const noWeb = $derived(from === 'web' && mayUseWeb === false)

  async function chooseFrom() {
    if (from !== 'web' || mayUseWeb !== null) return
    try {
      mayUseWeb = (await api.agentSettings()).web
    } catch (e) {
      // Asking for the set says so itself.
      await quietly(e)
    }
  }

  // ── A book or a file ─────────────────────────────────────────────────

  let picking = $state(false)
  let file = $state.raw<{ id: FileId; name: string } | null>(null)
  let outline = $state.raw<DocOutline | null>(null)
  /** The document is being opened. */
  let opening = $state(false)
  let unread = $state<string | null>(null)
  /** A section by its place in the outline, or all of it. */
  let section = $state<number | null>(null)

  async function open(id: FileId, name: string) {
    file = { id, name }
    outline = null
    section = null
    unread = null
    opening = true
    try {
      const read = await api.documentOutline(id)
      if (file?.id === id) outline = read
    } catch (e) {
      if (file?.id !== id) return
      unread = errorMessage(e)
      await quietly(e)
    } finally {
      if (file?.id === id) opening = false
    }
  }

  function chose(files: FileEntry[]) {
    picking = false
    const [chosen] = files
    if (chosen) void open(chosen.id, chosen.name)
  }

  /** What the chapter is called wherever a card from it says where it is from. */
  const label = $derived.by(() => {
    const document = outline?.meta.title || file?.name || ''
    const part = section === null ? '' : (outline?.sections[section]?.title ?? '')
    return [document, part].filter(Boolean).join(', ')
  })

  const counted = $derived(
    many === 'jatayu' ||
      (number !== null && Number.isInteger(number) && number >= 5 && number <= 300),
  )
  const ready = $derived(
    !busy && !!wish.trim() && counted && !noWeb && (from !== 'file' || !!outline),
  )

  let form = $state<HTMLFormElement | null>(null)
  const id = $props.id()

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (!ready) return
    busy = true
    await practice.newSet({
      about: wish.trim(),
      known: known.trim(),
      wanted: many === 'number' ? number : null,
      from: from === 'file' ? { type: 'file', fileId: file!.id, section, label } : { type: from },
      straightOn,
      topicId: topic || null,
    })
    busy = false
  }

  function openSettings(page: 'models' | 'web') {
    onclose()
    panels.openSettings(page)
  }
</script>

{#if picking}
  <!-- On its own, and not inside the sheet, whose transform would hold it. -->
  <FilePicker
    title="Choose a document"
    note="Jatayu writes the cards from it, or from one chapter."
    onchoose={chose}
    onclose={() => (picking = false)}
  />
{:else}
  <Sheet
    title="Set of cards"
    size="medium"
    sheetClass="practice-sheet"
    scrimCloses={!wish.trim()}
    {onclose}
    onsubmit={() => form?.requestSubmit()}
  >
    <!-- On a phone the form takes the focus, so that no keyboard comes up unasked. -->
    <form
      {id}
      class="practice-form"
      tabindex="-1"
      bind:this={form}
      onsubmit={submit}
      use:focusOnMount={phone.on}
    >
      <label>
        <span class="question">What do you want to learn?</span>
        <textarea class="field" rows="3" bind:value={wish} use:focusOnMount={!phone.on}></textarea>
      </label>

      <label>
        <span class="field-label">What you know already (optional)</span>
        <textarea class="field" rows="2" bind:value={known}></textarea>
      </label>

      <div>
        <span class="field-label" id="practice-many">How many cards</span>
        <div class="line">
          <Segmented
            value={many}
            options={[
              { value: 'jatayu', label: 'Jatayu decides' },
              { value: 'number', label: 'A number' },
            ]}
            onchange={(value: 'jatayu' | 'number') => (many = value)}
            labelledby="practice-many"
            type="button"
          />
          {#if many === 'number'}
            <input
              class="field number"
              type="number"
              min="5"
              max="300"
              step="1"
              aria-label="Number of cards, from 5 to 300"
              bind:value={number}
            />
          {/if}
        </div>
        {#if !counted}<p class="hint" role="status">From 5 to 300.</p>{/if}
      </div>

      <label>
        <span class="field-label">What to work from</span>
        <select class="field" bind:value={from} onchange={() => void chooseFrom()}>
          <option value="nothing">What Jatayu knows</option>
          <option value="web">The web</option>
          <option value="file">A book or file</option>
        </select>
      </label>

      {#if noWeb}
        <p class="hint" role="status">
          “Let Jatayu use the web” is off.
          <button type="button" class="btn btn-sm btn-outline" onclick={() => openSettings('web')}>
            Open Web search settings
          </button>
        </p>
      {/if}

      {#if from === 'file'}
        <div class="line">
          {#if file}<span class="name">{file.name}</span>{/if}
          <button type="button" class="btn btn-sm btn-outline" onclick={() => (picking = true)}>
            {file ? 'Choose another' : 'Choose from Files…'}
          </button>
        </div>
        {#if opening}
          <p class="hint" role="status">Opening it…</p>
        {:else if unread}
          <p class="error" role="alert">{unread}</p>
        {:else if outline && outline.sections.length > 0}
          <label>
            <span class="field-label">Which part</span>
            <select class="field" bind:value={section}>
              <option value={null}>All of it</option>
              {#each outline.sections as part, i (i)}
                <option value={i}>{'\u2003'.repeat(part.level - 1)}{part.title}</option>
              {/each}
            </select>
          </label>
        {/if}
      {/if}

      <label>
        <span class="field-label">Topic</span>
        <select class="field" bind:value={topic}>
          <option value="">A new one</option>
          {#each practice.topics as t (t.id)}
            <option value={t.id}>{t.name}</option>
          {/each}
        </select>
      </label>

      <label class="check-row">
        <input type="checkbox" role="switch" bind:checked={straightOn} />
        <span><b>Write the cards without showing me the plan</b></span>
      </label>

      {#if noDeep}
        <p class="hint">
          The set will be better once a Deep model is set up.
          <button
            type="button"
            class="btn btn-sm btn-outline"
            onclick={() => openSettings('models')}
          >
            Open Models
          </button>
        </p>
      {/if}

      {#if practice.problem}<p class="error" role="alert">{practice.problem}</p>{/if}
    </form>

    {#snippet footer()}
      <p class="hint leaves">
        What you write here{from === 'file' ? ', and the file’s text,' : ''} goes to your AI provider{from ===
        'web'
          ? ', and searches go to your search engine'
          : ''}. A set of 100 takes about 17 questions.
      </p>
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button class="btn btn-primary" form={id} disabled={!ready}>Plan the set</button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .hint {
    margin: 0;
  }
  form:focus {
    outline: none;
  }
  .question {
    font-size: var(--text-lg);
    font-weight: 600;
    color: var(--fg);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
  }
  /* Narrow, over the sheet's rule that a field is as wide as its form. */
  .line .number.number {
    width: 7em;
  }
  .name {
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .leaves {
    flex: 1 1 100%;
  }
</style>
