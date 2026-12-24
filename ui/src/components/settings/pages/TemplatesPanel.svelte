<script lang="ts">
  // Templates: the shapes a journal entry, a note or a meeting's notes start
  // from. One list for all three, because "how I want my Monday page" and
  // "how I want a one-to-one written up" are the same kind of thing --
  // `jatayu_core::template` has the rules. Where a template is *chosen* is
  // elsewhere: a journal's settings (a default, and rules for days), the
  // Meetings tab (the default for a recording), the notes app's New menu.
  //
  // The shape is Skills': a list of cards, and an explicit editor with Save
  // and Cancel rather than an autosaving form, because a half-typed template
  // that a journal picked up mid-edit would start somebody's day with it.

  import { notify } from '../../../lib/ui/notify.svelte'
  import { renderMarkdown } from '../../../lib/editor/markdown'
  import { sliceToMarkdown, type PMNode } from '../../../lib/editor/markdown-copy'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import { app } from '../../../lib/state.svelte'
  import { ALL_USES, USE_LABELS, templates } from '../../../lib/meetings/templates.svelte'
  import { closesOnBack } from '../../../lib/phone/phone.svelte'
  import { todayIso } from '../../../lib/time'
  import type { RenderedTemplate, Template, TemplateUse } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import EmptyState from '../../ui/EmptyState.svelte'
  import Icon from '../../ui/Icon.svelte'
  import Advanced from '../Advanced.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import TextRow from '../TextRow.svelte'

  let editing = $state<Template | null>(null)
  let pendingDelete = $state<Template | null>(null)
  let saving = $state(false)

  // A template being written takes the place of the list; on a phone, back is Cancel.
  closesOnBack(
    () => editing !== null,
    () => (editing = null),
  )

  void templates.load()
  // For the card that says which template meetings are written up from.
  if (meetings.supported) void meetings.load()

  /** Which journals start a day from each template -- said on its card. */
  const journalUse = $derived.by(() => {
    const out = new Map<string, string[]>()
    for (const j of app.ownJournals) {
      const named = new Set<string>()
      if (j.templates?.default) named.add(j.templates.default)
      for (const r of j.templates?.rules ?? []) named.add(r.template)
      for (const id of named) out.set(id, [...(out.get(id) ?? []), j.name])
    }
    return out
  })

  const meetingDefault = $derived(meetings.view?.settings.defaultTemplate ?? null)

  async function draft(uses: TemplateUse[] = ['journal', 'notes']) {
    try {
      editing = await templates.draft(uses)
      tagsText = ''
      resetPreview()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  function edit(t: Template) {
    editing = structuredClone($state.snapshot(t))
    tagsText = t.tags.join(', ')
    resetPreview()
  }

  async function duplicate(t: Template) {
    try {
      const fresh = await templates.draft(t.uses)
      editing = {
        ...fresh,
        name: `${t.name} (copy)`,
        title: t.title,
        body: t.body,
        tags: [...t.tags],
      }
      tagsText = t.tags.join(', ')
      resetPreview()
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  function toggleUse(place: TemplateUse) {
    if (!editing) return
    editing.uses = editing.uses.includes(place)
      ? editing.uses.filter((u) => u !== place)
      : ALL_USES.filter((u) => u === place || editing!.uses.includes(u))
  }

  // Tags typed as one line, split on commas when saved.
  let tagsText = $state('')

  async function save() {
    const current = editing
    if (!current) return
    saving = true
    try {
      const tags = tagsText
        .split(',')
        .map((t) => t.trim())
        .filter(Boolean)
      await templates.save({ ...$state.snapshot(current), tags })
      editing = null
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    } finally {
      saving = false
    }
  }

  async function remove() {
    const target = pendingDelete
    pendingDelete = null
    if (!target) return
    try {
      await templates.remove(target.id)
      if (editing?.id === target.id) editing = null
    } catch (e) {
      notify.error(e instanceof Error ? e.message : String(e))
    }
  }

  // ── Problems, checked as it is typed ────────────────────────────────

  let issues = $state<string[]>([])
  let lintTimer: ReturnType<typeof setTimeout> | null = null
  $effect(() => {
    const current = editing
    if (!current) {
      issues = []
      return
    }
    // Read every field the lint depends on, so a change to any re-runs it.
    const snapshot = { ...current, uses: [...current.uses] }
    if (lintTimer) clearTimeout(lintTimer)
    lintTimer = setTimeout(() => {
      templates
        .lint(snapshot)
        .then((found) => {
          if (editing?.id === snapshot.id) issues = found
        })
        .catch(() => {})
    }, 300)
    return () => {
      if (lintTimer) clearTimeout(lintTimer)
    }
  })

  // ── Preview ─────────────────────────────────────────────────────────

  let previewDate = $state(todayIso())
  let previewJournal = $state<string | null>(null)
  let preview = $state<RenderedTemplate | null>(null)
  let meetingPreview = $state<string | null>(null)
  let previewing = $state(false)
  let previewError = $state<string | null>(null)

  function resetPreview() {
    preview = null
    meetingPreview = null
    previewError = null
  }

  async function previewDay() {
    if (!editing) return
    previewing = true
    previewError = null
    meetingPreview = null
    try {
      preview = await templates.render(
        $state.snapshot(editing),
        previewDate || null,
        previewJournal,
      )
    } catch (e) {
      previewError = e instanceof Error ? e.message : String(e)
    } finally {
      previewing = false
    }
  }

  async function previewMeeting() {
    if (!editing) return
    previewing = true
    previewError = null
    preview = null
    try {
      meetingPreview = await templates.previewMeeting(editing.body)
    } catch (e) {
      previewError = e instanceof Error ? e.message : String(e)
    } finally {
      previewing = false
    }
  }

  const previewHtml = $derived(
    preview ? renderMarkdown(sliceToMarkdown((preview.body.content ?? []) as PMNode[], 0, 0)) : '',
  )

  const canSave = $derived(
    !!editing && !!editing.name.trim() && (!!editing.body.trim() || !!editing.title.trim()),
  )

  /** What deleting the template one is asked about would leave without it:
   *  the journals that start days from it, and meeting notes' default. */
  const deleteUses = $derived.by(() => {
    if (!pendingDelete) return ''
    const out: string[] = []
    const journals = journalUse.get(pendingDelete.id)
    if (journals)
      out.push(`It starts days in ${journals.join(', ')}, which will start empty instead.`)
    if (meetingDefault === pendingDelete.id) {
      out.push('It is the default for meeting notes, which will use the built-in shape instead.')
    }
    return out.join(' ')
  })

  const forWriting = $derived(
    editing ? editing.uses.includes('journal') || editing.uses.includes('notes') : false,
  )

  /** The template's shape at a glance: its headings, or its first line. */
  function outline(body: string): string {
    const lines = body.split('\n')
    const headings = lines
      .filter((l) => /^\s{0,3}#{1,6}\s/.test(l))
      .map((l) => l.replace(/^\s*#+\s*/, '').trim())
    if (headings.length) return headings.join(' · ')
    return lines.map((l) => l.trim()).find(Boolean) ?? ''
  }
</script>

{#if editing}
  <SettingsSection
    title={templates.all.some((t) => t.id === editing?.id) ? 'Edit template' : 'New template'}
  >
    <TextRow
      label="Name"
      placeholder="Weekly review"
      value={editing.name}
      oninput={(v: string) => editing && (editing.name = v)}
    />

    <div>
      <div class="set-group">Use it for</div>
      <div class="set-ticks" role="group" aria-label="Use it for">
        {#each ALL_USES as place (place)}
          <label>
            <input
              type="checkbox"
              checked={editing.uses.includes(place)}
              onchange={() => toggleUse(place)}
            />
            {USE_LABELS[place]}
          </label>
        {/each}
      </div>
    </div>

    {#if forWriting}
      <TextRow
        label="Title"
        placeholder="Week {'{{week}}'} review (empty starts untitled)"
        value={editing.title}
        oninput={(v: string) => editing && (editing.title = v)}
      />
    {/if}

    <SettingRow
      label="Text"
      for="template-body"
      stack
      hint="Markdown. Headings are kept; the line under one is a prompt for who writes it."
      info="That is you in an entry or a note, and the model in meeting notes."
    >
      <textarea
        id="template-body"
        class="field area"
        rows="14"
        placeholder={'## {{weekday}}\nWhat today is for, in a sentence.\n\n## Grateful for'}
        bind:value={editing.body}
        spellcheck="false"
      ></textarea>
    </SettingRow>

    <Advanced label="Placeholders">
      <div class="set-pad placeholders">
        <dl>
          <dt>Every template</dt>
          <dd>
            <code>{'{{date}}'}</code> <code>{'{{weekday}}'}</code> <code>{'{{day}}'}</code>
            <code>{'{{month}}'}</code> <code>{'{{year}}'}</code> <code>{'{{week}}'}</code>
            <code>{'{{quarter}}'}</code> — the day it is used for. Add an offset to move it:
            <code>{'{{date+7d}}'}</code>, <code>{'{{weekday-1d}}'}</code>,
            <code>{'{{month+1m}}'}</code> (<code>d</code>, <code>w</code>, <code>m</code>,
            <code>y</code>). <code>{'{{date:%a %-d %b}}'}</code> picks its own format.
          </dd>
          <dt>Journal</dt>
          <dd><code>{'{{journal}}'}</code> — the journal's name.</dd>
          <dt>Meeting notes</dt>
          <dd>
            <code>{'{{title}}'}</code> <code>{'{{start}}'}</code> <code>{'{{end}}'}</code>
            <code>{'{{duration}}'}</code> <code>{'{{organizer}}'}</code>
            <code>{'{{attendees}}'}</code> <code>{'{{present}}'}</code>
            <code>{'{{calendar}}'}</code> — and a heading of <code>{'{{topics}}'}</code> becomes one section
            per topic discussed.
          </dd>
        </dl>
      </div>
    </Advanced>

    {#if forWriting}
      <TextRow
        label="Tags"
        hint="What an entry or a note started from it is tagged with."
        placeholder="review, weekly"
        value={tagsText}
        oninput={(v: string) => (tagsText = v)}
      />
    {/if}

    {#if issues.length > 0}
      <ul class="set-pad issues" aria-label="Problems">
        {#each issues as issue (issue)}
          <li><Icon name="alert" size={13} /> {issue}</li>
        {/each}
      </ul>
    {/if}

    <div class="set-pad">
      <div class="preview-bar">
        {#if forWriting}
          <input class="field" type="date" bind:value={previewDate} aria-label="Preview day" />
          {#if editing.uses.includes('journal') && app.ownJournals.length > 0}
            <select class="field" bind:value={previewJournal} aria-label="Preview journal">
              <option value={null}>No journal</option>
              {#each app.ownJournals as j (j.id)}
                <option value={j.id}>{j.name}</option>
              {/each}
            </select>
          {/if}
          <button class="btn btn-outline" disabled={previewing} onclick={() => void previewDay()}>
            Preview
          </button>
        {/if}
        {#if editing.uses.includes('meetings')}
          <button
            class="btn btn-outline"
            disabled={previewing}
            title="Writes up a sample call with your model"
            onclick={() => void previewMeeting()}
          >
            {previewing ? 'Writing…' : 'Preview meeting notes'}
          </button>
        {/if}
      </div>
      {#if editing.uses.includes('meetings')}
        <p class="after">Previewing meeting notes sends a sample call to your model.</p>
      {/if}
      {#if previewError}<p class="set-problem" role="alert">{previewError}</p>{/if}
      {#if preview}
        <article class="preview">
          {#if preview.title}<h1 class="ptitle">{preview.title}</h1>{/if}
          <!-- Safe: `renderMarkdown` escapes before it formats, the same
               argument the assistant's run summaries make. -->
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          <div class="md">{@html previewHtml}</div>
        </article>
      {/if}
      {#if meetingPreview}<pre class="preview mono">{meetingPreview}</pre>{/if}
    </div>

    <div class="set-pad">
      <div class="set-buttons">
        {#if templates.all.some((t) => t.id === editing?.id)}
          <button class="btn btn-ghost-danger" onclick={() => (pendingDelete = editing)}>
            Delete
          </button>
        {/if}
        <span class="spacer"></span>
        <button class="btn" onclick={() => (editing = null)}>Cancel</button>
        <button class="btn btn-primary" disabled={saving || !canSave} onclick={() => void save()}>
          Save
        </button>
      </div>
      {#if !canSave}
        <p class="after">A template needs a name, and some text or a title, to be saved.</p>
      {/if}
    </div>
  </SettingsSection>
{:else}
  <SettingsSection
    title="Your templates"
    plain
    note="Journals choose theirs in their own settings, from the journal’s menu in the sidebar."
    info="A template is the page a journal entry, a note or a meeting's notes starts with."
  >
    {#snippet aside()}
      <button class="btn btn-primary btn-sm new" onclick={() => void draft()}>New template</button>
    {/snippet}

    {#if templates.loaded && templates.all.length === 0}
      <EmptyState lead="No templates yet">
        {#snippet icon()}<Icon name="layers" size={34} weight={1.4} />{/snippet}
        {#snippet note()}
          A template is the page you start from: a daily page with the same three headings, a weekly
          review on Sundays, the shape of a one-to-one's notes. Placeholders like {'{{weekday}}'} are
          filled in for the day.
        {/snippet}
        {#snippet action()}
          <button class="btn btn-outline" onclick={() => void draft()}>Add a template</button>
        {/snippet}
      </EmptyState>
    {:else}
      <div class="cards">
        {#each templates.all as t (t.id)}
          <article class="set-card" class:off={t.uses.length === 0}>
            <div class="set-pad">
              <header class="cardhead">
                <span class="name">{t.name}</span>
                <span class="spacer"></span>
                {#each t.uses as place (place)}
                  <span class="tag">{USE_LABELS[place]}</span>
                {/each}
                {#if t.uses.length === 0}<span class="tag">Not offered</span>{/if}
              </header>
              {#if outline(t.body)}<p class="said">{outline(t.body)}</p>{/if}
              {#if journalUse.get(t.id) || meetingDefault === t.id}
                <p class="where">
                  {#if journalUse.get(t.id)}Starts days in {journalUse.get(t.id)!.join(', ')}.{/if}
                  {#if meetingDefault === t.id}The default for meeting notes.{/if}
                </p>
              {/if}
            </div>
            <div class="set-pad set-buttons">
              <button class="btn btn-sm btn-outline" onclick={() => edit(t)}>Edit</button>
              <button class="btn btn-sm btn-outline" onclick={() => void duplicate(t)}>
                Duplicate
              </button>
              <span class="spacer"></span>
              <button class="btn btn-sm btn-ghost-danger" onclick={() => (pendingDelete = t)}>
                Delete
              </button>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </SettingsSection>

  <div class="set-card set-notice links">
    <LinkRow
      label="Meeting notes template"
      hint="The one a recording is written up from is chosen under Meetings."
      tab="meetings"
    />
  </div>
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this template?"
    detail={'“' +
      pendingDelete.name +
      '” will be gone. Entries, notes and meeting notes already written from it keep their text. ' +
      deleteUses}
    confirmLabel="Delete template"
    onconfirm={remove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .spacer {
    flex: 1;
  }
  .cards {
    display: grid;
    gap: var(--sp-3);
    min-width: 0;
  }
  .set-card.off .name {
    color: var(--fg-subtle);
  }
  .cardhead {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .name {
    font-size: var(--text-base);
    font-weight: 600;
    color: var(--fg);
  }
  .said,
  .where,
  .after {
    margin-top: var(--sp-2);
  }
  .where {
    color: var(--fg-subtle);
  }
  .links {
    margin-top: var(--sp-6);
  }
  .area {
    resize: vertical;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    line-height: 1.5;
    white-space: pre-wrap;
  }

  .placeholders dl {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--sp-2) var(--sp-4);
    line-height: 1.7;
  }
  .placeholders dt {
    color: var(--fg-subtle);
  }
  .placeholders code {
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }

  .issues {
    display: grid;
    gap: var(--sp-1);
    margin: 0;
    list-style: none;
    color: var(--fg-muted);
  }
  .issues li {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
  }
  .issues li :global(svg) {
    flex: none;
    transform: translateY(2px);
  }

  .preview-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .preview-bar .field {
    width: auto;
  }
  .preview {
    margin-top: var(--sp-3);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-raised);
    overflow-x: auto;
  }
  .preview.mono {
    font-size: var(--text-sm);
    white-space: pre-wrap;
  }
  .ptitle {
    margin-bottom: var(--sp-2);
    font-size: var(--text-lg);
    font-weight: 600;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    margin: var(--sp-3) 0 var(--sp-1);
    font-weight: 600;
  }
  .md :global(p),
  .md :global(ul),
  .md :global(ol),
  .md :global(table) {
    margin: 0 0 var(--sp-2);
    line-height: 1.55;
  }
  .md :global(ul),
  .md :global(ol) {
    padding-left: var(--sp-5);
  }

  :global([data-phone]) .new {
    min-height: 40px;
  }
  :global([data-phone]) .placeholders dl {
    grid-template-columns: minmax(0, 1fr);
  }
</style>
