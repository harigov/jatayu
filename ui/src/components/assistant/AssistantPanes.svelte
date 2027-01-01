<script lang="ts">
  // The assistant's standing work, as four tabs of Settings.
  //
  // What it did, what it is standing by to do, what it remembers, and what is
  // waiting for an answer. These were the Assistant app's four panes; the app
  // is the conversation now, and these are things set up once and looked
  // over now and then -- which is what Settings is for. Everything a routine
  // *made* -- a note, a task, a block of time -- is still in the app that
  // owns it, because that is where you were going to look for it anyway.
  // What is here is only what has no other home.
  //
  // Opening a run's transcript leaves Settings for the Assistant app, where
  // the run is drawn as the conversation it was.

  import { assistant, type Pane } from '../../lib/assistant/assistant.svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { assistantDay } from '../../lib/assistant/assistant-day.svelte'
  import { isLive, isWatch, jobs } from '../../lib/assistant/jobs.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { app } from '../../lib/state.svelte'
  import { DECLINE_REASONS, proposals, recordAs } from '../../lib/assistant/proposals.svelte'
  import { library } from '../../lib/library/library.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { details } from '../../lib/phone/phone.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { graceText, relativeTime } from '../../lib/format'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import {
    DREAM_SCOPE_LABELS,
    monthlySchedule,
    ordinal,
    PROPOSAL_KIND_LABELS,
  } from '../../lib/assistant/dream'
  import { isBriefRoutine } from '../../lib/brief/brief'
  import { phoneDelivery } from '../../lib/phone/phone-notify-text'
  import { PROPOSAL_KINDS } from '../../lib/types'
  import type {
    BriefKind,
    DeclineReason,
    ModelTier,
    Outcome,
    Proposal,
    RoutineInfo,
    RoutineRun,
    Trigger,
    Weekday,
  } from '../../lib/types'
  import { LETTERED_WEEK } from '../../lib/ui/week'
  import AssistantToday from './AssistantToday.svelte'
  import ChangeLog from './ChangeLog.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import DayPicker from '../ui/DayPicker.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import JobCard from './JobCard.svelte'
  import MemoryView from './MemoryView.svelte'
  import ProposalGhost from './ProposalGhost.svelte'
  import SkillProposalPreview from './SkillProposalPreview.svelte'
  import SubTabs from '../ui/SubTabs.svelte'
  import Advanced from '../settings/Advanced.svelte'
  import ChoiceRow from '../settings/ChoiceRow.svelte'
  import FactRow from '../settings/FactRow.svelte'
  import NumberRow from '../settings/NumberRow.svelte'
  import SettingRow from '../settings/SettingRow.svelte'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import ThingRow from '../settings/ThingRow.svelte'
  import TextRow from '../settings/TextRow.svelte'
  import TimeField from '../ui/TimeField.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let {
    pane,
    runsOnly = false,
  }: {
    pane: Pane
    /** "What it did" without its change log, for a page that has a tab for each. */
    runsOnly?: boolean
  } = $props()

  // Loaded when a tab appears rather than when the store is imported, so a
  // vault whose owner never opens these never pays for the queries -- and
  // again each time Settings opens, so coming back is never stale.
  void assistant.start()

  // The change log is read when "What it did" opens, so its tab can say how
  // many changes can still be put back.
  $effect(() => {
    if (pane === 'runs') void assistant.refreshChanges()
  })
  const didTabs = $derived([
    { id: 'runs' as const, label: 'Runs' },
    {
      id: 'changes' as const,
      label: 'Changes',
      count: assistant.changes.filter((c) => !c.undoneAt).length || undefined,
    },
  ])

  // Showing a tab is what marks it read. See `show`.
  $effect(() => {
    void assistant.show(pane)
  })

  const OUTCOME_WORDS: Record<Outcome, string> = {
    running: 'Running',
    done: 'Done',
    failed: 'Failed',
    skipped: 'Skipped',
  }

  // Watches that are still looking get a heading of their own: they are the
  // work that is never "done" while the page is read, and one a person came
  // to check on. A watch that has stopped is history, and sits with the rest.
  const watching = $derived(jobs.watching)
  const otherJobs = $derived(jobs.jobs.filter((j) => !(isWatch(j) && isLive(j))))

  const editing = $derived(assistant.editing)
  // A routine being written takes the place of the list; on a phone, back is Cancel.
  closesOnBack(
    () => pane === 'routines' && editing !== null,
    () => assistant.cancelEdit(),
  )
  // The routine being written is a page over the list of routines, with the
  // way back to it in a phone's top bar.
  inTopBar(() =>
    pane === 'routines' && editing
      ? {
          back: { label: 'Routines', run: () => assistant.cancelEdit() },
          title: editing.name.trim() || 'New routine',
        }
      : null,
  )
  const schedule = $derived(editing?.trigger.type === 'schedule' ? editing.trigger : null)
  const editingIsDream = $derived(editing?.kind?.type === 'dream')

  const sendingAccount = $derived(
    assistant.mailAccounts.find((a) => a.id === editing?.delivery?.email) ??
      assistant.mailAccounts[0],
  )

  /** Send the result to the phone, or stop. Asking and calling go with it. */
  function setPhone(on: boolean) {
    if (!editing) return
    const delivery = (editing.delivery ??= { ask: false, call: false })
    delivery.phone = on
    if (!on) {
      delivery.ask = false
      delivery.call = false
    }
  }

  const phones = $derived(phoneDelivery(assistant.phones, !!editing?.delivery?.phone))

  function setEmail(on: boolean) {
    if (!editing) return
    const delivery = (editing.delivery ??= { ask: false, call: false })
    delivery.email = on ? (assistant.mailAccounts[0]?.id ?? null) : null
  }

  // What the routine editor's model and steps are measured against: the
  // models as Settings → Models has them, and the assistant's own ceiling.
  void agent.loadSettings()
  void models.load()
  // Today's contacts and the picture are the assistant's day, read once here.
  void assistantDay.load()

  const TIERS: ModelTier[] = ['large', 'medium', 'small']
  const TIER_LABELS: Record<ModelTier, string> = {
    large: 'Deep',
    medium: 'Everyday',
    small: 'Fast',
  }

  /** A tier as the model picker lists it: its name and the model it is set
   *  to, or what happens when it is not set up. */
  function tierLabel(tier: ModelTier): string {
    const settings = models.settings
    const config = tier === 'medium' ? settings?.medium : settings?.[tier]
    const model = config?.model.trim()
    if (model) return `${TIER_LABELS[tier]} (${model})`
    if (tier === 'large') return 'Deep (not set up, uses Everyday)'
    if (tier === 'small') return 'Fast (not set up)'
    return TIER_LABELS[tier]
  }

  const defaultSteps = $derived(agent.settings?.maxSteps ?? 24)

  /** Medium is the default, and is stored as no choice at all. */
  function setModel(tier: ModelTier) {
    if (editing) editing.model = tier === 'medium' ? null : tier
  }

  /** Empty is the assistant's own ceiling. */
  function setSteps(steps: number | null) {
    if (editing) editing.maxSteps = steps
  }

  /** A field of the routine being written. */
  function write(change: Partial<RoutineInfo>) {
    if (editing) Object.assign(editing, change)
  }

  function setDelivery(change: { ask?: boolean; call?: boolean; email?: string }) {
    if (editing?.delivery) Object.assign(editing.delivery, change)
  }

  /** One line for where a run's result went, and where it could not. */
  function deliveredWords(run: RoutineRun): { ok: string; failed: string[] } {
    const went: string[] = []
    const failed: string[] = []
    for (const d of run.delivered ?? []) {
      const where = d.to === 'phone' ? 'phone' : 'email'
      if (d.ok) {
        went.push(
          d.to === 'phone'
            ? `sent to your phone${d.detail ? `: ${d.detail}` : ''}`
            : `emailed to ${d.detail}`,
        )
      } else failed.push(`Not sent by ${where}: ${d.detail}`)
    }
    const ok = went.join(' · ')
    return { ok: ok ? ok.charAt(0).toUpperCase() + ok.slice(1) : '', failed }
  }

  // The dreams sit above the routines a person wrote, under their own
  // heading -- see `docs/plans/dreaming.md`'s routines-pane phase. The
  // briefs have a heading of their own too, and no editor here: what they
  // cover and where they go is Settings → Briefs' to say, and the routine
  // editor would offer a name, a prompt and an "ask me" that a brief does
  // not have. See `docs/plans/briefs.md`.
  const dreamRoutines = $derived(assistant.routines.filter((r) => r.kind?.type === 'dream'))
  const briefRoutines = $derived(assistant.routines.filter(isBriefRoutine))
  const customRoutines = $derived(
    assistant.routines.filter((r) => r.kind?.type !== 'dream' && !isBriefRoutine(r)),
  )

  /** A brief's kind, as the pill beside its name says it. */
  const BRIEF_PILLS: Record<BriefKind, string> = {
    morning: 'Morning',
    evening: 'Evening',
    weekly: 'Weekly',
    podcast: 'Daily podcast',
  }

  /** A routine named after its brief ("Morning brief") has said which. */
  const saysKind = (name: string, kind: BriefKind) =>
    name.toLowerCase().includes(BRIEF_PILLS[kind].toLowerCase())

  // However the editor came to be holding a brief, it is the wrong place for
  // one: Settings → Briefs is where it is edited, so that is where it goes.
  $effect(() => {
    if (editing && isBriefRoutine(editing)) {
      assistant.cancelEdit()
      panels.openSettings('briefs')
    }
  })

  /** A routine's trigger, in words -- overriding the service's `when` for the
   *  one shape it cannot yet say. See `monthlySchedule`. */
  function whenLabel(routine: RoutineInfo): string {
    return monthlySchedule(routine.trigger) ?? routine.when
  }

  /** A routine asked to be deleted, until that is answered. */
  let removing = $state<RoutineInfo | null>(null)

  function editRoutine(routine: RoutineInfo) {
    if (isBriefRoutine(routine)) panels.openSettings('briefs')
    else assistant.edit(routine)
  }

  /** What a routine's row says under its name. When it last ran comes early,
   *  since a narrow window cuts the end of the line. */
  function routineLine(routine: RoutineInfo): string {
    const phone =
      routine.delivery?.phone &&
      [routine.delivery.call ? 'calls you' : 'phone', routine.delivery.ask && 'asks you']
        .filter(Boolean)
        .join(', ')
    return [
      !routine.enabled && 'Off',
      whenLabel(routine),
      routine.lastRunAt ? `last ran ${relativeTime(routine.lastRunAt)}` : 'not run yet',
      routine.model && routine.model !== 'medium' && TIER_LABELS[routine.model],
      [phone, routine.delivery?.email && 'email'].filter(Boolean).join(' and '),
    ]
      .filter(Boolean)
      .join(' · ')
  }

  /** The dream's scope or the brief's kind, where the name has not said it. */
  function routineKind(routine: RoutineInfo): string | null {
    if (routine.kind?.type === 'dream') return DREAM_SCOPE_LABELS[routine.kind.scope]
    if (routine.kind?.type === 'brief' && !saysKind(routine.name, routine.kind.brief))
      return BRIEF_PILLS[routine.kind.brief]
    return null
  }

  function routineMenu(routine: RoutineInfo): MenuItem[] {
    const unready = !!agent.settings && !agent.ready
    return tidyMenu([
      {
        label: isBriefRoutine(routine) ? 'Edit in Briefs' : 'Edit',
        icon: 'pencil',
        run: () => editRoutine(routine),
      },
      {
        label: 'Run now',
        icon: 'play',
        hint: unready ? 'Add an AI provider first' : undefined,
        run: () => (unready ? panels.openSettings('models') : void assistant.runNow(routine.id)),
      },
      {
        label: assistant.expanded === routine.id ? 'Hide history' : 'History',
        icon: 'clock',
        run: () => assistant.toggleExpanded(routine.id),
      },
      SEP,
      // Briefs and the nightly review are switched off, not deleted: the
      // service refuses.
      (!routine.kind || routine.kind.type === 'custom') && {
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => (removing = routine),
      },
    ])
  }

  // ── "Waiting for you" ────────────────────────────────────────────────────

  let answered = $state<Proposal[]>([])
  let loadingAnswered = $state(false)

  /** The last seven days of answered proposals, for the reading underneath
   *  the pending list. Its own load rather than folded into `assistant.start`,
   *  since nothing else in this app wants it. */
  async function loadAnswered() {
    loadingAnswered = true
    try {
      const madeSince = new Date(Date.now() - 7 * 24 * 60 * 60 * 1000).toISOString()
      answered = await proposals.query({
        states: ['accepted', 'declined', 'expired'],
        madeSince,
        limit: 50,
      })
    } finally {
      loadingAnswered = false
    }
  }

  $effect(() => {
    if (pane === 'proposals') void loadAnswered()
  })

  /** Where a proposal's own record would be opened, once it is real. A
   *  memory or a routine stays in Settings; everything else belongs to
   *  whichever app owns the record, so Settings closes to show it. */
  function openAbout(p: Proposal) {
    const leave = (section: 'todo' | 'calendar' | 'notes' | 'mail') => {
      panels.closeSettings()
      void app.goTo(section)
    }
    switch (p.kind) {
      case 'task':
        leave('todo')
        break
      case 'block':
        leave('calendar')
        break
      case 'note':
        leave('notes')
        break
      case 'mail':
        leave('mail')
        break
      case 'memory':
        assistant.setPane('memory')
        break
      case 'routine':
        assistant.setPane('routines')
        break
      case 'skill':
        panels.openSettings('skills')
        break
      case 'log': {
        panels.closeSettings()
        const value = recordAs(p, 'log')
        if (value && !value.newContact && handedOver('library', `item:${value.log.itemId}`)) break
        void app.goTo('library').then((went) => {
          if (went && value && !value.newContact) void library.open(value.log.itemId)
        })
        break
      }
    }
  }

  function outcomeWord(p: Proposal): string {
    const o = p.outcome
    if (o.type === 'accepted') return o.edited ? 'Accepted, edited' : 'Accepted'
    if (o.type === 'declined') return 'Dismissed'
    if (o.type === 'expired') return 'Expired'
    return ''
  }

  function outcomeAt(p: Proposal): string {
    return p.outcome.type === 'pending' ? '' : p.outcome.at
  }

  function reasonLabel(reason?: DeclineReason | null): string {
    if (!reason) return ''
    if (reason.type === 'other') return reason.text
    return DECLINE_REASONS.find((d) => d.reason.type === reason.type)?.label ?? ''
  }

  function setTime(at: string) {
    if (editing && editing.trigger.type === 'schedule') editing.trigger = { ...editing.trigger, at }
  }

  function setLead(minutes: number) {
    if (!editing || editing.trigger.type !== 'beforeEvent') return
    editing.trigger = { ...editing.trigger, leadMinutes: Math.max(5, Math.round(minutes)) }
  }

  function toggleDay(day: Weekday) {
    if (!editing || editing.trigger.type !== 'schedule') return
    const days = editing.trigger.days.includes(day)
      ? editing.trigger.days.filter((d) => d !== day)
      : [...editing.trigger.days, day]
    editing.trigger = { ...editing.trigger, days }
  }

  /** What a trigger the editor cannot draw says for itself. */
  function triggerWords(t: Trigger): string {
    if (t.type === 'beforeEvent') return `${t.leadMinutes} minutes before a meeting`
    if (t.type === 'taskDue') return 'Before a task falls due'
    return 'Only when you ask'
  }

  /**
   * Show a run's transcript, as a conversation in the Assistant app.
   *
   * Every tool it called and every word it said, one click from the summary.
   * That transcript is what stands in for a review queue: what the assistant
   * did is auditable rather than pre-approved. It used to open in the rail;
   * the page has the room for a run's whole list of steps, and the rail is
   * not on screen while Settings is.
   */
  async function openRun(run: RoutineRun) {
    const thread = run.conversationId
    if (!thread) return
    assistant.openRun = run.id
    panels.closeSettings()
    // Loaded first, because loading opens the latest conversation when none
    // is open; the run's own thread is then put on screen over the top.
    await agent.load()
    if (await app.goTo('assistant')) {
      details.open('assistant')
      await agent.openThread(thread)
    }
  }

  function runMenu(run: RoutineRun): MenuItem[] {
    return tidyMenu([
      {
        label: 'Open the chat',
        icon: 'quote',
        disabled: !run.conversationId,
        run: () => void openRun(run),
      },
      SEP,
      {
        label: 'Remove from this list',
        icon: 'trash',
        danger: true,
        run: () => void assistant.removeRun(run.id),
      },
    ])
  }
</script>

<div class="panes">
  {#if assistant.loading}<Loading />{/if}

  <div class="body">
    {#if pane === 'runs'}
      <!-- The runs, and beside them what it changed without asking, which can
           be put back. -->
      {#if !runsOnly}<SubTabs
          tabs={didTabs}
          bind:value={() => assistant.didView, (v: 'runs' | 'changes') => (assistant.didView = v)}
          label="Runs or changes"
        />{/if}
      {#if assistant.didView === 'changes' && !runsOnly}
        <ChangeLog />
      {:else}
        <AssistantToday />
        {#if assistant.runs.length === 0 && jobs.jobs.length === 0}
          <EmptyState lead="{agent.displayName} hasn’t done anything yet">
            {#snippet note()}
              Set up a routine and its work shows here. Notes, tasks and time blocks go to their own
              apps.
              {#if jobs.enabled}
                Longer research and things to watch run in the background and show here too.
              {/if}
            {/snippet}
            {#snippet action()}
              {#if app.supportsRoutines}
                <button class="btn btn-primary" onclick={() => assistant.setPane('routines')}>
                  Set up a routine
                </button>
              {/if}
            {/snippet}
          </EmptyState>
        {:else}
          <!-- Work it took away to do, above what its routines did: there is
               little of it and it is the part that is still moving. A job or a
               watch is the one thing here that can be going while it is read. -->
          <div>
            {#if watching.length > 0}
              <SettingsSection title="Watching" plain>
                <div class="cards">
                  {#each watching as job (job.id)}
                    <JobCard {job} onremove={() => void jobs.remove(job.id)} />
                  {/each}
                </div>
              </SettingsSection>
            {/if}
            {#if otherJobs.length > 0}
              <SettingsSection title="Background work" plain>
                <div class="cards">
                  {#each otherJobs as job (job.id)}
                    <JobCard {job} onremove={() => void jobs.remove(job.id)} />
                  {/each}
                </div>
              </SettingsSection>
            {/if}
            {#if assistant.runs.length > 0}
              <SettingsSection title="Routine runs" plain>
                <div class="cards">
                  {#each assistant.runs as run (run.id)}
                    <article
                      class="card"
                      class:unseen={!run.seen}
                      oncontextmenu={(e) => menu.show(e, runMenu(run))}
                    >
                      <header class="cardhead">
                        <span class="name">{run.routineName}</span>
                        <span class="pill {run.outcome}">{OUTCOME_WORDS[run.outcome]}</span>
                        <span class="spacer"></span>
                        <span class="dim">{relativeTime(run.startedAt)}</span>
                      </header>

                      {#if run.reason}
                        <p class="reason">{run.reason}</p>
                      {/if}

                      {#if run.summary}
                        <!-- Safe by construction, and checked: `renderMarkdown` escapes
                           the text before it converts any of it, so every angle
                           bracket that comes back was written by that module. The
                           same argument the rail makes, with the same tests behind it
                           in `scripts/markdown.test.mjs`. -->
                        <div class="said">
                          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                          {@html renderMarkdown(run.summary, { linkHosts: true })}
                        </div>
                      {/if}

                      {#if run.delivered?.length}
                        {@const words = deliveredWords(run)}
                        {#if words.ok}<p class="hint">{words.ok}</p>{/if}
                        {#each words.failed as line, i (i)}
                          <p class="reason">{line}</p>
                        {/each}
                      {/if}

                      {#if run.conversationId}
                        <footer class="cardfoot">
                          <button class="link" onclick={() => void openRun(run)}>
                            See each step
                          </button>
                          {#if run.steps > 0}
                            <span class="dim"
                              >· {run.steps} {run.steps === 1 ? 'step' : 'steps'}</span
                            >
                          {/if}
                        </footer>
                      {/if}
                    </article>
                  {/each}
                </div>
              </SettingsSection>
            {/if}
          </div>
        {/if}
      {/if}
    {:else if pane === 'routines'}
      {#if editing}
        <div>
          <SettingsSection title="Routine">
            <TextRow
              label="Name"
              placeholder="Morning brief"
              value={editing.name}
              oninput={(name: string) => write({ name })}
            />
            <TextRow
              label={editingIsDream ? 'Anything to add' : 'What it should do'}
              hint={editingIsDream
                ? 'Added to the usual instructions. Jatayu still only suggests.'
                : 'Say what to look at and what you want back.'}
              lines={6}
              placeholder={editingIsDream
                ? 'Pay particular attention to how the garden is doing.'
                : 'Look at what is due today and leave me a note with the three things that matter.'}
              value={editing.instructions}
              oninput={(instructions: string) => write({ instructions })}
            />
            <SwitchRow
              label="On"
              hint="Off pauses it and keeps your words."
              checked={editing.enabled}
              onchange={(enabled: boolean) => write({ enabled })}
            />
            <Advanced>
              <ChoiceRow
                label="Model"
                hint="Which model runs it. Set them up in Settings → Models."
                value={editing.model ?? 'medium'}
                options={TIERS.map((value) => ({ value, label: tierLabel(value) }))}
                onchange={setModel}
              />
              <NumberRow
                label="Most steps per run"
                hint="Leave empty to use {defaultSteps}."
                info="Each step reads or changes something. The routine stops after this many."
                min={1}
                max={100}
                clearable
                placeholder={String(defaultSteps)}
                value={editing.maxSteps ?? null}
                onchange={setSteps}
              />
            </Advanced>
          </SettingsSection>

          <SettingsSection
            title="When"
            note="If it’s more than {graceText(editing.graceMinutes)} late, it’s skipped."
          >
            {#if schedule}
              <SettingRow
                label="Time"
                for="routine-time"
                hint={app.vaultOnThisPhone
                  ? 'A phone that keeps its own vault runs routines only when the system lets it.'
                  : null}
              >
                <TimeField id="routine-time" required value={schedule.at} onchange={setTime} />
              </SettingRow>
              {#if schedule.dayOfMonth != null}
                <FactRow label="Once a month" value="On the {ordinal(schedule.dayOfMonth)}" />
              {:else}
                <SettingRow label="Days" hint="No day chosen means every day.">
                  <DayPicker
                    week={LETTERED_WEEK}
                    picked={schedule.days}
                    ontoggle={toggleDay}
                    label="Days"
                  />
                </SettingRow>
              {/if}
            {:else if editing.trigger.type === 'beforeEvent'}
              <NumberRow
                label="Before a meeting starts"
                hint="Once per meeting. Skipped if the computer is asleep."
                unit="minutes"
                min={5}
                max={1440}
                step={5}
                value={editing.trigger.leadMinutes}
                onchange={(n: number | null) => n !== null && setLead(n)}
              />
            {:else}
              <FactRow label="Runs" value={triggerWords(editing.trigger)} />
            {/if}
            <Advanced>
              <NumberRow
                label="Run late by up to"
                hint="After this, a missed run is skipped."
                unit="minutes"
                min={0}
                max={20160}
                step={5}
                value={editing.graceMinutes}
                onchange={(n: number | null) =>
                  n !== null && write({ graceMinutes: Math.round(n) })}
              />
            </Advanced>
          </SettingsSection>

          {#if !editingIsDream}
            <SettingsSection
              title="When it’s done"
              note="Every run is saved in Activity, under Background work. It can also come to you."
            >
              {#if phones.offer}
                <SwitchRow
                  label="Your phone"
                  hint="Sends a notification with the routine’s name only."
                  info="Opening it shows the run, where you can carry on."
                  checked={!!editing.delivery?.phone}
                  onchange={setPhone}
                />
              {/if}
              {#if editing.delivery?.phone}
                <SwitchRow
                  child
                  label="Ask me when it needs me"
                  hint="Before deleting or sending. With no answer in 30 minutes, that waits for later."
                  info="It also asks when only you can answer. With no answer it makes its best guess and says so."
                  checked={editing.delivery.ask ?? false}
                  onchange={(ask: boolean) => setDelivery({ ask })}
                />
                <SwitchRow
                  child
                  label="Call me with it"
                  hint="Your phone rings and Jatayu tells you."
                  info="Ask follow-up questions on the call. If you don’t pick up, you get a missed call."
                  checked={editing.delivery.call ?? false}
                  onchange={(call: boolean) => setDelivery({ call })}
                />
              {/if}
              <SwitchRow
                label="Email it to me"
                hint={sendingAccount
                  ? `From ${sendingAccount.address} to itself.`
                  : 'Add a mail account to have it emailed to you.'}
                checked={!!editing.delivery?.email}
                disabled={assistant.mailAccounts.length === 0 && !editing.delivery?.email}
                onchange={setEmail}
              />
              {#if editing.delivery?.email && assistant.mailAccounts.length > 1}
                <ChoiceRow
                  child
                  label="Mail account"
                  value={editing.delivery.email}
                  options={assistant.mailAccounts.map((a) => ({ value: a.id, label: a.address }))}
                  onchange={(email: string) => setDelivery({ email })}
                />
              {/if}
            </SettingsSection>
          {/if}

          <div class="set-buttons end editorfoot">
            <button class="btn" onclick={() => assistant.cancelEdit()}>Cancel</button>
            <button
              class="btn btn-primary"
              disabled={!editing.name.trim() || !editing.instructions.trim()}
              onclick={() => void assistant.save()}
            >
              Save
            </button>
          </div>
        </div>
      {:else}
        {#snippet routineRow(routine: RoutineInfo)}
          <ThingRow
            name={routine.name}
            hint={routineLine(routine)}
            meta={routineKind(routine)}
            off={!routine.enabled}
            onopen={() => editRoutine(routine)}
            items={() => routineMenu(routine)}
          >
            {#snippet control()}
              <!-- A brief is switched on and off in Briefs, beside what it covers. -->
              {#if !isBriefRoutine(routine)}
                <input
                  class="switch"
                  type="checkbox"
                  role="switch"
                  aria-label="{routine.name} on"
                  checked={routine.enabled}
                  onchange={() => void assistant.toggle(routine)}
                />
              {/if}
            {/snippet}
            {#if assistant.expanded === routine.id}
              <div class="runlog">
                {#each assistant.logFor(routine.id) as run (run.id)}
                  <div class="runrow">
                    <span class="pill {run.outcome}">{OUTCOME_WORDS[run.outcome]}</span>
                    <span class="dim">{relativeTime(run.startedAt)}</span>
                    {#if routine.kind?.type === 'dream'}
                      <!-- Lazy, and only for a dream: the count is a query per
                           row, and only a dream's runs are ever worth asking
                           about proposals -- see docs/plans/dreaming.md. -->
                      {#await proposals.query({ runId: run.id })}
                        <span class="dim">…</span>
                      {:then rows}
                        {#if rows.length > 0}
                          <span class="dim">
                            {rows.length}
                            {rows.length === 1 ? 'suggestion' : 'suggestions'}
                          </span>
                        {/if}
                      {/await}
                    {/if}
                    {#if run.conversationId}
                      <button class="link" onclick={() => void openRun(run)}>See steps</button>
                    {/if}
                  </div>
                {:else}
                  <p class="hint">Not run yet.</p>
                {/each}
              </div>
            {/if}
          </ThingRow>
        {/snippet}

        <div>
          {#if dreamRoutines.length > 0}
            <SettingsSection title="Nightly review">
              <ul class="set-list">
                {#each dreamRoutines as routine (routine.id)}
                  {@render routineRow(routine)}
                {/each}
              </ul>
            </SettingsSection>
          {/if}
          {#if briefRoutines.length > 0}
            <SettingsSection
              title="Briefs"
              note="Added when you turn a brief on. Edit them in Settings → Briefs."
            >
              <ul class="set-list">
                {#each briefRoutines as routine (routine.id)}
                  {@render routineRow(routine)}
                {/each}
              </ul>
            </SettingsSection>
          {/if}
          <SettingsSection
            title="Your routines"
            info="Pick a time and say what to do, in your own words. Jatayu does it on schedule."
          >
            {#snippet aside()}
              {#if app.supportsRoutines}
                <button class="btn btn-sm btn-outline" onclick={() => void assistant.draft()}>
                  New routine
                </button>
              {/if}
            {/snippet}
            {#if customRoutines.length > 0}
              <ul class="set-list">
                {#each customRoutines as routine (routine.id)}
                  {@render routineRow(routine)}
                {/each}
              </ul>
            {:else}
              <p class="set-pad set-empty">No routines yet. Add one, such as a Friday review.</p>
            {/if}
          </SettingsSection>
          {#if assistant.routines.length === 0}
            <SettingsSection title="Start from one" note="Pick one and change anything you like.">
              {#each assistant.templates as t (t.name)}
                <button
                  class="set-row set-link template"
                  disabled={!t.available}
                  onclick={() => void assistant.draft(t)}
                >
                  <span class="set-words">
                    <span class="set-name">{t.name}</span>
                    <span class="set-hint">{t.note}</span>
                    {#if !t.available}
                      <span class="set-hint">Needs a calendar.</span>
                    {/if}
                  </span>
                </button>
              {/each}
            </SettingsSection>
          {/if}
        </div>
      {/if}
    {:else if pane === 'memory'}
      <MemoryView />
    {:else}
      <!-- "Waiting for you": every pending proposal, grouped by kind, and a
           short history of what has been answered lately. -->
      {#if proposals.pending.length === 0}
        <EmptyState lead="No suggestions right now">
          {#snippet note()}
            When Jatayu has something ready, like a task or a time block, it waits here for you to
            accept or dismiss.
          {/snippet}
        </EmptyState>
      {:else}
        {#each PROPOSAL_KINDS as kind (kind)}
          {@const rows = proposals.forKind(kind)}
          {#if rows.length > 0}
            <p class="eyebrow heading">{PROPOSAL_KIND_LABELS[kind]}</p>
            {#each rows as p (p.id)}
              {#if kind === 'skill'}
                <ProposalGhost proposal={p} color="var(--fg-subtle)" onopen={() => openAbout(p)}>
                  <SkillProposalPreview proposal={p} />
                </ProposalGhost>
              {:else}
                <ProposalGhost proposal={p} color="var(--fg-subtle)" onopen={() => openAbout(p)} />
              {/if}
            {/each}
          {/if}
        {/each}
      {/if}

      <p class="eyebrow heading">Recently answered</p>
      {#if loadingAnswered}
        <Loading />
      {:else if answered.length === 0}
        <p class="hint">Nothing answered in the last seven days.</p>
      {:else}
        {#each answered as p (p.id)}
          <div class="answered">
            <span class="memtext">{p.caption}</span>
            <span class="dim">{outcomeWord(p)}</span>
            {#if p.outcome.type === 'declined' && p.outcome.reason}
              <span class="dim">{reasonLabel(p.outcome.reason)}</span>
            {/if}
            {#if outcomeAt(p)}
              <span class="dim">{relativeTime(outcomeAt(p))}</span>
            {/if}
          </div>
        {/each}
      {/if}
    {/if}
  </div>
</div>

{#if removing}
  <ConfirmDialog
    title="Delete this routine?"
    detail={'“' +
      removing.name +
      '” goes to Recently deleted, where you can restore it. The record of its past runs doesn’t.'}
    confirmLabel="Delete"
    onconfirm={() => {
      if (removing) void assistant.remove(removing.id)
      removing = null
    }}
    oncancel={() => (removing = null)}
  />
{/if}

<style>
  .panes {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }

  .spacer {
    flex: 1;
  }

  .dim {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-sm);
  }

  .body {
    display: grid;
    align-content: start;
    gap: var(--sp-3);
    min-width: 0;
  }

  .lead {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 1.55;
  }

  .card {
    display: grid;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }

  /* A run not looked at yet has the dot of something unread. */
  .card.unseen .cardhead::before {
    content: '';
    flex: none;
    width: 8px;
    height: 8px;
    margin-right: calc(-1 * var(--sp-1));
    border-radius: 50%;
    background: var(--accent);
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

  /* An outcome or a dream's scope: a word, since it is not pressed. */
  .pill {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }

  .pill.failed {
    color: var(--danger);
  }

  .reason {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  .said {
    color: var(--fg);
    font-size: var(--text-base);
    line-height: 1.55;
  }

  .said :global(p + p) {
    margin-top: var(--sp-2);
  }

  .said :global(ul),
  .said :global(ol) {
    margin: var(--sp-2) 0 var(--sp-2) var(--sp-4);
  }

  .link {
    color: var(--accent);
    font-size: var(--text-sm);
  }

  .link:hover {
    text-decoration: underline;
  }

  .cards {
    display: grid;
    gap: var(--sp-3);
  }

  .editorfoot {
    margin-top: var(--sp-4);
  }

  .template:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .hint {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: 1.5;
  }

  .memtext {
    flex: 1;
    color: var(--fg);
    font-size: var(--text-base);
    text-align: left;
  }

  .memtext:hover {
    text-decoration: underline dotted;
  }

  /* A group of proposals, and what was answered lately. */
  .heading {
    margin-top: var(--sp-2);
  }

  .runlog {
    display: grid;
    gap: var(--sp-1);
    margin-top: var(--sp-2);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
  }

  .runrow {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }

  .answered {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    padding: var(--sp-2) 0;
    border-bottom: 1px solid var(--border);
    font-size: var(--text-sm);
  }

  .answered .memtext {
    flex: 1;
    color: var(--fg);
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     One column, and an action under a card is a finger's height: the
     links in a card's foot, a memory's own buttons, a proposal's two
     answers. */
  :global([data-phone]) .cardhead,
  :global([data-phone]) .runrow,
  :global([data-phone]) .answered {
    flex-wrap: wrap;
  }
  :global([data-phone]) .cardfoot {
    flex-wrap: wrap;
    gap: 0 var(--sp-1);
    margin-inline: calc(var(--sp-2) * -1);
  }
  :global([data-phone]) .cardfoot .link,
  :global([data-phone]) .runrow .link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 0 var(--sp-2);
    font-size: var(--text-base);
  }
  :global([data-phone]) .cardfoot .dim {
    padding: 0 var(--sp-2);
  }
  :global([data-phone]) .memtext {
    flex: 1 1 100%;
    min-height: 44px;
    padding: var(--sp-2) 0;
  }
  /* What the Overview and Assistant pass added beside it: the card's own
     padding, the head's spacer dropped when it wraps, the "more" links at a
     finger's height, and fields sized to the column. */
  :global([data-phone]) .card {
    padding: var(--sp-3);
  }
  :global([data-phone]) .cardhead .spacer {
    display: none;
  }
  :global([data-phone]) .panes .more {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 0 var(--sp-2);
  }
</style>
