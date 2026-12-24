<script lang="ts">
  // Settings → Notifications: what reaches the person, where, and when it
  // stays quiet, from every source, through one router. See
  // `docs/plans/notices.md`. What it said, and what is waiting on an answer,
  // is Activity's.
  //
  // Four tabs: reminders (tasks and calendar events), the sources and what
  // was asked of them, the quiet times, and the devices. Everything is saved
  // as it is changed. The reminders and the quiet hours are fields of the
  // assistant's record, so each is put on what is stored when it changes.

  import { onMount } from 'svelte'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { mobileShell } from '../../../lib/api'
  import { badge } from '../../../lib/shell/badge.svelte'
  import { notices } from '../../../lib/notices/notices.svelte'
  import { dockWord, userAgentAndroid } from '../../../lib/platform'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { settingsPartShown } from '../../../lib/settings/settings-shown'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app } from '../../../lib/state.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import type {
    BadgeSources,
    EventReminders,
    QuietHours,
    ReminderSettings,
    ReminderTo,
  } from '../../../lib/types'
  import Loading from '../../ui/Loading.svelte'
  import NoticesPhones from '../parts/NoticesPhones.svelte'
  import NoticesPrefs from '../parts/NoticesPrefs.svelte'
  import NoticesStanding from '../parts/NoticesStanding.svelte'
  import PanelSettingsSection from '../parts/PanelSettingsSection.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  if (agent.supported) void agent.load()
  const settings = $derived(agent.settings)

  /** The phone holds this vault itself, so what runs while the app is closed
   *  is a question of the phone, not of a computer left on. */
  const phoneVault = $derived(mobileShell && !!app.boot?.local)

  // Without the assistant there is no router to set, only this computer's
  // panel and icon.
  const tabs = $derived(settingsParts('notices').filter((p) => settingsPartShown('notices', p.id)))
  let picked = $state('reminders')
  takesPart(
    settingsParts('notices').map((p) => p.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  // Read now, and kept current while this page is on screen.
  onMount(() => {
    if (agent.supported) return notices.use()
  })

  // ── Reminders ──────────────────────────────────────────────────────────

  /** What the service assumes while a vault has never said: see `ReminderSettings`. */
  const DEFAULT_REMINDERS: ReminderSettings = { yours: 'desktop', assistants: 'phone' }
  /** Likewise, for calendar events: see `EventReminders`. */
  const DEFAULT_EVENT_REMINDERS: EventReminders = { own: true, minutes: 10 }
  /** `null` is never. */
  const EVENT_MINUTES: { value: number | null; label: string }[] = [
    { value: null, label: 'Never' },
    { value: 0, label: 'As they start' },
    { value: 5, label: '5 minutes before' },
    { value: 10, label: '10 minutes before' },
    { value: 15, label: '15 minutes before' },
    { value: 30, label: '30 minutes before' },
    { value: 60, label: '1 hour before' },
  ]
  const eventReminders = $derived(settings?.reminders?.events ?? DEFAULT_EVENT_REMINDERS)
  /** The choices, and the saved one if it is not among them -- set elsewhere. */
  const eventMinuteChoices = $derived.by(() => {
    const saved = eventReminders.minutes
    return EVENT_MINUTES.some((c) => c.value === saved)
      ? EVENT_MINUTES
      : [...EVENT_MINUTES, { value: saved, label: `${saved} minutes before` }]
  })
  const REMINDER_TO: { value: ReminderTo; label: string }[] = [
    { value: 'desktop', label: 'This computer' },
    { value: 'phone', label: 'Your phone' },
    { value: 'both', label: 'Both' },
  ]

  /** One field of the reminders, on what is stored at this moment. */
  function remind(change: Partial<ReminderSettings>) {
    return agent.change({
      reminders: { ...(agent.settings?.reminders ?? DEFAULT_REMINDERS), ...change },
    })
  }
  function remindEvents(change: Partial<EventReminders>) {
    const now = agent.settings?.reminders?.events ?? DEFAULT_EVENT_REMINDERS
    return remind({ events: { ...now, ...change } })
  }

  // ── Quiet hours ────────────────────────────────────────────────────────
  //
  // The person's night. What the assistant has to say on its own -- a watch
  // that saw its build finish, a project that reached a milestone -- is not
  // said aloud in a voice session; it still goes to the chat and the thread
  // at once, and is said once the hours are over if the session is still
  // open. While it is proactive it also never calls in these hours, and
  // sends nothing of its own unless the person was up in the last twenty
  // minutes. Unset, the service treats ten at night to seven as the night
  // for that.

  /** What the service assumes while a vault has never said: off, ten at night to seven. */
  const DEFAULT_QUIET_HOURS: QuietHours = { enabled: false, start: '22:00', end: '07:00' }
  const quiet = $derived(settings?.quietHours ?? DEFAULT_QUIET_HOURS)

  function setQuiet(change: Partial<QuietHours>) {
    return agent.change({
      quietHours: { ...(agent.settings?.quietHours ?? DEFAULT_QUIET_HOURS), ...change },
    })
  }
  /**
   * A time field cleared is `''`, which the service refuses as a time. Keep
   * what was there and put it back in the box, rather than save a hole.
   */
  function setQuietTime(field: 'start' | 'end', input: HTMLInputElement) {
    if (input.value)
      void setQuiet(field === 'start' ? { start: input.value } : { end: input.value })
    else input.value = quiet[field]
  }

  // ── Icon badge ─────────────────────────────────────────────────────────

  // The badge is drawn on the application's icon, so the setting has to say
  // where that is.
  const iconPlace = mobileShell ? 'Home Screen' : dockWord

  const BADGE_TASKS: { label: string; value: BadgeSources['tasks'] }[] = [
    { label: 'No tasks', value: 'off' },
    { label: 'Due today', value: 'due' },
    { label: 'All open', value: 'open' },
  ]
  const TASKS_HINT: Record<BadgeSources['tasks'], string | null> = {
    off: null,
    due: 'Open tasks due today or overdue, the number beside Today in Todo.',
    open: 'Every task not yet done, the number beside All tasks in Todo.',
  }
</script>

{#if phoneVault}
  <div class="set-card phone-note">
    <SettingRow
      label="While Jatayu is closed"
      hint={userAgentAndroid
        ? 'Reminders still arrive. Swipe Jatayu away and nothing runs until you open it.'
        : 'Reminders still arrive. Anything urgent waits until you open the app.'}
      info="The phone wakes Jatayu now and then to check your mail and run your routines, when the system allows it. Anything that has to happen right away waits until you open the app."
    />
  </div>
{/if}

{#if tabs.length > 1}
  <SubTabs
    {tabs}
    bind:value={() => sub, (v: string) => (picked = v)}
    label="Notifications sections"
  />
{/if}

{#if sub === 'reminders'}
  {#if !settings}
    <Loading />
  {:else}
    <SettingsSection
      title="Tasks"
      note="If your phone can’t be reached, the reminder comes to this computer."
      info="Your phone is the Jatayu app on it, once its notifications are on (Devices). A task you hand to the assistant is done by it when its time comes, and what it did is sent to you."
    >
      <ChoiceRow
        label="Your tasks' reminders"
        value={settings.reminders?.yours ?? 'desktop'}
        options={REMINDER_TO}
        onchange={(yours: ReminderTo) => remind({ yours })}
      />
      <ChoiceRow
        label="Time-sensitive tasks"
        info="Reminded at a week, three days, the day before, the morning of and two hours before, then every morning until it is done."
        value={settings.reminders?.timeSensitive ?? 'both'}
        options={REMINDER_TO}
        onchange={(timeSensitive: ReminderTo) => remind({ timeSensitive })}
      />
      <ChoiceRow
        label="What the assistant's tasks come back with"
        value={settings.reminders?.assistants ?? 'phone'}
        options={REMINDER_TO}
        onchange={(assistants: ReminderTo) => remind({ assistants })}
      />
    </SettingsSection>
    <SettingsSection title="Calendar">
      <ChoiceRow
        label="Calendar events"
        value={eventReminders.minutes}
        options={eventMinuteChoices}
        onchange={(minutes: number | null) => remindEvents({ minutes })}
      />
      <SwitchRow
        label="Use each event's own alerts"
        hint="All-day events are only announced at their own."
        info="An event whose calendar gives it alerts (Google's notifications, Outlook's reminder, Apple's alerts) is announced at those. Every other timed event is announced at the time chosen above."
        checked={eventReminders.own}
        onchange={(own: boolean) => remindEvents({ own })}
      />
    </SettingsSection>
  {/if}
{:else if sub === 'sources'}
  {#if !notices.settings}
    <Loading />
  {:else}
    <NoticesPrefs part="sources" />
    <NoticesStanding />
    <NoticesPrefs part="email" />
  {/if}
{:else if sub === 'quiet'}
  {#if !notices.settings || !settings}
    <Loading />
  {:else}
    <NoticesPrefs part="away" />
    <SettingsSection title="Quiet hours">
      <SwitchRow
        label="Keep updates quiet at night"
        hint="No spoken updates and no calls. Updates still reach your phone."
        info="The assistant also sends nothing of its own unless you were up in the last twenty minutes. Left off, it still treats 22:00 to 07:00 as your night when it would reach you."
        checked={quiet.enabled}
        onchange={(enabled: boolean) => setQuiet({ enabled })}
      />
      {#if quiet.enabled}
        <SettingRow label="From" for="quiet-start" child>
          <input
            id="quiet-start"
            class="field"
            type="time"
            value={quiet.start}
            onchange={(e) => setQuietTime('start', e.currentTarget)}
          />
        </SettingRow>
        <SettingRow label="To" for="quiet-end" child>
          <input
            id="quiet-end"
            class="field"
            type="time"
            value={quiet.end}
            onchange={(e) => setQuietTime('end', e.currentTarget)}
          />
        </SettingRow>
      {/if}
    </SettingsSection>
    <NoticesPrefs part="limit" />
  {/if}
{:else}
  {#if agent.supported}<NoticesPhones />{/if}
  <PanelSettingsSection />
  {#if badge.supported}
    <SettingsSection
      title="Icon badge"
      note="A number on Jatayu's icon in the {iconPlace}. Nothing shows while the vault is locked."
      info="It adds up whatever you choose here."
    >
      {#if app.canShow('todo')}
        <ChoiceRow
          label="Tasks to count on the icon"
          hint={TASKS_HINT[badge.sources.tasks]}
          value={badge.sources.tasks}
          options={BADGE_TASKS}
          onchange={(tasks: BadgeSources['tasks']) => badge.set({ tasks })}
        />
      {/if}
      {#if app.canShow('mail')}
        <SwitchRow
          label="Unread mail"
          hint="Unread in every account's inbox, leaving out snoozed ones."
          checked={badge.sources.mail}
          onchange={(mail: boolean) => badge.set({ mail })}
        />
      {/if}
      <SwitchRow
        label="Waiting in the assistant"
        hint="Runs and proposals you have not looked at yet."
        info="The number on the assistant's button."
        checked={badge.sources.assistant}
        onchange={(assistant: boolean) => badge.set({ assistant })}
      />
    </SettingsSection>
  {/if}
{/if}

<style>
  .phone-note {
    margin-bottom: var(--sp-6);
  }
</style>
