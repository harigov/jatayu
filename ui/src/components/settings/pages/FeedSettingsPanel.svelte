<script lang="ts">
  // Settings → Feed: what the Feed does with the podcasts it follows, how
  // Recommended is ordered, Up Next and the player, what it remembers, and how
  // long it keeps stories. See `docs/plans/podcasts.md` and
  // `docs/plans/feed-usability.md`.
  //
  // One draft for all four tabs, saved whole -- the service keeps one sealed
  // row (`save_feed_settings`) -- with the `SaveBar` under whichever tab is
  // drawn. What is chosen here is the Feed's default for every show, feed and
  // newsletter; a source's own page overrides any of it for that source alone.
  //
  // One thing on it is not the draft's: "Allow again" on a sender that was
  // taken out of the Feed as not being a newsletter saves at once, and saves
  // only that, over what is stored. A click on a button beside a name is not
  // a wish to save whatever else is half-edited on the page.
  //
  // Under the criteria are the phrases the Feed suggests from what was finished
  // and what was dropped. "Add" puts one into the draft's criteria as if it had
  // been typed -- it is saved with the rest, and the service then drops it from
  // the suggestions -- while "Not for me" is an answer and not an edit, and is
  // made at once, like "Allow again".
  //
  // Nothing applies until it is saved, and that includes the criteria: each
  // one is a question the decision model is asked about every new story, so
  // editing them ranks everything again, and "Rank again" is held back while
  // there is an unsaved edit rather than asking the old questions.

  import { untrack, tick } from 'svelte'
  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { app } from '../../../lib/state.svelte'
  import { sameNewsletter } from '../../../lib/feed/automation'
  import { MAX_RETENTION_DAYS } from '../../../lib/feed/feed'
  import { panels } from '../../../lib/ui/panels.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import { upnext } from '../../../lib/feed/upnext.svelte'
  import type {
    Criterion,
    CriterionSuggestion,
    DownloadPolicy,
    FeedSettings,
    KeepPolicy,
    NewsletterRef,
    TranscribePolicy,
  } from '../../../lib/types'
  import Icon from '../../ui/Icon.svelte'
  import IconButton from '../../ui/IconButton.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  void upnext.loadSettings()
  // For the status line under the criteria: which model ranks, and how far
  // along it is. Read with Recommended, as the service answers them together.
  void upnext.loadRecommended()

  const tabs = settingsParts('feed')
  let picked = $state('podcasts')
  takesPart(
    tabs.map((t) => t.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))

  // ── Mobile data ──────────────────────────────────────────────────────
  //
  // The phone's own setting, not the draft's: saved as it is changed.

  let mobileData = $state<boolean | null>(null)
  let mobileProblem = $state<string | null>(null)
  if (app.vaultOnThisPhone) {
    void api
      .phoneMobileDownloads()
      .then((on) => (mobileData = on))
      .catch((e) => (mobileProblem = errorMessage(e)))
  }

  async function setMobileData(on: boolean) {
    mobileProblem = null
    try {
      await api.setPhoneMobileDownloads(on)
      mobileData = on
    } catch (e) {
      mobileProblem = errorMessage(e)
    }
  }

  // ── The draft ────────────────────────────────────────────────────────

  let draft = $state<FeedSettings | null>(null)
  /** What the draft was when the edit began, as text: the thing to compare. */
  let kept = $state('')
  const dirty = $derived(draft !== null && JSON.stringify(draft) !== kept)

  function adopt(settings: FeedSettings) {
    const copy = $state.snapshot(settings)
    draft = copy
    kept = JSON.stringify(copy)
  }

  // The store's copy arrives, and arrives again after a save or a change made
  // somewhere else. A draft nobody has touched takes it; one somebody is in
  // the middle of is left alone.
  $effect(() => {
    const settings = upnext.settings
    if (!settings) return
    untrack(() => {
      if (draft !== null && JSON.stringify(draft) !== kept) return
      adopt(settings)
    })
  })

  // ── Choices ──────────────────────────────────────────────────────────

  const DOWNLOADS: { value: DownloadPolicy['type']; label: string }[] = [
    { value: 'off', label: 'Off' },
    { value: 'newest', label: 'Newest' },
    { value: 'all', label: 'Every episode' },
  ]
  const DOWNLOAD_HINTS: Record<DownloadPolicy['type'], string> = {
    off: 'Only what you ask for, or put in Up Next, is downloaded.',
    newest: 'The newest of each show as they arrive, kept in your files folder.',
    all: 'Every new episode of every show. This can use a lot of space.',
  }
  const KEEPS: { value: KeepPolicy['type']; label: string }[] = [
    { value: 'forever', label: 'Forever' },
    { value: 'afterPlayed', label: 'After played' },
    { value: 'newest', label: 'Newest' },
  ]
  const KEEP_HINTS: Record<KeepPolicy['type'], string> = {
    forever: 'Until you delete it.',
    afterPlayed: 'Moves to Recently deleted that long after you finish it.',
    newest: 'Older episodes move to Recently deleted.',
  }
  const TRANSCRIBES: { value: TranscribePolicy; label: string }[] = [
    { value: 'off', label: 'Only when asked' },
    { value: 'whenDownloaded', label: 'When downloaded' },
    { value: 'whenPlayed', label: 'When played' },
  ]
  const TRANSCRIBE_HINTS: Record<TranscribePolicy, string> = {
    off: 'A transcript is made when you ask for one.',
    whenDownloaded: 'As soon as an episode is here, so it can be read and searched.',
    whenPlayed: 'The first time you start an episode.',
  }

  /** The skips offered, the odd one a person once chose included. */
  const SKIP_BACK = [5, 10, 15, 30, 45, 60]
  const SKIP_FORWARD = [10, 15, 30, 45, 60, 90]
  function skips(choices: number[], now: number): { value: number; label: string }[] {
    const all = choices.includes(now) ? choices : [...choices, now].sort((a, b) => a - b)
    return all.map((s) => ({ value: s, label: `${s} seconds` }))
  }

  // ── Podcasts ─────────────────────────────────────────────────────────

  function setDownload(type: DownloadPolicy['type']) {
    if (!draft) return
    const now = draft.podcasts.download
    draft.podcasts.download =
      type === 'newest' ? { type, count: now.type === 'newest' ? now.count : 1 } : { type }
  }
  /** A whole number inside a range, or `null` for what is not one yet -- an
   *  empty box on the way to being typed into. */
  function whole(raw: string, least: number, most: number): number | null {
    if (raw.trim() === '') return null
    const n = Math.round(Number(raw))
    return Number.isFinite(n) ? Math.min(most, Math.max(least, n)) : null
  }

  const uid = $props.id()

  function setDownloadCount(raw: string) {
    const count = whole(raw, 1, 99)
    if (draft && count !== null && draft.podcasts.download.type === 'newest') {
      draft.podcasts.download = { type: 'newest', count }
    }
  }

  function setKeep(type: KeepPolicy['type']) {
    if (!draft) return
    const now = draft.podcasts.keep
    draft.podcasts.keep =
      type === 'afterPlayed'
        ? { type, days: now.type === 'afterPlayed' ? now.days : 7 }
        : type === 'newest'
          ? { type, count: now.type === 'newest' ? now.count : 5 }
          : { type }
  }
  function setKeepNumber(raw: string) {
    if (!draft) return
    const keep = draft.podcasts.keep
    if (keep.type === 'afterPlayed') {
      // The service keeps the window between a day and sixty.
      const days = whole(raw, 1, 60)
      if (days !== null) draft.podcasts.keep = { type: 'afterPlayed', days }
    } else if (keep.type === 'newest') {
      const count = whole(raw, 1, 99)
      if (count !== null) draft.podcasts.keep = { type: 'newest', count }
    }
  }

  // ── Recommended ──────────────────────────────────────────────────────

  /** What a weight means, in the words somebody would use for it. */
  const WEIGHT_WORDS: Record<number, string> = {
    [-3]: 'Avoid',
    [-2]: 'Rather not',
    [-1]: 'A little less',
    0: 'No effect',
    1: 'A little more',
    2: 'More',
    3: 'Want more',
  }
  function weightWord(weight: number): string {
    return WEIGHT_WORDS[weight] ?? String(weight)
  }

  /** The newest criterion's box, to put the caret in it when it is added. */
  let list = $state<HTMLElement | null>(null)

  async function addCriterion() {
    if (!draft) return
    const added: Criterion = { id: crypto.randomUUID(), text: '', weight: 2 }
    draft.ranking.criteria.push(added)
    await tick()
    const boxes = list?.querySelectorAll<HTMLInputElement>('input[type="text"]')
    boxes?.[boxes.length - 1]?.focus()
  }

  /** What the Feed suggests, less what the draft has already taken up. */
  const suggestions = $derived(
    (upnext.settings?.suggestions ?? []).filter(
      (x) => !draft?.ranking.criteria.some((c) => c.id === x.id),
    ),
  )

  /** Take a suggestion as a criterion, as if it had been typed. */
  function addSuggestion(suggestion: CriterionSuggestion) {
    if (!draft) return
    draft.ranking.criteria.push({
      id: suggestion.id,
      text: suggestion.text,
      weight: suggestion.weight,
    })
  }

  function removeCriterion(id: string) {
    if (draft) draft.ranking.criteria = draft.ranking.criteria.filter((c) => c.id !== id)
  }

  const status = $derived(upnext.ranking)
  let reranking = $state(false)

  async function rerank() {
    reranking = true
    try {
      await upnext.rerank()
      await upnext.loadRecommended()
    } finally {
      reranking = false
    }
  }

  // ── Up Next ──────────────────────────────────────────────────────────

  function setAutofill(on: boolean) {
    if (draft) draft.autofill = on ? 5 : null
  }
  // ── Clean-up ─────────────────────────────────────────────────────────

  function setDays(kind: 'feeds' | 'newsletters', field: 'readDays' | 'unreadDays', raw: string) {
    const days = whole(raw, 1, MAX_RETENTION_DAYS)
    if (draft && days !== null) draft.cleanup[kind][field] = days
  }

  /** `settings` without `ref` among the not-newsletters; no list at all when none is left. */
  function without(settings: FeedSettings, ref: NewsletterRef) {
    const left = (settings.notNewsletters ?? []).filter((n) => !sameNewsletter(n, ref))
    if (left.length > 0) settings.notNewsletters = left
    else delete settings.notNewsletters
  }

  let allowing = $state(false)

  async function allowAgain(ref: NewsletterRef) {
    const stored = upnext.settings
    if (!draft || !stored || allowing) return
    allowing = true
    notice = null
    problem = null
    // Only this change is saved, over what is stored: the page's other edits are
    // still the draft's, and Save is still theirs.
    const only: FeedSettings = $state.snapshot(stored)
    without(only, ref)
    const saved = await upnext.saveSettings(only)
    allowing = false
    if (!saved) {
      problem = upnext.error ?? 'Couldn’t save the change.'
      return
    }
    // The draft and what it is compared with move together, so the page is not
    // made to look edited by what was saved.
    without(draft, ref)
    const base = JSON.parse(kept) as FeedSettings
    without(base, ref)
    kept = JSON.stringify(base)
  }

  // ── Saving ───────────────────────────────────────────────────────────

  let saving = $state(false)
  let notice = $state<string | null>(null)
  let problem = $state<string | null>(null)

  async function save() {
    if (!draft) return
    const plain = $state.snapshot(draft)
    saving = true
    // What is not a newsletter is added to by the service -- an unfollow in a
    // source's own settings while this page is open -- and taken from only by
    // "Allow again", which saves at once; so it goes back as it is stored
    // now, not as it was when the page opened.
    await upnext.loadSettings()
    // A criterion accepted elsewhere while this draft was open -- "Add" on a
    // suggestion in Recommended saves it and drops the suggestion at once --
    // is in the stored settings and not in the draft. Saving the draft as it
    // is would delete it, and the suggestion is gone too, so it would never
    // come back. Kept: what is stored now that the draft never saw. What the
    // draft saw and removed stays removed.
    const seen = new Set<string>(
      (JSON.parse(kept) as FeedSettings).ranking.criteria.map((c) => c.id),
    )
    const have = new Set(plain.ranking.criteria.map((c) => c.id))
    const arrived = (upnext.settings?.ranking.criteria ?? []).filter(
      (c) => !seen.has(c.id) && !have.has(c.id),
    )
    // A question with no words in it asks nothing: left out rather than
    // saved blank, and its row goes with it.
    const next: FeedSettings = {
      ...plain,
      notNewsletters: upnext.settings?.notNewsletters ?? plain.notNewsletters,
      ranking: {
        ...plain.ranking,
        criteria: [...plain.ranking.criteria, ...arrived]
          .map((c) => ({ ...c, text: c.text.trim() }))
          .filter((c) => c.text !== ''),
      },
    }
    notice = null
    problem = null
    const saved = await upnext.saveSettings(next)
    saving = false
    if (saved) {
      // What was stored, which the service may have tidied -- a window
      // clamped, a criterion's weight kept within -3 to 3 -- not the draft.
      adopt(upnext.settings ?? next)
      notice = 'Saved.'
    } else {
      problem = upnext.error ?? 'Couldn’t save the settings.'
    }
  }
</script>

<SubTabs {tabs} bind:value={() => sub, (v: string) => (picked = v)} label="Feed sections" />

<!-- A number of the draft's, taken as it is typed: the setters read the text
     and keep it in bounds themselves. -->
{#snippet num(
  key: string,
  label: string,
  hint: string | null,
  value: number | null,
  most: number,
  unit: string,
  set: (raw: string) => void,
  child: boolean,
)}
  {@const id = `${uid}-${key}`}
  <SettingRow {label} {hint} for={id} hintId="{id}-hint" {child}>
    <input
      {id}
      class="field set-number"
      type="number"
      inputmode="numeric"
      aria-describedby={hint ? `${id}-hint` : undefined}
      min="1"
      max={most}
      value={value ?? ''}
      oninput={(e) => set(e.currentTarget.value)}
      onchange={(e) => (e.currentTarget.value = String(value ?? ''))}
    />
    <span class="set-unit">{unit}</span>
  </SettingRow>
{/snippet}

{#snippet days(
  label: string,
  hint: string | null,
  kind: 'feeds' | 'newsletters',
  field: 'readDays' | 'unreadDays',
)}
  {@render num(
    `${kind}-${field}`,
    label,
    hint,
    draft?.cleanup[kind][field] ?? null,
    MAX_RETENTION_DAYS,
    'days',
    (raw) => setDays(kind, field, raw),
    false,
  )}
{/snippet}

{#if !draft}
  {#if upnext.error}
    <p class="set-problem" role="alert">{upnext.error}</p>
  {:else}
    <Loading />
  {/if}
{:else}
  {@const d = draft}
  {#if sub === 'podcasts'}
    <SettingsSection title="Downloads" note="Each show can override this on its page.">
      <ChoiceRow
        label="Download new episodes"
        hint={DOWNLOAD_HINTS[d.podcasts.download.type]}
        info="Saved in your files folder under Feed, so they’re searchable and backed up."
        value={d.podcasts.download.type}
        options={DOWNLOADS}
        onchange={setDownload}
      />
      {#if mobileData !== null}
        <SwitchRow
          label="Download new episodes over mobile data"
          hint={mobileData ? null : 'Off: new episodes wait. One you play downloads.'}
          checked={mobileData}
          onchange={setMobileData}
        />
      {/if}
      {#if mobileProblem}<p class="set-pad set-problem" role="alert">{mobileProblem}</p>{/if}
      {#if d.podcasts.download.type === 'newest'}
        {@render num(
          'download',
          'How many of the newest episodes',
          null,
          d.podcasts.download.count,
          99,
          'of each show',
          setDownloadCount,
          true,
        )}
      {/if}
      <ChoiceRow
        label="Keep a downloaded episode"
        hint={KEEP_HINTS[d.podcasts.keep.type]}
        info="Never removes favorites, saved stories, Up Next, transcripts or kept articles."
        value={d.podcasts.keep.type}
        options={KEEPS}
        onchange={setKeep}
      />
      {#if d.podcasts.keep.type === 'afterPlayed'}
        <!-- The service keeps the window between a day and sixty. -->
        {@render num(
          'keep-days',
          'Days after it is played',
          null,
          d.podcasts.keep.days,
          60,
          d.podcasts.keep.days === 1 ? 'day' : 'days',
          setKeepNumber,
          true,
        )}
      {:else if d.podcasts.keep.type === 'newest'}
        {@render num(
          'keep-count',
          'How many episodes to keep',
          null,
          d.podcasts.keep.count,
          99,
          'of each show',
          setKeepNumber,
          true,
        )}
      {/if}
    </SettingsSection>

    <SettingsSection title="Episodes">
      <ChoiceRow
        label="Transcribe episodes"
        hint={TRANSCRIBE_HINTS[d.podcasts.transcribe]}
        info="A transcript lets you read an episode, ask about it and search it. If the show has none, your speech model makes it. With a provider for speech, the audio is sent there."
        value={d.podcasts.transcribe}
        options={TRANSCRIBES}
        onchange={(v: TranscribePolicy) => (d.podcasts.transcribe = v)}
      />
      <SwitchRow
        label="Find topics and ads in episodes you play"
        hint="Uses the episode’s chapters, or your Fast model reads the transcript."
        info="Only for episodes you play, and once each."
        checked={d.topics}
        onchange={(on: boolean) => (d.topics = on)}
      />
      {#if d.topics}
        <SwitchRow
          child
          label="Skip ads automatically"
          hint="Otherwise the player offers a Skip ad button."
          checked={d.skipAds}
          onchange={(on: boolean) => (d.skipAds = on)}
        />
      {/if}
      <SwitchRow
        label="Put new episodes in Up Next"
        hint="New episodes join the end and download for offline."
        checked={d.podcasts.queueNew}
        onchange={(on: boolean) => (d.podcasts.queueNew = on)}
      />
    </SettingsSection>
  {:else if sub === 'recommended'}
    <SettingsSection title="Ranking">
      <SwitchRow
        label="Sort new stories for me"
        hint="Puts the best unread first in Recommended. Off: newest first."
        info="Also learns from what you finish or drop, and from “More from this show” and “Less from this show”."
        checked={d.ranking.enabled}
        onchange={(on: boolean) => (d.ranking.enabled = on)}
      />
      {#if d.ranking.enabled}
        <SwitchRow
          child
          label="Favor stories that help my goals"
          hint="Uses your active goals."
          checked={d.ranking.goals}
          onchange={(on: boolean) => (d.ranking.goals = on)}
        />
        {@render num(
          'window',
          'Look back',
          'Only stories this recent are recommended and ranked.',
          d.ranking.windowDays,
          60,
          d.ranking.windowDays === 1 ? 'day' : 'days',
          (raw) => {
            const n = whole(raw, 1, 60)
            if (n !== null) d.ranking.windowDays = n
          },
          true,
        )}
      {/if}
      <div class="set-row" role="status">
        <div class="set-words">
          {#if !status}
            <span class="set-hint">Checking what ranks Recommended…</span>
          {:else if status.judge == null}
            <span class="set-hint">
              Newest comes first until you add a Sorting or Fast model in
              <button class="set-textlink" onclick={() => panels.openSettings('models')}
                >Models</button
              >.
            </span>
          {:else}
            <span class="set-hint">
              Ranked by your {status.judge === 'decision' ? 'Sorting model' : 'Fast model'} ·
              {status.ranked.toLocaleString()} ranked · {status.waiting.toLocaleString()} waiting
            </span>
          {/if}
          {#if status?.problem}<span class="set-hint bad">{status.problem}</span>{/if}
        </div>
        <div class="set-control">
          <button
            class="btn btn-sm btn-outline"
            disabled={reranking || dirty || !d.ranking.enabled || status?.judge == null}
            title={dirty ? 'Save first' : 'Score everything again'}
            onclick={() => void rerank()}
          >
            <Icon name="refresh" size={14} />
            {reranking ? 'Ranking again…' : 'Rank again'}
          </button>
        </div>
      </div>
    </SettingsSection>

    <SettingsSection
      title="What I want more or less of"
      note={d.ranking.enabled
        ? 'Changing these re-sorts everything.'
        : 'Turn on sorting to use these.'}
      info="Describe a kind of story, like “a long interview with a founder”. Slide toward Avoid or Want more."
    >
      {#if d.ranking.criteria.length > 0}
        <ul class="criteria" bind:this={list} aria-label="What I want more or less of">
          {#each d.ranking.criteria as c (c.id)}
            <li class="criterion">
              <input
                class="field words"
                type="text"
                aria-label="What it is about"
                placeholder="about building software with AI"
                disabled={!d.ranking.enabled}
                bind:value={c.text}
              />
              <div class="weight">
                <input
                  class="slider"
                  type="range"
                  min="-3"
                  max="3"
                  step="1"
                  aria-label="How much I want it"
                  aria-valuetext={weightWord(c.weight)}
                  disabled={!d.ranking.enabled}
                  bind:value={c.weight}
                />
                <span class="word" class:neg={c.weight < 0} class:pos={c.weight > 0}>
                  {weightWord(c.weight)}
                </span>
              </div>
              <IconButton
                icon="close"
                label="Remove “{c.text.trim() || 'this one'}”"
                size="small"
                onclick={() => removeCriterion(c.id)}
              />
            </li>
          {/each}
        </ul>
      {/if}
      <div class="set-pad">
        <button
          class="btn btn-sm btn-outline"
          disabled={!d.ranking.enabled}
          onclick={() => void addCriterion()}
        >
          <Icon name="plus" size={14} /> Add a topic
        </button>
      </div>
    </SettingsSection>

    <SettingsSection
      title="Suggested from what you finish"
      info="Weekly, or when you press Suggest now, Jatayu suggests topics from what you finished or dropped."
    >
      {#snippet aside()}
        <button
          class="btn btn-sm btn-outline"
          disabled={upnext.suggesting}
          onclick={() => void upnext.suggestNow()}
        >
          <span class="spark"><Icon name="sparkle" size={14} /></span>
          {upnext.suggesting ? 'Reading what you finish…' : 'Suggest now'}
        </button>
      {/snippet}
      {#if upnext.suggestError}
        <p class="set-pad bad" role="alert">{upnext.suggestError}</p>
      {/if}
      {#if suggestions.length > 0}
        <ul class="criteria">
          {#each suggestions as suggestion (suggestion.id)}
            <li class="criterion">
              <span class="words suggestion-text">{suggestion.text}</span>
              <span
                class="word"
                class:neg={suggestion.weight < 0}
                class:pos={suggestion.weight > 0}
              >
                {weightWord(suggestion.weight)}
              </span>
              {#if suggestion.because}<span class="set-hint because">{suggestion.because}</span
                >{/if}
              <button
                class="btn btn-sm btn-outline"
                disabled={!d.ranking.enabled}
                onclick={() => addSuggestion(suggestion)}
              >
                Add
              </button>
              <button
                class="btn btn-sm btn-outline"
                onclick={() => void upnext.answerSuggestion(suggestion.id, false)}
              >
                Dismiss
              </button>
            </li>
          {/each}
        </ul>
      {:else if !upnext.suggesting}
        <p class="set-pad set-empty">No suggestions right now.</p>
      {/if}
    </SettingsSection>
  {:else if sub === 'player'}
    <SettingsSection title="Up Next">
      <SwitchRow
        label="Keep Up Next filled"
        hint="When it runs short, the best of Recommended is added."
        checked={d.autofill != null}
        onchange={setAutofill}
      />
      {#if d.autofill != null}
        {@render num(
          'autofill',
          'At least',
          null,
          d.autofill,
          50,
          d.autofill === 1 ? 'item' : 'items',
          (raw) => {
            const n = whole(raw, 1, 50)
            if (n !== null) d.autofill = n
          },
          true,
        )}
      {/if}
      <SwitchRow
        label="Play the next one when one ends"
        hint="Plays Up Next, then Recommended and the Feed, until nothing is left."
        info="Plays Up Next in order, then Recommended, then the next or newest episode or story."
        checked={d.autoplay}
        onchange={(on: boolean) => (d.autoplay = on)}
      />
    </SettingsSection>

    <SettingsSection title="Player">
      <SwitchRow
        label="Resume after a chat"
        hint="Playback pauses while you talk to Jatayu."
        info="When you’re done talking, it continues from the same place."
        checked={d.resumeAfterVoice}
        onchange={(on: boolean) => (d.resumeAfterVoice = on)}
      />
      <ChoiceRow
        label="Skip back"
        value={d.skipBackS}
        options={skips(SKIP_BACK, d.skipBackS)}
        onchange={(v: number) => (d.skipBackS = v)}
      />
      <ChoiceRow
        label="Skip forward"
        value={d.skipForwardS}
        options={skips(SKIP_FORWARD, d.skipForwardS)}
        onchange={(v: number) => (d.skipForwardS = v)}
      />
    </SettingsSection>

    <SettingsSection title="Reading history">
      <SwitchRow
        label="Keep what I read or hear"
        hint="Saved as Markdown under Feed, Articles in your files folder."
        info="Saves every article you read or hear as a searchable file, even after the story expires."
        checked={d.keepRead}
        onchange={(on: boolean) => (d.keepRead = on)}
      />
    </SettingsSection>
  {:else}
    <SettingsSection
      title="Clean-up"
      note="Saved stories are kept forever."
      info="Each source can set its own times. To move a newsletter’s messages to Trash too, turn that on there."
    >
      <div class="set-group">Web feeds, Hacker News and podcasts</div>
      {@render days('Keep a feed story once read', null, 'feeds', 'readDays')}
      {@render days('Keep a feed story never read', null, 'feeds', 'unreadDays')}
      <div class="set-group">Newsletters</div>
      {@render days(
        'Keep a newsletter once read',
        'Only removed from the Feed. The messages stay in Mail.',
        'newsletters',
        'readDays',
      )}
      {@render days('Keep a newsletter never read', null, 'newsletters', 'unreadDays')}
    </SettingsSection>

    {#if (d.notNewsletters ?? []).length > 0}
      <SettingsSection
        title="Not newsletters"
        note="Removed from the Feed. Their messages stay in Mail."
      >
        <ul class="set-list" aria-label="Not newsletters">
          {#each d.notNewsletters ?? [] as n (`${n.sender}\n${n.name ?? ''}`)}
            <li>
              <span class="set-item">
                {n.name?.trim() || n.sender}
                {#if n.name?.trim()}<small class="set-hint sender">{n.sender}</small>{/if}
              </span>
              <button
                class="btn btn-sm btn-outline"
                disabled={allowing}
                onclick={() => void allowAgain(n)}
              >
                Allow again
              </button>
            </li>
          {/each}
        </ul>
      </SettingsSection>
    {/if}
  {/if}

  <SaveBar {dirty} {saving} notice={dirty ? null : notice} {problem} onsave={save} />
{/if}

<style>
  .bad {
    color: var(--danger);
  }
  .spark {
    display: inline-flex;
    color: var(--wing-ink);
  }
  .sender {
    display: block;
  }

  /* The questions Recommended asks: the words, how much, and a way out. */
  .criteria {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .criterion {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    padding: var(--sp-3) var(--set-inset, var(--sp-4));
  }
  .criterion + .criterion {
    border-top: 1px solid var(--border);
  }
  .words {
    flex: 1 1 100%;
  }
  .suggestion-text {
    font-size: var(--text-base);
    color: var(--fg);
  }
  .because {
    flex: 1 1 100%;
  }
  .weight {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
  }
  .slider {
    flex: 1;
    min-width: 6rem;
    accent-color: var(--accent);
  }
  .word {
    flex: none;
    width: 6.5rem;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
</style>
