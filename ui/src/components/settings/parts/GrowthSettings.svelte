<script lang="ts">
  // Feedback, in About you: what the person is working on, how often the
  // assistant may offer a thing to try and where it may look, and what has
  // come of it so far.
  //
  // Everything here writes as it is changed, as What matters now does, so this
  // tab has no Save. What they are working on is saved as each line
  // is left; how often and where are the assistant's settings, patched into
  // `AgentSettings.growth` and saved with the rest of them.

  import { agent } from '../../../lib/assistant/agent.svelte'
  import { growth } from '../../../lib/assistant/growth.svelte'
  import { friendlyDate, longDate } from '../../../lib/format'
  import { renderMarkdown } from '../../../lib/editor/markdown'
  import { GROWTH_CADENCES } from '../../../lib/types'
  import type {
    GrowthCadence,
    GrowthNote,
    GrowthResponse,
    GrowthSettings,
    GrowthSources,
    WritingChannel,
    WritingKind,
    WritingPromise,
  } from '../../../lib/types'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  void growth.load()
  void agent.load()

  const view = $derived(growth.view)
  const MAX_FOCUS = 5

  // ── What you're working on ───────────────────────────────────────────

  // The lines as typed. A re-read while one is being typed in, or while a
  // save is still on its way, must not overwrite them, so the list follows
  // the store only when nothing is focused and nothing is waiting.
  let lines = $state<string[]>([])
  let typing = $state(false)
  let focusError = $state<string | null>(null)
  let pending = $state(0)

  $effect(() => {
    const stored = view?.focus.map((f) => f.text)
    if (stored && !typing && pending === 0) lines = stored
  })

  // Saves go one after another, each with the lines as they were when it was
  // asked for. Nothing is disabled while one is out: a Remove pressed straight
  // after editing another line blurs that line first, and a button disabled by
  // its save would swallow the click.
  let queue: Promise<void> = Promise.resolve()
  function commitFocus(): Promise<void> {
    typing = false
    const next = lines.map((l) => l.trim()).filter(Boolean)
    pending += 1
    queue = queue.then(async () => {
      try {
        const was = view?.focus.map((f) => f.text) ?? []
        if (JSON.stringify(next) === JSON.stringify(was)) return
        focusError = null
        await growth.saveFocus(next)
      } catch (e) {
        focusError = e instanceof Error ? e.message : String(e)
      } finally {
        pending -= 1
      }
    })
    return queue
  }

  async function removeLine(at: number) {
    lines = lines.filter((_, i) => i !== at)
    await commitFocus()
  }

  // A new line starts empty and is kept only once something is typed in it.
  let adding = $state('')
  async function addLine() {
    const text = adding.trim()
    if (!text || lines.length >= MAX_FOCUS) return
    lines = [...lines.filter((l) => l.trim()), text]
    adding = ''
    await commitFocus()
  }

  // ── How often, and where ─────────────────────────────────────────────

  const CADENCES: Record<GrowthCadence, string> = {
    off: 'Off',
    weekly: 'Weekly',
    fewAWeek: 'A few a week',
    daily: 'Daily',
  }

  const SOURCES: { key: keyof GrowthSources; label: string; hint: string; info?: string }[] = [
    { key: 'mail', label: 'Mail', hint: 'How your sent replies read, and how soon you send them.' },
    {
      key: 'meetings',
      label: 'Meetings',
      hint: 'Your part in a meeting’s talk, and what was left without an owner.',
    },
    { key: 'reading', label: 'Reading', hint: 'What you finished or kept in Feed and Library.' },
    { key: 'people', label: 'People', hint: 'Who you have meant to be in touch with.' },
    {
      key: 'habits',
      label: 'Habits and goals',
      hint: 'What you said matters, beside what you did.',
    },
    { key: 'time', label: 'Time', hint: 'Where your screen time went.' },
    {
      key: 'writing',
      label: 'How you write',
      hint: 'Your words in sent mail, meetings and chats with the assistant, read nightly.',
      info: 'Read for patterns once a night. Mail and meetings are read only while those are on.',
    },
    {
      key: 'planning',
      label: 'How you plan',
      hint: 'Tasks planned against done, what keeps being put off, time you set aside.',
    },
    {
      key: 'followThrough',
      label: 'What you said you’d do',
      hint: 'Promises in your mail and meetings, replies you owe, delegated work.',
      info: 'Mail and meetings are read only while those are on.',
    },
    {
      key: 'focus',
      label: 'Your attention',
      hint: 'Meetings, switching between apps, your longest stretch on one thing.',
    },
    {
      key: 'journal',
      label: 'Journal',
      hint: 'Only journals you have opened to the assistant, each in its own settings.',
      info: 'It may read their entries for patterns you could see yourself, never to repeat what you confided.',
    },
    {
      key: 'health',
      label: 'Health',
      hint: 'Off until you turn it on. Then it may read your health trackers too.',
    },
  ]

  const proactive = $derived(agent.settings?.enabled === true && agent.settings?.dreaming === true)
  const settings = $derived<GrowthSettings | null>(view?.settings ?? agent.settings?.growth ?? null)
  let settingsError = $state<string | null>(null)
  let savingSettings = $state(false)

  async function patch(change: (g: GrowthSettings) => GrowthSettings) {
    const g = settings
    if (!g || savingSettings) return
    settingsError = null
    savingSettings = true
    try {
      await agent.saveGrowth(change(structuredClone($state.snapshot(g))))
      await growth.refresh()
    } catch (e) {
      settingsError = e instanceof Error ? e.message : String(e)
    } finally {
      savingSettings = false
    }
  }

  const setCadence = (cadence: GrowthCadence) => patch((g) => ({ ...g, cadence }))
  const setSource = (key: keyof GrowthSources, on: boolean) =>
    patch((g) => ({ ...g, sources: { ...g.sources, [key]: on } }))

  // ── Feedback so far ──────────────────────────────────────────────────

  function statusLabel(n: GrowthNote): string {
    switch (n.status) {
      case 'offered':
        return 'Waiting'
      case 'trying':
        return n.checkOn ? `Trying, look back ${friendlyDate(n.checkOn).toLowerCase()}` : 'Trying'
      case 'helped':
        return 'Helped'
      case 'notHelpful':
        return 'Not helpful'
      case 'dismissed':
        return 'Not for you'
      case 'ignored':
        return 'No answer'
    }
  }

  /** The answers that still make sense for a note. */
  function answersFor(n: GrowthNote): { response: GrowthResponse; label: string }[] {
    if (n.status === 'offered') {
      return [
        { response: 'try', label: 'I’ll try it' },
        { response: 'notForMe', label: 'Not for me' },
      ]
    }
    if (n.status === 'trying') {
      return [
        { response: 'helped', label: 'It helped' },
        { response: 'notHelpful', label: 'Not really' },
        { response: 'stillTrying', label: 'Still trying' },
      ]
    }
    return []
  }

  let answerError = $state<string | null>(null)
  async function answer(n: GrowthNote, response: GrowthResponse) {
    answerError = null
    try {
      await growth.respond(n.id, response)
    } catch (e) {
      answerError = e instanceof Error ? e.message : String(e)
    }
  }

  let checkError = $state<string | null>(null)
  async function addCheck(n: GrowthNote) {
    checkError = null
    try {
      await growth.addSendCheck(n)
    } catch (e) {
      checkError = e instanceof Error ? e.message : String(e)
    }
  }

  const CHANNELS: Record<WritingChannel, string> = {
    mail: 'mail',
    meetings: 'meeting',
    chat: 'chat',
  }
  const KINDS: Record<WritingKind, string> = {
    clarity: 'Clarity',
    structure: 'Structure',
    grammar: 'Grammar',
    tone: 'Tone',
    length: 'Length',
    other: 'Other',
  }
  const promiseDue = (p: WritingPromise) => (p.due ? `by ${friendlyDate(p.due)}` : 'no date')

  function aboutLine(n: GrowthNote): string | null {
    const a = n.about
    if (!a) return null
    if (a.type === 'person') return `About ${a.name || a.email}`
    return `About ${a.title}`
  }
</script>

{#if !view}
  {#if growth.error}
    <p class="error" role="alert">{growth.error}</p>
  {:else}
    <Loading centred />
  {/if}
{:else}
  <SettingsSection
    title="Feedback"
    info="At most one thing to try at a time, grounded in what the assistant noticed, never a grade."
  >
    {#if !proactive}
      <LinkRow
        label="Needs the assistant, with dreaming"
        hint="Feedback comes from its nightly look at your day."
        tab="assistant"
        part="proactive"
      />
    {:else if settings}
      <ChoiceRow
        label="How often"
        value={settings.cadence}
        options={GROWTH_CADENCES.map((c) => ({ value: c, label: CADENCES[c] }))}
        disabled={savingSettings}
        onchange={(c: GrowthCadence) => setCadence(c)}
      />
      <div role="group" aria-label="Where it may look" class="set-rows">
        <p class="set-group">Where it may look</p>
        {#each SOURCES as s (s.key)}
          <SwitchRow
            label={s.label}
            hint={s.hint}
            info={s.info}
            checked={settings.sources[s.key]}
            disabled={savingSettings || settings.cadence === 'off'}
            onchange={(on: boolean) => setSource(s.key, on)}
          />
        {/each}
      </div>
      <p class="set-pad">Money is never read.</p>
      <LinkRow
        label="Checks before sending"
        hint="Grammar at the moment you send is checked there, in Mail writing."
        tab="writing"
        part="checks"
      />
      {#if settingsError}<p class="set-pad set-problem" role="alert">{settingsError}</p>{/if}
    {/if}
  </SettingsSection>

  <SettingsSection
    title="What it is watching for"
    note="Up to {MAX_FOCUS} things you are working on. Saved as you leave each line."
    info="Feedback looks for these first."
  >
    <div class="set-pad lines">
      {#each lines as _, i (i)}
        <div class="set-inline">
          <input
            class="field"
            bind:value={lines[i]}
            aria-label="Thing you are working on, {i + 1}"
            maxlength="200"
            onfocus={() => (typing = true)}
            onblur={() => void commitFocus()}
            onkeydown={(e) => {
              if (e.key !== 'Enter' || e.isComposing) return
              e.preventDefault()
              e.currentTarget.blur()
            }}
          />
          <button
            class="btn btn-sm btn-ghost-danger"
            aria-label="Remove: {lines[i]}"
            onclick={() => void removeLine(i)}
          >
            Remove
          </button>
        </div>
      {/each}
      {#if lines.length < MAX_FOCUS}
        <div class="set-inline">
          <input
            class="field"
            bind:value={adding}
            aria-label="Add something you are working on"
            placeholder="Be more concise in mail"
            maxlength="200"
            onkeydown={(e) => {
              if (e.key !== 'Enter' || e.isComposing) return
              e.preventDefault()
              void addLine()
            }}
          />
          <button class="btn btn-outline" disabled={!adding.trim()} onclick={() => void addLine()}>
            Add
          </button>
        </div>
      {/if}
      {#if focusError}<p class="set-problem" role="alert">{focusError}</p>{/if}
    </div>
  </SettingsSection>

  <SettingsSection title="Feedback so far">
    {#if view.week}
      <div class="set-pad theme">
        <b>This week: {view.week.text}</b>
        {#if view.week.why}<span class="dim">{view.week.why}</span>{/if}
      </div>
    {/if}

    {#if view.review}
      <div class="set-pad review">
        <h4>Last month, looked back on</h4>
        <div class="prose">
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          {@html renderMarkdown(view.review.markdown)}
        </div>
      </div>
    {/if}

    {#if view.recent.length === 0}
      <p class="set-pad set-empty">
        {view.on
          ? 'Nothing yet. A note comes when there is something worth saying.'
          : 'Nothing yet.'}
      </p>
    {:else}
      <ul class="notes">
        {#each view.recent as n (n.id)}
          <li class="note">
            <div class="head">
              <b>{n.theme}</b>
              <span class="status">{statusLabel(n)}</span>
            </div>
            <p class="obs">{n.observation}</p>
            <p class="sug">{n.suggestion}</p>
            <p class="meta">
              {longDate(n.day)}{#if aboutLine(n)}
                · {aboutLine(n)}{/if}
            </p>
            {#if n.outcome}<p class="outcome">{n.outcome}</p>{/if}
            {#if answersFor(n).length > 0}
              <div class="answers" role="group" aria-label="Answer: {n.theme}">
                {#each answersFor(n) as a (a.response)}
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={growth.answering !== null}
                    onclick={() => void answer(n, a.response)}
                  >
                    {a.label}
                  </button>
                {/each}
              </div>
            {/if}
            {#if n.sendCheck}
              <div class="check">
                {#if growth.checks[n.id]}
                  <span class="meta" role="status">
                    {growth.checks[n.id] === 'added'
                      ? 'Added to your checks before sending'
                      : 'Already in your checks'}
                  </span>
                {:else}
                  <button
                    class="btn btn-sm btn-outline"
                    disabled={growth.adding !== null}
                    onclick={() => void addCheck(n)}
                  >
                    Check this before I send
                  </button>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if answerError}<p class="set-pad set-problem" role="alert">{answerError}</p>{/if}
      {#if checkError}<p class="set-pad set-problem" role="alert">{checkError}</p>{/if}
    {/if}

    {#if view.writing}
      {@const w = view.writing}
      <div class="set-pad review">
        <h4>Your writing, last seven days</h4>
        <p class="meta">
          Read {longDate(w.day)} over {w.samples.mail + w.samples.meetings + w.samples.chat} pieces ({w
            .samples.mail}
          {w.samples.mail === 1 ? 'email' : 'emails'}, {w.samples.meetings}
          {w.samples.meetings === 1 ? 'meeting' : 'meetings'}, {w.samples.chat}
          {w.samples.chat === 1 ? 'chat' : 'chats'}). Only you see this.
        </p>
        {#if w.patterns.length === 0}
          <p class="meta">No pattern came up more than once.</p>
        {:else}
          <ul class="notes">
            {#each w.patterns as p, i (i)}
              <li class="note">
                <div class="head">
                  <b>{KINDS[p.kind]}</b>
                  <span class="status">{p.count} of {p.of}</span>
                </div>
                <p class="obs">{p.pattern}</p>
                {#if p.examples[0]}<p class="meta">“{p.examples[0]}”</p>{/if}
                <p class="sug">To try: {p.suggestion}</p>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      {#if w.promises.length > 0}
        <div class="set-pad review">
          <h4>Promises you made</h4>
          <ul class="notes">
            {#each w.promises as p, i (i)}
              <li class="note">
                <p class="sug">{p.what}</p>
                <p class="meta">
                  {p.to ? `To ${p.to}` : 'To no one in particular'} · {promiseDue(p)} · in {CHANNELS[
                    p.channel
                  ]}, made {longDate(p.madeOn)}
                </p>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
    {/if}
  </SettingsSection>
{/if}

<style>
  .lines {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .theme {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--text-sm);
  }
  .dim {
    color: var(--fg-muted);
  }
  h4 {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .notes {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .note {
    display: grid;
    gap: var(--sp-1);
    padding: var(--sp-3) var(--set-inset, var(--sp-4));
    min-width: 0;
  }
  .note + .note {
    border-top: 1px solid var(--border);
  }
  .review .note {
    padding-inline: 0;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  /* A word, not a colour, says where it stands. */
  .status {
    flex: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
  .note p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .obs {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .sug {
    font-size: var(--text-base);
  }
  .meta {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .outcome {
    font-size: var(--text-sm);
    font-style: italic;
  }
  .check {
    margin-top: var(--sp-1);
  }
  .review {
    display: grid;
    gap: var(--sp-2);
  }
  .answers {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-1);
  }
</style>
