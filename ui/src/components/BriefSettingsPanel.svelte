<script lang="ts">
  // Settings → Briefs: the morning brief, the evening one, the weekly one on
  // Sunday mornings, and the daily podcast.
  //
  // A brief is a routine the application owns (`RoutineKind::Brief`), so
  // most of what is set here is an ordinary routine field -- its time and
  // days, where it goes, which model writes it, the person's own paragraph
  // -- and two are the brief's own: which sections it covers, in what order,
  // and how long it is. All of it is one draft, saved with `briefs.save`.
  // The switch is not part of the draft: `set_brief` makes the routine the
  // first time it is switched on and only ever moves `enabled` after that,
  // and it applies the moment it is flipped, as a switch does.
  //
  // One tab per brief rather than three forms stacked, so each ends on a
  // Save of its own pinned at the foot of the pane (`SaveBar`), and a half-edited evening
  // brief is never saved along with the morning one. Edits are kept per
  // brief, so moving between the tabs loses nothing. A brief never asks
  // anything while it is written (it is a read-only turn), so the routine
  // editor's "ask me there" is not offered, and `ask` is always sent off.
  //
  // The daily podcast is the one brief that is not made from the day's facts
  // but from the Feed: it has no sections, and in their place says which
  // sources it covers and about how long it runs (`BriefSpec.podcast`). The
  // narrator is the spec's own and is carried through a save as it is. See
  // `docs/plans/briefs.md` and `docs/plans/podcasts.md`.

  import { untrack } from 'svelte'
  import { agent } from '../lib/agent.svelte'
  import { api } from '../lib/api'
  import {
    briefSpec,
    clampMinutes,
    KIND_INFO,
    LENGTH_INFO,
    moveSection,
    PODCAST_MINUTES,
    podcastChoices,
    podcastOf,
    SECTION_INFO,
    sectionsFor,
    sectionTitle,
    sourceKindLabel,
    toggleSection,
    toggleSource,
    withSpec,
  } from '../lib/brief'
  import { briefs } from '../lib/brief.svelte'
  import { feed } from '../lib/feed.svelte'
  import { plural, relativeTime } from '../lib/format'
  import type { IconName } from '../lib/icons'
  import { models } from '../lib/models.svelte'
  import { overview } from '../lib/overview.svelte'
  import { phoneDelivery } from '../lib/phone-notify-text'
  import { panels } from '../lib/panels.svelte'
  import { app } from '../lib/state.svelte'
  import { BRIEF_KINDS, BRIEF_LENGTHS } from '../lib/types'
  import type {
    Account,
    BriefKind,
    BriefLength,
    BriefSection,
    BriefSpec,
    ModelTier,
    NewsSource,
    NewsSourceId,
    PodcastBrief,
    PushPhone,
    Routine,
    RoutineInfo,
    Weekday,
  } from '../lib/types'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'
  import SubTabs from './SubTabs.svelte'
  import ActionRow from './settings/ActionRow.svelte'
  import Advanced from './settings/Advanced.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import FactRow from './settings/FactRow.svelte'
  import LinkRow from './settings/LinkRow.svelte'
  import NumberRow from './settings/NumberRow.svelte'
  import PickRow from './settings/PickRow.svelte'
  import SaveBar from './settings/SaveBar.svelte'
  import SettingRow from './settings/SettingRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'
  import TextRow from './settings/TextRow.svelte'

  void briefs.start()
  // What the model and the steps are measured against, as in the routine
  // editor: the models as Settings → Models has them, and the assistant's
  // own ceiling.
  void agent.loadSettings()
  void models.load()
  // What the daily podcast is made from is chosen among the Feed's sources.
  if (feed.sources.length === 0) void feed.refreshSources()

  // ── Where a brief can go ─────────────────────────────────────────────

  let mailAccounts = $state<Account[]>([])
  let phones = $state<PushPhone[]>([])

  /** The mail accounts and phones a brief could be sent to -- the same reads
   *  the routine editor makes when it opens. */
  async function destinations() {
    try {
      mailAccounts = (await api.accounts()).filter((a) => a.services.mail)
    } catch {
      mailAccounts = []
    }
    try {
      phones = (await api.listPushPhones()).phones
    } catch {
      phones = []
    }
  }
  void destinations()

  // ── Which brief, and its draft ───────────────────────────────────────

  const TABS = BRIEF_KINDS.map((k) => ({ id: k, label: KIND_INFO[k].name }))
  let kind = $state<BriefKind>('morning')

  /** The routine behind the brief on screen, as the store last read it. */
  const routine = $derived(briefs.routineOf(kind))
  const on = $derived(routine?.enabled === true)

  /**
   * Each brief's routine as it is being edited, and what it was when the
   * edit began. A reload -- the switch, a save, a routine changed somewhere
   * else -- replaces a draft nobody has touched and leaves one somebody has.
   */
  let drafts = $state<Partial<Record<BriefKind, Routine>>>({})
  let kept = $state<Partial<Record<BriefKind, string>>>({})

  /** A routine as this page edits it: `when` and `nextDue` dropped, since
   *  the service works them out from the trigger, and `ask` held off. */
  function editable(r: RoutineInfo): Routine {
    const { when: _when, nextDue: _next, ...rest } = $state.snapshot(r)
    return { ...rest, delivery: { call: false, ...rest.delivery, ask: false } }
  }

  function adopt(k: BriefKind, r: RoutineInfo | undefined, force = false) {
    if (!r) return
    const draft = drafts[k]
    const touched = !!draft && draft.id === r.id && JSON.stringify(draft) !== kept[k]
    if (touched && !force) return
    const fresh = editable(r)
    drafts[k] = fresh
    kept[k] = JSON.stringify(fresh)
  }

  $effect(() => {
    for (const k of BRIEF_KINDS) {
      const r = briefs.routineOf(k)
      untrack(() => adopt(k, r))
    }
  })

  const draft = $derived(drafts[kind])
  const spec = $derived(draft ? briefSpec(draft) : null)
  const dirty = $derived(!!draft && JSON.stringify(draft) !== kept[kind])

  function setSpec(next: BriefSpec) {
    if (draft) draft.kind = { type: 'brief', ...next }
  }

  function setSections(sections: BriefSection[]) {
    if (spec) setSpec({ ...spec, sections })
  }

  /** Every section this brief may cover: those it covers, in their order,
   *  then the rest in the catalogue's. */
  const rows = $derived(
    spec ? [...spec.sections, ...sectionsFor(kind).filter((s) => !spec.sections.includes(s))] : [],
  )

  // ── What the podcast covers ──────────────────────────────────────────

  const podcast = $derived(spec && kind === 'podcast' ? podcastOf(spec) : null)

  function setPodcast(next: PodcastBrief) {
    if (spec) setSpec({ ...spec, podcast: next })
  }

  /** The Feed's sources to choose from: podcasts first, then newsletters and feeds. */
  const choices = $derived(podcastChoices(feed.sources))

  /** The list to pick from is showing: some are picked, or it was asked for
   *  and none is yet. */
  let choosing = $state(false)
  const picking = $derived(choosing || (podcast?.sources.length ?? 0) > 0)

  /** How many of those picked are still followed. */
  const pickedCount = $derived(
    podcast ? choices.filter((c) => podcast.sources.includes(c.source.id)).length : 0,
  )

  function coverEverything() {
    choosing = false
    if (podcast) setPodcast({ ...podcast, sources: [] })
  }

  function setSource(id: NewsSourceId, picked: boolean) {
    if (podcast) setPodcast({ ...podcast, sources: toggleSource(podcast.sources, id, picked) })
  }

  function setMinutes(minutes: number) {
    if (podcast) setPodcast({ ...podcast, minutes: clampMinutes(minutes) })
  }

  /** What a source is, and that it is paused: "Podcast · paused". */
  function describe(source: NewsSource): string {
    return source.paused ? `${sourceKindLabel(source)} · paused` : sourceKindLabel(source)
  }

  /** What a source's mark is: its kind's. */
  function sourceIcon(source: Pick<NewsSource, 'kind' | 'podcast' | 'notPodcast'>): IconName {
    if (source.podcast && !source.notPodcast) return 'podcast'
    return source.kind.type === 'mail' || source.kind.type === 'newsletters' ? 'mail' : 'rss'
  }

  // ── When ─────────────────────────────────────────────────────────────

  const DAYS: { value: Weekday; label: string; name: string }[] = [
    { value: 'mon', label: 'M', name: 'Monday' },
    { value: 'tue', label: 'T', name: 'Tuesday' },
    { value: 'wed', label: 'W', name: 'Wednesday' },
    { value: 'thu', label: 'T', name: 'Thursday' },
    { value: 'fri', label: 'F', name: 'Friday' },
    { value: 'sat', label: 'S', name: 'Saturday' },
    { value: 'sun', label: 'S', name: 'Sunday' },
  ]

  const schedule = $derived(draft?.trigger.type === 'schedule' ? draft.trigger : null)

  function setTime(at: string) {
    if (draft && draft.trigger.type === 'schedule') draft.trigger = { ...draft.trigger, at }
  }

  function toggleDay(day: Weekday) {
    if (!draft || draft.trigger.type !== 'schedule') return
    const days = draft.trigger.days.includes(day)
      ? draft.trigger.days.filter((d) => d !== day)
      : [...draft.trigger.days, day]
    draft.trigger = { ...draft.trigger, days }
  }

  /** Whether `day` may be let go of. No day means every day, which for the
   *  weekly brief would be a weekly brief every morning, so its last day
   *  stays. */
  function canDrop(day: Weekday): boolean {
    if (kind !== 'weekly' || !schedule?.days.includes(day)) return true
    return schedule.days.length > 1
  }

  // ── Length ───────────────────────────────────────────────────────────

  /** "about 3½ min", for a length's place on the switch. */
  function aboutMinutes(minutes: number): string {
    const whole = Math.floor(minutes)
    const half = minutes - whole >= 0.5
    return `${whole > 0 ? whole : ''}${half ? '½' : ''} min`
  }

  // ── Where it goes ────────────────────────────────────────────────────

  const sendingAccount = $derived(
    mailAccounts.find((a) => a.id === draft?.delivery?.email) ?? mailAccounts[0],
  )

  /** Send it to the phone, or stop. Calling goes with it. */
  function setPhone(sent: boolean) {
    if (!draft) return
    const delivery = (draft.delivery ??= { ask: false, call: false })
    delivery.phone = sent
    if (!sent) delivery.call = false
  }

  const phoneChoice = $derived(phoneDelivery(phones, !!draft?.delivery?.phone))

  function setEmail(sent: boolean) {
    if (!draft) return
    const delivery = (draft.delivery ??= { ask: false, call: false })
    delivery.email = sent ? (mailAccounts[0]?.id ?? null) : null
  }

  // ── How it runs ──────────────────────────────────────────────────────

  const TIERS: ModelTier[] = ['large', 'medium', 'small']
  const TIER_LABELS: Record<ModelTier, string> = {
    large: 'Large',
    medium: 'Medium',
    small: 'Small',
  }

  /** A tier as the model picker lists it: its name and the model it is set
   *  to, or what happens when it is not set up. */
  function tierLabel(tier: ModelTier): string {
    const settings = models.settings
    const config = tier === 'medium' ? settings?.medium : settings?.[tier]
    const model = config?.model.trim()
    if (model) return `${TIER_LABELS[tier]} — ${model}`
    if (tier === 'large') return 'Large — not set up, runs on Medium'
    if (tier === 'small') return 'Small — not set up'
    return TIER_LABELS[tier]
  }

  const defaultSteps = $derived(agent.settings?.maxSteps ?? 24)

  /** Medium is the default, and is stored as no choice at all. */
  function setModel(tier: ModelTier) {
    if (draft) draft.model = tier === 'medium' ? null : tier
  }

  /** Empty is the assistant's own ceiling. */
  function setSteps(steps: number | null) {
    if (draft) draft.maxSteps = steps
  }

  function setCall(call: boolean) {
    if (draft?.delivery) draft.delivery.call = call
  }

  function setAccount(email: string) {
    if (draft?.delivery) draft.delivery.email = email
  }

  /** What each brief is, in a line. `KIND_INFO`'s own blurbs for the last two
   *  run longer than a row's hint, and the rest of what they say is in the
   *  rows below. */
  const HINTS: Record<BriefKind, string> = {
    morning: 'What matters today, who you’re meeting and what is due.',
    evening: 'A short close to the day, and what tomorrow needs from you.',
    weekly: 'Sunday: today, last week and the week ahead. Replaces that morning’s brief.',
    podcast: 'Your own show each morning, from the podcasts and feeds you choose.',
  }

  // ── Doing things ─────────────────────────────────────────────────────

  let switching = $state(false)
  let saving = $state(false)
  let notice = $state<string | null>(null)
  /** The brief whose Save was refused: the reason is said beside that button,
   *  and every other failure beside the switch it came from. */
  let unsaved = $state<BriefKind | null>(null)

  async function setOn(next: boolean) {
    switching = true
    notice = null
    unsaved = null
    await briefs.setOn(kind, next)
    switching = false
  }

  async function save() {
    const k = kind
    const editing = drafts[k]
    if (!editing) return
    const plain = $state.snapshot(editing)
    const next = briefSpec(plain)
    if (!next) return
    saving = true
    notice = null
    unsaved = null
    // What the scheduler may have written since the draft began -- a run's
    // `lastRunAt` above all, which written back stale would have the brief
    // made a second time -- is read fresh rather than taken from the draft.
    await briefs.refresh()
    const current = briefs.routineOf(k)
    if (!current) {
      saving = false
      return
    }
    const saved = await briefs.save({
      ...withSpec(plain, next),
      // The switch's, not the draft's: flipped since the draft began, the
      // draft's would quietly flip it back.
      enabled: current.enabled,
      lastRunAt: current.lastRunAt,
      delivery: { ...plain.delivery, ask: false },
    })
    saving = false
    if (!saved) {
      unsaved = k
      return
    }
    // The reload inside `save` found this draft touched and left it; it is
    // what was saved now, so it is taken back from what the store holds.
    adopt(k, briefs.routineOf(k), true)
    notice = 'Saved.'
  }

  /** Leave Settings for the Overview, where the Brief panel lives. */
  async function openInOverview() {
    void overview.openBrief()
    panels.closeSettings()
    await app.goTo('overview')
  }

  const making = $derived(briefs.isMaking(kind))

  /** How long a missed brief may still be made, as people say it: "4 hours",
   *  not "240 minutes" -- minutes only when it is not a whole number of hours. */
  function graceText(minutes: number): string {
    return minutes >= 60 && minutes % 60 === 0
      ? plural(minutes / 60, 'hour')
      : plural(minutes, 'minute')
  }
</script>

{#if !briefs.enabled}
  <div class="set-card">
    <p class="set-pad">
      This vault's storage does not keep routines, and a brief is one. A SQLite or Postgres vault
      does.
    </p>
  </div>
{:else}
  <SubTabs
    tabs={TABS}
    bind:value={
      () => kind,
      (k: BriefKind) => {
        kind = k
        notice = null
      }
    }
    label="Briefs"
  />

  {#if !briefs.loaded}
    <Loading centred />
  {:else}
    <div>
      <div class="set-card set-section">
        <SwitchRow
          label={KIND_INFO[kind].name}
          hint={HINTS[kind]}
          info="It holds what helps you act, written from this vault without changing anything. To hear it, press Listen in the Brief panel on the Overview, or say “read me my brief” in voice mode."
          checked={on}
          disabled={switching}
          onchange={setOn}
        />
        {#if on && routine}
          <FactRow
            label="Set for"
            value="{routine.when}{routine.lastRunAt
              ? ` · last made ${relativeTime(routine.lastRunAt)}`
              : ''}"
          />
        {/if}
        <ActionRow
          label="Make one now"
          hint={dirty ? 'Save first.' : 'Written now rather than at its time.'}
          button={making ? 'Making it…' : 'Make one now'}
          busy={making}
          disabled={dirty}
          onclick={() => {
            unsaved = null
            void briefs.makeNow(kind)
          }}
        />
        <LinkRow
          label="Open in Overview"
          hint="Every brief is kept in the Brief panel there."
          onclick={openInOverview}
        />
        {#if briefs.error && !unsaved}
          <p class="set-pad set-problem" role="alert">{briefs.error}</p>
        {/if}
      </div>

      {#if on && draft && spec}
        <SettingsSection
          title="When"
          note="{kind === 'weekly'
            ? 'On its day, it takes the morning brief’s place. '
            : kind === 'podcast'
              ? 'Ready a few minutes after this time. No day chosen means every day. '
              : 'No day chosen means every day. '}Missed by over {graceText(
            draft.graceMinutes,
          )} (asleep or shut), it is skipped."
        >
          {#if schedule}
            <TextRow label="Time" type="time" value={schedule.at} oninput={setTime} />
            <SettingRow label="Days">
              <div class="days" role="group" aria-label="Days">
                {#each DAYS as d (d.value)}
                  {@const picked = schedule.days.includes(d.value)}
                  <button
                    class="day"
                    class:on={picked}
                    title={d.name}
                    aria-label={d.name}
                    aria-pressed={picked}
                    disabled={!canDrop(d.value)}
                    onclick={() => toggleDay(d.value)}
                  >
                    {d.label}
                  </button>
                {/each}
              </div>
            </SettingRow>
          {:else}
            <p class="set-pad">{routine?.when}</p>
          {/if}
        </SettingsSection>

        {#if kind === 'podcast' && podcast}
          <SettingsSection title="What it covers">
            <PickRow
              group="podcast-sources"
              label="Everything I follow"
              hint="Every podcast, newsletter and feed in your Feed that is new since the last."
              picked={!picking}
              onpick={coverEverything}
            />
            <PickRow
              group="podcast-sources"
              label="Only these"
              hint="Pick the shows, newsletters and feeds it is made from."
              picked={picking}
              onpick={() => (choosing = true)}
            />
            {#if picking}
              {#if choices.length === 0}
                <p class="set-pad set-empty">
                  You follow nothing yet. Follow podcasts and feeds in the Feed, and they are listed
                  here.
                </p>
              {:else}
                <ol class="sections sources" aria-label="Sources">
                  {#each choices as c (c.source.id)}
                    {@const picked = podcast.sources.includes(c.source.id)}
                    {@const icon = sourceIcon(c.source)}
                    <li class="section" class:off={!picked}>
                      <label class="pick">
                        <input
                          type="checkbox"
                          checked={picked}
                          onchange={(e) => setSource(c.source.id, e.currentTarget.checked)}
                        />
                        <span class="section-icon"><Icon name={icon} size={15} /></span>
                        <span class="section-text">
                          <b>{c.source.title}</b>
                          <small>{describe(c.source)}</small>
                        </span>
                      </label>
                    </li>
                  {/each}
                </ol>
                <p class="set-pad set-empty">
                  {#if pickedCount === 0}
                    None picked yet: until one is, it covers everything you follow.
                  {:else}
                    {pickedCount} of {choices.length} picked.
                  {/if}
                </p>
              {/if}
            {/if}
          </SettingsSection>
        {:else}
          <SettingsSection
            title="What to include"
            note="In this order. A section with nothing worth saying that day is left out."
          >
            <ol class="sections">
              {#each rows as s (s)}
                {@const included = spec.sections.includes(s)}
                {@const at = spec.sections.indexOf(s)}
                {@const title = sectionTitle(s, kind)}
                <li class="section" class:off={!included}>
                  <label class="pick">
                    <input
                      type="checkbox"
                      checked={included}
                      disabled={included && spec.sections.length === 1}
                      title={included && spec.sections.length === 1
                        ? 'A brief covers one section at least'
                        : undefined}
                      onchange={(e) =>
                        setSections(toggleSection(spec.sections, s, e.currentTarget.checked, kind))}
                    />
                    <span class="section-icon"><Icon name={SECTION_INFO[s].icon} size={15} /></span>
                    <span class="section-text">
                      <b>{title}</b>
                      <small>{SECTION_INFO[s].blurb}</small>
                    </span>
                  </label>
                  {#if included}
                    <div class="actions">
                      <button
                        class="icon-btn"
                        aria-label="Move {title} up"
                        disabled={at === 0}
                        onclick={() => setSections(moveSection(spec.sections, s, -1))}
                      >
                        <Icon name="chevron" size={14} />
                      </button>
                      <button
                        class="icon-btn down"
                        aria-label="Move {title} down"
                        disabled={at === spec.sections.length - 1}
                        onclick={() => setSections(moveSection(spec.sections, s, 1))}
                      >
                        <Icon name="chevron" size={14} />
                      </button>
                    </div>
                  {/if}
                  {#if s === 'weather' && included}
                    <p class="section-note">
                      Asks Open-Meteo for the forecast where you live, as
                      <button class="set-textlink" onclick={() => panels.openSettings('profile')}
                        >About you</button
                      > has it.
                    </p>
                  {/if}
                </li>
              {/each}
            </ol>
            <ChoiceRow
              label="Length"
              hint="About {aboutMinutes(
                LENGTH_INFO[spec.length].minutes,
              )} to hear. Reading it is a little quicker."
              value={spec.length}
              options={BRIEF_LENGTHS.map((value) => ({ value, label: LENGTH_INFO[value].label }))}
              onchange={(length: BriefLength) => spec && setSpec({ ...spec, length })}
            />
          </SettingsSection>
        {/if}

        {#if kind === 'podcast' && podcast}
          <SettingsSection title="How long and who says it">
            <NumberRow
              label="About how long"
              hint="{PODCAST_MINUTES.least} to {PODCAST_MINUTES.most}. The script leads with the biggest stories."
              unit="minutes"
              min={PODCAST_MINUTES.least}
              max={PODCAST_MINUTES.most}
              value={podcast.minutes}
              live
              onchange={(n: number | null) => n !== null && setMinutes(n)}
            />
            <LinkRow
              label="Who says it"
              hint="One voice for now, chosen in Models. Two hosts come later."
              tab="models"
              part="voice"
            />
          </SettingsSection>
        {/if}

        <SettingsSection title="Where it goes">
          <FactRow
            label="In the Overview"
            value={kind === 'podcast' ? 'Always, and in Up Next' : 'Always'}
          />
          {#if phoneChoice.offer}
            <SwitchRow
              label="Your phone"
              hint="A notification that it is ready, with nothing of what it says."
              info="Opening it shows the brief."
              checked={!!draft.delivery?.phone}
              onchange={setPhone}
            />
          {/if}
          {#if draft.delivery?.phone}
            <SwitchRow
              child
              label="Call me with it"
              hint="Your phone rings at its time and the assistant says the brief."
              info="You can ask it anything about it. If you don’t pick up, it’s the missed call on your phone."
              checked={draft.delivery.call ?? false}
              onchange={setCall}
            />
          {/if}
          <SwitchRow
            label="Email it to me"
            hint={sendingAccount
              ? `From ${sendingAccount.address} to itself.`
              : 'Add a mail account to have it emailed to you.'}
            checked={!!draft.delivery?.email}
            disabled={mailAccounts.length === 0 && !draft.delivery?.email}
            onchange={setEmail}
          />
          {#if draft.delivery?.email && mailAccounts.length > 1}
            <ChoiceRow
              child
              label="Mail account"
              value={draft.delivery.email}
              options={mailAccounts.map((a) => ({ value: a.id, label: a.address }))}
              onchange={setAccount}
            />
          {/if}
        </SettingsSection>

        <SettingsSection title="How it is written">
          <TextRow
            label="Anything else to include"
            hint="Added to the app’s own instructions. For what no section above covers."
            lines={4}
            placeholder="End with one line about my Spanish practice."
            value={draft.instructions}
            oninput={(instructions: string) => draft && (draft.instructions = instructions)}
          />
          <Advanced>
            <ChoiceRow
              label="Model"
              hint="Which model writes it, as set up under Models."
              value={draft.model ?? 'medium'}
              options={TIERS.map((value) => ({ value, label: tierLabel(value) }))}
              onchange={setModel}
            />
            <NumberRow
              label="Most steps"
              hint="Empty is the assistant’s own {defaultSteps}."
              info="Each step is a look at a note, a thread or a meeting’s notes for one more useful fact."
              min={1}
              max={100}
              clearable
              placeholder={String(defaultSteps)}
              value={draft.maxSteps ?? null}
              live
              onchange={setSteps}
            />
          </Advanced>
        </SettingsSection>
      {/if}

      <!-- The pre-meeting brief is made for one meeting, so it is set up with
           the meetings. -->
      <div class="set-card set-section meeting">
        <LinkRow
          label="Before a meeting"
          hint="The brief for each meeting with other people, under Meetings."
          tab="meetings"
          part="general"
          section="Before a meeting"
        />
      </div>
    </div>

    {#if on}
      <SaveBar
        {dirty}
        {saving}
        notice={dirty ? null : notice}
        problem={unsaved === kind ? briefs.error : null}
        onsave={save}
      />
    {/if}
  {/if}
{/if}

<style>
  .meeting {
    margin-top: var(--sp-8);
  }

  .days {
    display: flex;
    gap: 4px;
  }
  .day {
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .day.on {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  /* The weekly brief's one day, which cannot be let go of: still the
     colour it is, only not pressable. */
  .day:disabled {
    cursor: default;
    opacity: 0.85;
  }

  /* The sections, one row each: the box, what it is, and -- once it is in
     the brief -- the arrows that put it in order. */
  .sections {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .section {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    padding: var(--sp-2) var(--set-inset, var(--sp-4));
  }
  .section + .section {
    border-top: 1px solid var(--border);
  }
  .pick {
    flex: 1;
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    min-width: 0;
    cursor: pointer;
  }
  .pick input {
    flex: none;
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .section-icon {
    flex: none;
    display: grid;
    place-items: center;
    margin-top: 1px;
    color: var(--fg-muted);
  }
  .section.off .section-icon,
  .section.off .section-text b {
    color: var(--fg-subtle);
  }
  .section-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .section-text b {
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .section-text small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  /* The Feed's sources to pick from: as many rows as there are, so a long
     list scrolls inside its box and not the page. */
  .sources {
    max-height: 22rem;
    overflow-y: auto;
  }
  /* Under the section's own words, lined up with them. */
  .section-note {
    flex-basis: 100%;
    padding-left: calc(13px + 15px + var(--sp-3) * 2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }

  .actions {
    display: flex;
    gap: var(--sp-1);
  }
  .icon-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius);
    color: var(--fg-muted);
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .icon-btn:disabled {
    opacity: 0.35;
  }
  /* The chevron points up; the second one is turned over. */
  .icon-btn :global(svg) {
    transform: rotate(-90deg);
  }
  .icon-btn.down :global(svg) {
    transform: rotate(90deg);
  }

  /* A phone: the days of the week share the line and are a finger tall, and
     the buttons that move a section are too. */
  :global([data-phone] .set-row > .set-control:has(> .days)) {
    flex: 1 1 100%;
  }
  :global([data-phone]) .days {
    width: 100%;
  }
  :global([data-phone]) .day {
    flex: 1;
    min-width: 0;
    height: 44px;
  }
  :global([data-phone]) .icon-btn {
    width: 44px;
    height: 44px;
  }
</style>
