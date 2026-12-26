<script lang="ts">
  // Settings → Keeping in touch.
  //
  // How often each circle wants a catch-up, how many people a week to be
  // reminded of, how far ahead of a birthday or a festival, and whether the
  // journal is read for who you talked to. People themselves are cards on the
  // Contacts shelf; this is the rules, and the way to say who of all those
  // matters. A phone's contacts are brought in from Settings → Accounts. Each
  // is saved as it is changed. See docs/plans/keep-in-touch.md.

  import { onDestroy } from 'svelte'
  import { api } from '../../../lib/api'
  import { friendlyDate, plural } from '../../../lib/format'
  import { isContactShelf, unchosen } from '../../../lib/library/keepintouch'
  import { app, handle } from '../../../lib/state.svelte'
  import PeoplePicker from '../../library/PeoplePicker.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ActionRow from '../ActionRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import type { KeepInTouchSettings, KeepInTouchStatus, PassReport } from '../../../lib/types'

  let status = $state<KeepInTouchStatus | null>(null)
  let draft = $state<KeepInTouchSettings | null>(null)
  let running = $state(false)
  let notice = $state<string | null>(null)
  let failed = $state(false)
  /** A change that was not kept, said at the top, where the rows are. */
  let saveProblem = $state<string | null>(null)

  async function load() {
    try {
      // The answer itself, not `status`, which is a proxy by now and cannot be
      // cloned.
      const fresh = await api.keepInTouch()
      status = fresh
      // Not over a change made while this was on its way.
      if (pending === 0) draft = structuredClone(fresh.settings)
    } catch (e) {
      await handle(e)
    }
  }
  void load()

  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  function say(message: string, error = false) {
    notice = message
    failed = error
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 6000)
  }
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
  })

  /** How many changes are still to be saved. */
  let pending = $state(0)
  let queue: Promise<void> = Promise.resolve()

  /** Save one change. One at a time, so that quick clicks cannot cross, and
   *  read back after the last so what is drawn is what was kept. */
  function change(apply: (settings: KeepInTouchSettings) => void): Promise<void> {
    if (!draft) return queue
    apply(draft)
    const sent = $state.snapshot(draft)
    pending += 1
    saveProblem = null
    queue = queue.then(async () => {
      try {
        await api.saveKeepInTouch(sent)
      } catch (e) {
        saveProblem = e instanceof Error ? e.message : String(e)
      }
      pending -= 1
      if (pending === 0) await load()
    })
    return queue
  }

  async function runNow() {
    running = true
    try {
      const report = await api.runKeepInTouch()
      await load()
      say(describe(report), !!report.journalProblem)
    } catch (e) {
      say(e instanceof Error ? e.message : String(e), true)
    } finally {
      running = false
    }
  }

  // ── Who matters ─────────────────────────────────────────────────────
  let toChoose = $state(0)
  let picking = $state(false)

  async function countUnchosen() {
    if (!app.supportsLibrary) return
    try {
      const shelf = (await api.kinds()).find(isContactShelf)
      toChoose = shelf ? unchosen(await api.items({ kindId: shelf.id, limit: null })).length : 0
    } catch (e) {
      await handle(e)
    }
  }
  void countUnchosen()

  /** What a pass did, in a sentence. */
  function describe(r: PassReport): string {
    const parts = [
      r.entriesRead > 0 && `read ${plural(r.entriesRead, 'entry', 'entries')}`,
      r.logged > 0 && `logged ${plural(r.logged, 'catch-up')}`,
      r.asked > 0 && `asked about ${plural(r.asked, 'name')}`,
      r.suggested > 0 && `suggested ${plural(r.suggested, 'person', 'people')}`,
      r.occasions > 0 && `suggested ${plural(r.occasions, 'occasion')}`,
    ].filter(Boolean)
    const did = parts.length > 0 ? parts.join(', ') : 'nothing new to do'
    const said = did.charAt(0).toUpperCase() + did.slice(1) + '.'
    return r.journalProblem ? `${said} The journal wasn’t read: ${r.journalProblem}.` : said
  }
</script>

{#if !draft || !status}
  <Loading centred />
{:else}
  {#if saveProblem}
    <p class="set-problem set-notice" role="alert">{saveProblem}</p>
  {/if}

  <SettingsSection title="Catch-ups">
    <SwitchRow
      label="Keep in touch"
      hint="Suggests a task when you haven’t caught up, and reminds you of birthdays."
      info="Tracks who you’ve talked to. People come from your Library’s Contacts shelf."
      checked={draft.enabled}
      onchange={(on: boolean) => change((s) => (s.enabled = on))}
    />
    {#if toChoose > 0}
      <ActionRow
        label="Choose who to keep in touch with"
        hint="{plural(toChoose, 'person', 'people')} in Contacts without a circle."
        button="Choose…"
        onclick={() => (picking = true)}
      />
    {/if}
  </SettingsSection>

  <SettingsSection
    title="How often"
    note="Give a contact a circle, like Inner circle, or a number of days on their card."
    info="A circle says how close someone is. Jatayu suggests catching up once that many days have passed."
  >
    {#each draft.circles as circle, i (i)}
      <NumberRow
        label="{circle.name}, every"
        unit="days"
        min={1}
        max={3650}
        value={circle.everyDays}
        onchange={(days: number | null) =>
          change((s) => {
            const c = s.circles[i]
            if (c && days !== null) c.everyDays = days
          })}
      />
    {/each}
  </SettingsSection>

  <SettingsSection
    title="Reminders"
    info="Suggestions expire after a week. For festivals, add a holiday calendar and note on each contact what they celebrate."
  >
    <NumberRow
      label="People suggested a week, at most"
      min={0}
      max={50}
      value={draft.perWeek}
      onchange={(n: number | null) => n !== null && change((s) => (s.perWeek = n))}
    />
    <NumberRow
      label="Remind me this many days before"
      min={0}
      max={6}
      value={draft.leadDays}
      onchange={(n: number | null) => n !== null && change((s) => (s.leadDays = n))}
    />
  </SettingsSection>

  <SettingsSection title="Your journal">
    <SwitchRow
      label="Read the journal for who you talked to"
      hint="New entries are sent to your AI provider once a night."
      info="Needs Assistant on. Jatayu asks about unclear or new names. Mail you send and small meetings count too, without AI."
      checked={draft.readJournal}
      onchange={(on: boolean) => change((s) => (s.readJournal = on))}
    />
  </SettingsSection>

  <SettingsSection title="Last check">
    {#if status.lastRun || status.lastReport}
      <p class="set-pad">
        {#if status.lastRun}{friendlyDate(status.lastRun)}:{/if}
        {status.lastReport ? describe(status.lastReport) : ''}
      </p>
    {/if}
    <ActionRow
      label="Check today and the last two weeks"
      hint="Runs now instead of tonight."
      button={running ? 'Checking…' : 'Check now'}
      busy={running}
      disabled={!status.settings.enabled || pending > 0 || !app.supportsLibrary}
      onclick={runNow}
    />
    {#if notice}<p class="set-pad" class:set-problem={failed} role="status">{notice}</p>{/if}
  </SettingsSection>
{/if}

{#if picking}
  <PeoplePicker
    onclose={() => {
      picking = false
      void countUnchosen()
    }}
  />
{/if}
