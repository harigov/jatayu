<script lang="ts">
  // Configuring meeting notes: the Meetings tab of the settings dialog.
  //
  // Sections in the order the decisions actually get made: whether to do this
  // at all (blocked until the speech model is chosen and working), which
  // speech model that is and where the audio goes, what the note looks like,
  // when a call starts a recording, and — last, because it is opt-in on top
  // of an opt-in feature — whether voices are matched to names at all.
  //
  // Split into three tabs along those lines -- General, Calls, Voices -- since
  // one column of it ran so far down that the Save sat out of sight. Each tab
  // holds part of the one draft, so the Save is at the foot of all three and
  // saves what was changed on any of them. The voices themselves are recorded
  // and deleted by their own buttons, as they always were.
  //
  // How speech becomes text is not chosen here. It is the platform's speech
  // model, on its own card in Settings → Models, shared with anything else
  // that listens; this pane says in a line which one it is and opens that tab.
  //
  // Edited on a draft, saved together, the same shape `AgentPanel` uses and
  // for the same reason: a half-made choice must not be what the next
  // detected call is recorded with.

  import { onDestroy } from 'svelte'
  import { api, isMock } from '../../../lib/api'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { calendar } from '../../../lib/calendar/calendar.svelte'
  import { plural, relativeTime } from '../../../lib/format'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import { app } from '../../../lib/state.svelte'
  import { describeSpeech } from '../../../lib/meetings/meetings-format'
  import { models } from '../../../lib/models/models.svelte'
  import { eloquenceProblem, sameModel } from '../../../lib/meetings/speaking-format'
  import { purpose } from '../../../lib/goals/purpose.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { shownTab } from '../../../lib/ui/subtabs'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { templates } from '../../../lib/meetings/templates.svelte'
  import type {
    EloquenceSettings,
    MeetingSettings,
    Offer,
    VoiceprintInfo,
  } from '../../../lib/types'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import EloquenceSection from '../parts/EloquenceSection.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  // Read afresh each time the tab opens: the speech model may have been
  // changed in Settings → Models since this view was last read.
  void meetings.reload()
  void models.load()
  void meetings.loadVoiceprints()
  void calendar.start()
  void purpose.load()
  // Only the settings: the brief's web lookup waits on web search being on.
  void agent.loadSettings()
  // Whether this computer can tell that another app has the microphone. Only
  // the desktop app answers; elsewhere the row stays.
  let micWatched = $state(true)
  void api
    .wakeSettings()
    .then((w) => (micWatched = w.micWatched !== false))
    .catch(() => {})

  let draft = $state<MeetingSettings | null>(null)
  let notice = $state<string | null>(null)
  let problem = $state<string | null>(null)
  let saving = $state(false)
  // Where nothing can record a call, nothing about recording one is offered.
  const records = $derived(app.can('recordMeetings'))
  const tabs = $derived(
    settingsParts('meetings').filter((p) => settingsPartShown('meetings', p.id)),
  )
  let picked = $state('general')
  takesPart(
    settingsParts('meetings').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  function say(message: string) {
    notice = message
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 4000)
  }
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
  })

  $effect(() => {
    if (!draft && meetings.view) draft = structuredClone($state.snapshot(meetings.view.settings))
  })

  async function save() {
    if (!draft) return
    notice = null
    problem = null
    problem = eloquenceProblem(draft.eloquence)
    if (problem) return
    saving = true
    try {
      // The words to spell right are Settings → Models → Speech's now. This
      // draft may hold an older list, so the stored one is what goes back.
      const stored = (await api.meetingSettings()).settings.vocabulary
      const matched = meetings.view?.settings.voiceprints === true
      await meetings.save({ ...$state.snapshot(draft), vocabulary: stored })
      draft = structuredClone($state.snapshot(meetings.view!.settings))
      if (matched && !draft.voiceprints) offeringForget = true
      say('Saved.')
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      saving = false
    }
  }

  // Nothing to save until something differs from what the vault holds, the way
  // Briefs and Keeping in touch work. The voices are recorded and deleted by
  // their own buttons and never ride on this draft.
  /** A draft without what is not this page's to save: the words to spell
   *  right, and whether the scores are trusted, which its own button sets. */
  const own = (s: MeetingSettings) =>
    JSON.stringify({ ...s, vocabulary: [], eloquence: { ...s.eloquence, trusted: null } })
  const dirty = $derived(!!draft && !!meetings.view && own(draft) !== own(meetings.view.settings))

  // ── Speech ──────────────────────────────────────────────────────────

  /** The speech model in a line: which it is, from the view's own read. */
  const speechLine = $derived(describeSpeech(meetings.view?.speech, models.runsOn('this computer')))
  /** Whether calls are heard by one of our own models on a model server. */
  const onServer = $derived(
    models.onModelServer && meetings.view?.speech?.transcriber.type === 'local',
  )

  const OFFER_CHOICES: { value: Offer; label: string }[] = [
    { value: 'off', label: 'Off' },
    { value: 'ask', label: 'Ask' },
    { value: 'always', label: 'Always' },
  ]

  function toggleCalendar(id: string) {
    if (!draft) return
    const set = new Set(draft.calendars.calendarIds)
    if (set.has(id)) set.delete(id)
    else set.add(id)
    draft.calendars = { ...draft.calendars, calendarIds: [...set] }
  }

  function toggleArea(id: string) {
    if (!draft) return
    const set = new Set(draft.calendars.areaIds)
    if (set.has(id)) set.delete(id)
    else set.add(id)
    draft.calendars = { ...draft.calendars, areaIds: [...set] }
  }

  function removeSkipped(uid: string) {
    if (!draft) return
    draft.skippedSeries = draft.skippedSeries.filter((s) => s !== uid)
  }

  // ── Template ────────────────────────────────────────────────────────
  //
  // Templates are one list now, shared with the journal and notes and edited
  // in Settings → Templates. All that is the meetings' own is which one a
  // recording is written up from when nobody picked one.

  void templates.load()

  /** Offered for meetings, plus whatever the default names if it is not. */
  const meetingTemplates = $derived.by(() => {
    const offered = templates.for('meetings')
    const current = templates.byId(draft?.defaultTemplate)
    return current && !offered.includes(current) ? [...offered, current] : offered
  })

  // ── Before a meeting ────────────────────────────────────────────────
  //
  // The brief is not meeting notes: it is made for a meeting with other
  // people in it whether or not anything is recorded, so it has a switch of
  // its own and does not wait for the speech model. It rides the same draft
  // and the same Save as everything else here.

  const BRIEF_LEADS = [5, 10, 15, 30]

  /** The choices, and the one in force if it is none of them -- set by hand in the file. */
  const briefLeads = $derived(
    draft && !BRIEF_LEADS.includes(draft.brief.leadMinutes)
      ? [...BRIEF_LEADS, draft.brief.leadMinutes].sort((a, b) => a - b)
      : BRIEF_LEADS,
  )

  /** A brief looks nothing up while web search is off for the assistant. The
   *  brief's own switch keeps what it holds for when it is on again. */
  const webSearch = $derived(agent.settings?.web === true)

  /** The check acts on what is stored, so it waits while this differs. */
  const eloquenceUnsaved = $derived.by(() => {
    const stored = meetings.view?.settings.eloquence
    if (!draft || !stored) return false
    return (
      draft.eloquence.enabled !== stored.enabled || !sameModel(draft.eloquence.model, stored.model)
    )
  })

  // ── Voices ──────────────────────────────────────────────────────────

  let enrolling = $state(false)
  let enrolNotice = $state<string | null>(null)
  let pendingVoiceDelete = $state<VoiceprintInfo | null>(null)
  let confirmingDeleteAll = $state(false)
  /** Matching was just switched off: ask about what past meetings hold. */
  let offeringForget = $state(false)

  async function enrol() {
    enrolling = true
    enrolNotice = null
    try {
      await meetings.enrolVoice()
      enrolNotice = 'Recorded.'
    } catch (e) {
      enrolNotice = e instanceof Error ? e.message : String(e)
    } finally {
      enrolling = false
    }
  }

  async function deleteVoiceprint() {
    const v = pendingVoiceDelete
    pendingVoiceDelete = null
    if (!v) return
    try {
      await meetings.deleteVoiceprint(v.id)
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    }
  }

  async function deleteAllVoiceprints() {
    confirmingDeleteAll = false
    offeringForget = false
    try {
      await meetings.deleteAllVoiceprints()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    }
  }
</script>

{#if !draft}
  <Loading centred />
{:else}
  <SubTabs {tabs} bind:value={picked} label="Meetings" />

  {#if sub === 'general'}
    <SettingsSection title="Meeting notes">
      {#if !records}
        <p class="set-pad">Recording a meeting needs a computer.</p>
      {:else}
        <SwitchRow
          label="Take meeting notes"
          hint={meetings.view?.usable
            ? 'Offers to record when a meeting starts, then writes the notes.'
            : (meetings.view?.problem ?? 'Choose a speech model in Settings → Models first.')}
          checked={draft.enabled}
          disabled={!meetings.view?.usable && !draft.enabled}
          onchange={(on: boolean) => draft && (draft.enabled = on)}
        />
        <LinkRow
          label="Speech model"
          hint="Also used for voice typing and talking."
          value={speechLine}
          tab="models"
          part="speech"
        />
        <p class="set-pad">
          {#if !meetings.view?.speech}
            Nothing is recorded until a speech model is chosen, so no audio goes anywhere yet.
          {:else if onServer}
            Audio is sent to your model server and deleted after the notes are written. The
            transcript is kept.
          {:else if meetings.view?.remote}
            Audio is sent to your speech provider and deleted after the notes are written. The
            transcript is kept.
          {:else if app.elsewhere}
            Audio is sent to {app.elsewhere} and deleted there after the notes are written. The transcript
            is kept.
          {:else}
            Audio stays on this computer and is deleted after the notes are written. The transcript
            is kept.
          {/if}
        </p>
      {/if}
    </SettingsSection>

    <SettingsSection title="Template">
      <ChoiceRow
        label="Write notes from"
        value={draft.defaultTemplate ?? null}
        options={meetingTemplates.length === 0
          ? [{ value: null, label: 'Built-in meeting notes' }]
          : meetingTemplates.map((t) => ({ value: t.id, label: t.name }))}
        onchange={(id: string | null) => draft && (draft.defaultTemplate = id)}
      />
      <LinkRow
        label="Edit templates"
        hint="Headings stay. The text under each says what Jatayu writes there."
        tab="templates"
      />
    </SettingsSection>

    <SettingsSection title="Before a meeting">
      <SwitchRow
        label="Prepare a brief before each meeting with other people"
        hint="Uses your mail and notes. Written by your Everyday model; without one, facts only."
        info="Agenda, who’s coming, and what you meant to raise. Shown on the event in Calendar, and with the offer to take notes."
        checked={draft.brief.enabled}
        onchange={(on: boolean) => draft && (draft.brief.enabled = on)}
      />
      {#if draft.brief.enabled}
        <ChoiceRow
          child
          label="Prepare it"
          value={draft.brief.leadMinutes}
          options={briefLeads.map((m) => ({ value: m, label: `${m} minutes before` }))}
          onchange={(m: number) => draft && (draft.brief.leadMinutes = m)}
        />
        <SwitchRow
          child
          label="Look up organizations on the web"
          hint={webSearch
            ? 'Only the organization’s name is sent, when you have nothing on it.'
            : 'Turn on web search in Settings → Web search first.'}
          info="One web search per unknown organization. Never anyone’s name or anything from your mail or notes."
          checked={webSearch && draft.brief.web}
          disabled={!webSearch}
          onchange={(on: boolean) => draft && (draft.brief.web = on)}
        />
      {/if}
    </SettingsSection>

    <!-- A vault served by an older version has no scoring to set. -->
    {#if draft.eloquence}
      <EloquenceSection
        value={draft.eloquence}
        unsaved={eloquenceUnsaved}
        onchange={(next: EloquenceSettings) => draft && (draft.eloquence = next)}
      />
    {/if}
  {:else if sub === 'calls'}
    <SettingsSection title="Recording">
      <ChoiceRow
        label="When calls start"
        hint={draft.offer === 'off'
          ? 'Never offers to record.'
          : draft.offer === 'ask'
            ? 'Offers about a minute before a meeting with others. Nothing records until you say.'
            : 'Records every meeting with others on these calendars without asking. Tell them.'}
        info={draft.offer === 'ask'
          ? 'The offer is a banner here, and a notification if the app is behind other windows.'
          : null}
        value={draft.offer}
        options={OFFER_CHOICES}
        onchange={(offer: Offer) => draft && (draft.offer = offer)}
      />
      {#if draft.offer === 'ask'}
        <SwitchRow
          child
          label="Start recording automatically after you join"
          hint="A mini window offers to join and record. Joined another way, recording starts in 15 s."
          info="Recording starts after 15 seconds unless you cancel."
          checked={draft.autoRecord}
          onchange={(on: boolean) => draft && (draft.autoRecord = on)}
        />
      {/if}
      {#if draft.offer !== 'off' && micWatched}
        <SwitchRow
          child
          label="Also offer when another app starts using the microphone"
          hint="For calls not on your calendar, like Zoom in a browser."
          checked={draft.micOffer}
          onchange={(on: boolean) => draft && (draft.micOffer = on)}
        />
      {/if}
      <SwitchRow
        label="Stop automatically once the meeting is over"
        hint="Even if it runs past its time."
        checked={draft.autoStop}
        onchange={(on: boolean) => draft && (draft.autoStop = on)}
      />
    </SettingsSection>

    {#if calendar.calendars.length > 0 || purpose.areas.length > 0}
      <SettingsSection
        title="Which calendars"
        note="None checked means all calendars."
        info="Check some to limit to them, or check an area to include its calendars."
      >
        {#if calendar.calendars.length > 0}
          <div>
            <div class="set-group">Calendars</div>
            <div class="set-ticks" role="group" aria-label="Calendars">
              {#each calendar.calendars as c (c.id)}
                <label>
                  <input
                    type="checkbox"
                    checked={draft.calendars.calendarIds.includes(c.id)}
                    onchange={() => toggleCalendar(c.id)}
                  />
                  {c.name}
                </label>
              {/each}
            </div>
          </div>
        {/if}
        {#if purpose.areas.length > 0}
          <div>
            <div class="set-group">Areas</div>
            <div class="set-ticks" role="group" aria-label="Areas">
              {#each purpose.areas as r (r.id)}
                <label>
                  <input
                    type="checkbox"
                    checked={draft.calendars.areaIds.includes(r.id)}
                    onchange={() => toggleArea(r.id)}
                  />
                  {r.icon}
                  {r.name}
                </label>
              {/each}
            </div>
          </div>
        {/if}
      </SettingsSection>
    {/if}

    {#if draft.skippedSeries.length > 0}
      <SettingsSection title="Never for these meetings">
        <ul class="set-list" aria-label="Never for these meetings">
          {#each draft.skippedSeries as uid (uid)}
            <li>
              <span class="set-item">{uid}</span>
              <button
                class="btn btn-sm btn-ghost-danger"
                aria-label="Remove this meeting"
                onclick={() => removeSkipped(uid)}>Remove</button
              >
            </li>
          {/each}
        </ul>
      </SettingsSection>
    {/if}

    {#if isMock}
      <SettingsSection
        title="Simulate (dev only)"
        note="Stands in for what the native shell would send, to try the pill and offer banner."
      >
        <div class="set-pad set-buttons">
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerOffer(false)}>
            Trigger an offer
          </button>
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerOffer(true)}>
            Trigger an automatic recording
          </button>
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerMicOffer(false)}>
            Microphone offer
          </button>
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerMicOffer(true)}>
            Microphone offer during a meeting
          </button>
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerStillOn()}>
            Trigger “still on the call?”
          </button>
          <button class="btn btn-outline" onclick={() => void meetings.mockTriggerSystemSilent()}>
            Simulate a silent call
          </button>
        </div>
      </SettingsSection>
    {/if}
  {:else}
    <SettingsSection title="Voices">
      <SwitchRow
        label="Match voices to names"
        hint="Voiceprints are biometric data. They stay in your vault and are never sent anywhere."
        info="Matches voices to the people invited. If there’s no match, Jatayu asks you once."
        checked={draft.voiceprints}
        onchange={(on: boolean) => draft && (draft.voiceprints = on)}
      />
      {#if draft.voiceprints}
        {#if meetings.canRecord}
          <ActionRow
            label="Your voice"
            button={enrolling ? 'Recording…' : 'Record my voice (20 s)'}
            busy={enrolling}
            onclick={enrol}
          />
          {#if enrolNotice}<p class="set-pad" role="status">{enrolNotice}</p>{/if}
        {:else}
          <p class="set-pad">Record your voice in Jatayu on a computer.</p>
        {/if}

        {#if meetings.voiceprints.length > 0}
          <ul class="set-list" aria-label="Voices">
            {#each meetings.voiceprints as v (v.id)}
              <li>
                <span class="set-item">
                  {v.name}{v.isOwner ? ' (you)' : ''}
                  <small class="voice-when">
                    {plural(v.samples, 'sample')} · updated {relativeTime(v.updatedAt)}
                  </small>
                </span>
                <button
                  class="btn btn-sm btn-ghost-danger"
                  aria-label="Delete {v.name}"
                  onclick={() => (pendingVoiceDelete = v)}>Delete</button
                >
              </li>
            {/each}
          </ul>
        {/if}
        <ActionRow
          label="All voices"
          hint="Learned voices, and those kept in past meetings."
          button="Delete all voices"
          danger
          onclick={() => (confirmingDeleteAll = true)}
        />
      {/if}
    </SettingsSection>
  {/if}

  <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
{/if}

{#if pendingVoiceDelete}
  <ConfirmDialog
    title="Delete this voice?"
    detail={`“${pendingVoiceDelete.name}” won’t be recognized again, and the voice is removed from past meetings. Names stay. Backups made before still hold them.`}
    confirmLabel="Delete voice"
    onconfirm={deleteVoiceprint}
    oncancel={() => (pendingVoiceDelete = null)}
  />
{/if}

{#if confirmingDeleteAll}
  <ConfirmDialog
    title="Delete all voices?"
    detail="All learned voices are deleted, with those kept in past meetings. Names you gave stay. New calls show “Unknown 1” and so on until you name them. Backups made before still hold them."
    confirmLabel="Delete all voices"
    onconfirm={() => void deleteAllVoiceprints()}
    oncancel={() => (confirmingDeleteAll = false)}
  />
{/if}

{#if offeringForget}
  <ConfirmDialog
    title="Also forget the voices in past meetings?"
    detail="Deletes every learned voice and those kept in past meetings. Names you gave stay. Backups made before still hold them."
    confirmLabel="Forget voices"
    onconfirm={() => void deleteAllVoiceprints()}
    oncancel={() => (offeringForget = false)}
  />
{/if}

<style>
  .voice-when {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
