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
  import { calendar } from '../../../lib/calendar/calendar.svelte'
  import { plural, relativeTime } from '../../../lib/format'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import { describeSpeech } from '../../../lib/meetings/meetings-format'
  import { eloquenceProblem, sameModel } from '../../../lib/meetings/speaking-format'
  import { purpose } from '../../../lib/goals/purpose.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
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
  void meetings.loadVoiceprints()
  void calendar.start()
  void purpose.load()

  let draft = $state<MeetingSettings | null>(null)
  let notice = $state<string | null>(null)
  let problem = $state<string | null>(null)
  let saving = $state(false)
  const tabs = settingsParts('meetings')
  let sub = $state('general')
  takesPart(
    tabs.map((p) => p.id),
    (id) => (sub = id),
  )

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
      await meetings.save({ ...$state.snapshot(draft), vocabulary: stored })
      draft = structuredClone($state.snapshot(meetings.view!.settings))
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
  const speechLine = $derived(describeSpeech(meetings.view?.speech))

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
    if (v) await meetings.deleteVoiceprint(v.id)
  }

  async function deleteAllVoiceprints() {
    confirmingDeleteAll = false
    await meetings.deleteAllVoiceprints()
  }
</script>

{#if !draft}
  <Loading centred />
{:else}
  <SubTabs {tabs} bind:value={sub} label="Meetings" />

  {#if sub === 'general'}
    <SettingsSection title="Meeting notes">
      <SwitchRow
        label="Take meeting notes"
        hint={meetings.view?.usable
          ? 'Offers to take notes when a meeting starts, and writes a note from the call.'
          : (meetings.view?.problem ?? 'Choose a speech model under Models first.')}
        checked={draft.enabled}
        disabled={!meetings.view?.usable && !draft.enabled}
        onchange={(on: boolean) => draft && (draft.enabled = on)}
      />
      <LinkRow
        label="Speech model"
        hint="Shared with anything else that turns speech into text."
        value={speechLine}
        tab="models"
        part="speech"
      />
      <p class="set-pad">
        {#if !meetings.view?.speech}
          Nothing is recorded until a speech model is chosen, so no audio goes anywhere yet.
        {:else if meetings.view?.remote}
          Audio is sent to the speech model's provider while a call records, and deleted once the
          note is written. The transcript stays: text, timings and speakers.
        {:else}
          Audio never leaves this computer, and is deleted once the note is written. The transcript
          stays: text, timings and speakers.
        {/if}
      </p>
    </SettingsSection>

    <SettingsSection title="Template">
      <ChoiceRow
        label="Write notes from"
        value={draft.defaultTemplate ?? null}
        options={meetingTemplates.length === 0
          ? [{ value: null, label: 'The built-in meeting notes' }]
          : meetingTemplates.map((t) => ({ value: t.id, label: t.name }))}
        onchange={(id: string | null) => draft && (draft.defaultTemplate = id)}
      />
      <LinkRow
        label="Edit templates"
        hint="Headings are kept. The text under each tells the model what to write there."
        tab="templates"
      />
    </SettingsSection>

    <SettingsSection title="Before a meeting">
      <SwitchRow
        label="Prepare a brief before each meeting with other people"
        hint="Uses your mail and notes. Written by the medium model; without one, facts only."
        info="The agenda, who is coming and who they are, what you have on them and meant to raise. It shows on the corner card as the meeting starts, and on the event in Calendar."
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
          label="Look up organisations on the web"
          hint="Sends only the organisation's name, when nothing here mentions it."
          info="One web search for a guest from such an organisation. Never anybody's name, and nothing from your mail, notes or the invite."
          checked={draft.brief.web}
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
          ? 'Meeting notes are never offered, for a calendar meeting or a call.'
          : draft.offer === 'ask'
            ? 'Offers about a minute before a meeting with others. Nothing records until you say.'
            : 'Records every calendar meeting with other people, on these calendars, unasked.'}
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
          hint="A corner card offers to join and record. Joined another way, it starts in 15 s."
          info="Recording starts after 15 seconds unless you cancel."
          checked={draft.autoRecord}
          onchange={(on: boolean) => draft && (draft.autoRecord = on)}
        />
      {/if}
      {#if draft.offer !== 'off'}
        <SwitchRow
          child
          label="Also offer when another app starts using the microphone"
          hint="Catches calls not on your calendar, like Zoom in a browser. Linux only for now."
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
        note="Nothing ticked means every calendar."
        info="Ticking any narrows it to those, and to any area whose calendars are not individually ticked."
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
                aria-label="Remove {uid}"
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
            Trigger "still on the call?"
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
        hint="Biometric data, kept only in this vault and never sent anywhere."
        info="Off by default. On, a voice is matched against the event's attendees, and asked about once when no match can be made."
        checked={draft.voiceprints}
        onchange={(on: boolean) => draft && (draft.voiceprints = on)}
      />
      {#if draft.voiceprints}
        <ActionRow
          label="Your voice"
          button={enrolling ? 'Recording…' : 'Record my voice (20s)'}
          busy={enrolling}
          onclick={enrol}
        />
        {#if enrolNotice}<p class="set-pad" role="status">{enrolNotice}</p>{/if}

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
          <ActionRow
            label="Every voice learned"
            button="Delete all voices"
            danger
            onclick={() => (confirmingDeleteAll = true)}
          />
        {/if}
      {/if}
    </SettingsSection>
  {/if}

  <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
{/if}

{#if pendingVoiceDelete}
  <ConfirmDialog
    title="Delete this voice?"
    detail={`"${pendingVoiceDelete.name}" will no longer be recognised in a call. Nothing already written is changed.`}
    confirmLabel="Delete voice"
    onconfirm={deleteVoiceprint}
    oncancel={() => (pendingVoiceDelete = null)}
  />
{/if}

{#if confirmingDeleteAll}
  <ConfirmDialog
    title="Delete all voices?"
    detail="Every voice this vault has learned is removed. Future calls will show 'Unknown 1', 'Unknown 2' and so on until they are named again."
    confirmLabel="Delete all voices"
    onconfirm={() => void deleteAllVoiceprints()}
    oncancel={() => (confirmingDeleteAll = false)}
  />
{/if}

<style>
  .voice-when {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>
