<script lang="ts">
  // What can be changed about one source: its name, whether its
  // pictures load, what is done by itself with each new story, how long its
  // stories are kept, the words that drop a story, and whether it is being
  // fetched at all.
  //
  // Everything here is the source's own and nothing is applied until Save, the
  // way a calendar's or an account's is not -- except that those are switches
  // with one effect each, and this is a form with a dozen, so it is split into
  // tabs under a compact header, with Save and Cancel held at the foot while
  // only a tab's body scrolls. The record saved is
  // the one the store holds *now* with these fields laid over it, not the copy
  // this dialog opened with: a refresh can have given the source its icon
  // while the dialog was open, and writing the old copy back would take it
  // away again.
  //
  // A podcast has a section more. Each of its choices is either "use the
  // Feed's default" -- saved as no choice at all, so the show goes on
  // following the defaults if they change -- or a choice of its own, and the
  // default is named in the option so nobody has to go to Settings → Feed to
  // learn what "default" is. A web feed's category is the person's to say, and
  // the article fetching a feed of links needs means nothing for a recording.
  //
  // How long stories are kept is the same kind of choice, and so is whether a
  // source summarises what it brings: its kind's default, shown, or its own. A
  // newsletter that was found in Mail says so, quietly, and can be sent away
  // as "not a newsletter"; one from a sender may also say that an issue's
  // email goes to Trash when the issue is cleaned up, which nothing but its own
  // setting can do. Any newsletter can be unsubscribed from here, its sender
  // asked to take you off the list -- the same question, in the same words, as
  // the sidebar asks of one source or of many.

  import { onMount, untrack } from 'svelte'
  import {
    automationForSave,
    automationForm,
    defaultRetention,
    isMailSender,
    retentionForm,
    retentionFromForm,
    retentionLabel,
    summarizeDefault,
    type AutomationForm,
    type RetentionForm,
  } from '../lib/automation'
  import { feed } from '../lib/feed.svelte'
  import {
    MAX_RETENTION_DAYS,
    muteText,
    notNewsletterChoices,
    notNewslettersDetail,
    notNewslettersTitle,
    parseMute,
    sourceLabel,
    unfollowDetail,
    unsubscribeDetail,
    unsubscribeTitle,
  } from '../lib/feed'
  import { focusOnMount, trapFocus } from '../lib/focus'
  import { closesOnBack } from '../lib/phone.svelte'
  import { PLAYER_SPEEDS } from '../lib/player.svelte'
  import {
    downloadPolicyLabel,
    keepPolicyLabel,
    podcastCategory,
    podcastForm,
    speedLabel,
    transcribePolicyLabel,
    type PodcastForm,
  } from '../lib/podcast'
  import { upnext } from '../lib/upnext.svelte'
  import type { MailCategory, NewsSource } from '../lib/types'
  import ChoiceDialog from './ChoiceDialog.svelte'
  import ConfirmDialog from './ConfirmDialog.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import SubTabs from './SubTabs.svelte'

  let { source, onclose }: { source: NewsSource; onclose: () => void } = $props()

  // Read once: this dialog is mounted for one source and unmounted when it
  // closes, so what it opened with is what it edits.
  const original: NewsSource = untrack(() => $state.snapshot(source))

  let title = $state(original.title)
  let images = $state(original.images)
  let fullText = $state(original.fullText)
  let keepOutOfInbox = $state(original.keepOutOfInbox)
  let paused = $state(original.paused)
  let mute = $state(muteText(original.mute))
  let trashMail = $state(original.trashMail === true)

  let saving = $state(false)
  /** Which question is over the dialog, if one is: each takes the source away. */
  let asking = $state<'unfollow' | 'unsubscribe' | 'notNewsletter' | null>(null)

  const kind = original.kind
  const isWeb = kind.type === 'web'
  const isMail = kind.type === 'mail' || kind.type === 'newsletters'
  /** One sender's mail, followed or found: what an issue's email can be binned for. */
  const fromSender = isMailSender(original)
  const found = original.found === true

  // ── Feed or podcast ────────────────────────────────────────────────────
  //
  // A web feed's category is the person's to say: the refresher guesses from
  // what the items carry, and gets a show with an odd enclosure wrong.
  // Choosing Feed also remembers the answer so the next refresh does not
  // turn it back into a podcast; its saved podcast settings are kept for the
  // episodes already downloaded.

  const saved = original.podcast ?? null
  let category = $state<'feed' | 'podcast'>(
    isWeb && saved !== null && original.notPodcast !== true ? 'podcast' : 'feed',
  )
  const isShow = $derived(category === 'podcast')
  let categoryChosen = $state(false)
  let form = $state<PodcastForm>(podcastForm(saved ?? { author: '' }))

  // The defaults the options name. Loaded if the Feed's settings have not
  // been yet; until they are, a podcast's option says only that it is the
  // default and the clean-up's names the stock numbers.
  onMount(() => {
    if (!upnext.settings) void upnext.loadSettings()
  })
  const defaults = $derived(upnext.settings?.podcasts ?? null)
  const useDefault = (label: string | null) =>
    label ? `Use the Feed's default (${label})` : "Use the Feed's default"

  // ── What is done with each new story ───────────────────────────────────

  let auto = $state<AutomationForm>(automationForm(original))
  /** The summarize switch was changed by hand, so changing category leaves it. */
  let autoEdited = $state(false)
  /** It opened on its kind's default, so it can follow a change of category. */
  const autoStartedAtDefault = untrack(() => auto.summarize === summarizeDefault(original))

  function chooseCategory(next: 'feed' | 'podcast') {
    category = next
    categoryChosen = true
    if (!autoEdited && autoStartedAtDefault) auto.summarize = next === 'podcast'
  }

  // ── How long stories are kept ──────────────────────────────────────────

  const cleanup = $derived(upnext.settings?.cleanup ?? null)
  /** What the source keeps its stories for when it has not said: its kind's default. */
  const keepDefault = $derived(defaultRetention(original, cleanup))
  let keep = $state<RetentionForm>(untrack(() => retentionForm(original, cleanup)))
  /** The numbers were typed in: they are somebody's, and a default arriving later leaves them. */
  let keepEdited = false
  /** What the select shows, which is a word where the form keeps a flag. */
  const keepChoice = () => (keep.custom ? 'custom' : 'default')
  const chooseKeep = (choice: string) => (keep.custom = choice === 'custom')

  // A source with no retention of its own opens with its kind's default in the
  // boxes, ready to edit; the settings may arrive after the dialog does.
  $effect(() => {
    const fallback = keepDefault
    if (original.retention || keepEdited) return
    keep.readDays = fallback.readDays
    keep.unreadDays = fallback.unreadDays
  })

  /** Where it comes from, in words, so the dialog says what it is about. */
  const following =
    kind.type === 'web'
      ? [original.notPodcast ? '' : (saved?.author.trim() ?? ''), kind.url]
          .filter(Boolean)
          .join(' · ')
      : kind.type === 'mail'
        ? `${kind.name?.trim() || 'Newsletters'} from ${kind.sender}, read in Mail`
        : kind.type === 'newsletters'
          ? 'Every newsletter in Mail, but for senders you follow on their own'
          : kind.type === 'earnings'
            ? 'Filings at the SEC'
            : kind.minPoints > 0
              ? `Hacker News, above ${kind.minPoints} points`
              : 'Hacker News'

  /** What it is, in a word, for the header. */
  const kindName = $derived(
    isMail
      ? 'Newsletter'
      : isShow
        ? 'Podcast'
        : kind.type === 'web'
          ? 'Feed'
          : kind.type === 'earnings'
            ? 'Company results'
            : 'Hacker News',
  )

  // ── The sections ───────────────────────────────────────────────────────

  type Tab = 'general' | 'automation' | 'podcast' | 'cleanup'
  let tab = $state<Tab>('general')
  const tabs = $derived<{ id: Tab; label: string }[]>([
    { id: 'general', label: 'General' },
    { id: 'automation', label: 'Automation' },
    ...(isShow ? [{ id: 'podcast' as const, label: 'Podcast' }] : []),
    { id: 'cleanup', label: 'Clean-up' },
  ])
  /** The open tab, or General if it is the Podcast one and the source stopped being a show. */
  const shownTab = $derived(tab === 'podcast' && !isShow ? 'general' : tab)

  async function save() {
    if (saving) return
    saving = true
    // The store's copy, if the source is still there, so nothing a refresh
    // wrote in the meantime is lost.
    const current = feed.sources.find((s) => s.source.id === original.id)?.source ?? original
    const base: NewsSource = $state.snapshot(current)
    // Changes a refresh made while the dialog was open (a feed turning out to
    // be a show) are kept unless the person chose the category themselves.
    const { podcast, notPodcast } = isWeb
      ? podcastCategory(base, original, categoryChosen, isShow, form)
      : { podcast: base.podcast ?? null, notPodcast: base.notPodcast ?? false }
    const categorized: NewsSource = {
      ...base,
      podcast,
      notPodcast,
    }
    const automation = automationForSave(categorized, auto, !autoEdited && autoStartedAtDefault)
    const next: NewsSource = {
      ...categorized,
      title: title.trim(),
      images,
      fullText: isWeb ? fullText : false,
      keepOutOfInbox: isMail ? keepOutOfInbox : false,
      mute: parseMute(mute),
      // The defaults are stored as no choice at all, so a source nobody has
      // set anything on keeps following them if they ever change.
      retention: retentionFromForm(keep, categorized, cleanup),
      automation,
      trashMail: fromSender ? trashMail : false,
      paused,
    }
    await feed.saveSource(next)
    saving = false
    onclose()
  }

  async function unfollow() {
    asking = null
    await feed.deleteSource(original.id)
    onclose()
  }

  // These two close at once rather than waiting: the source leaves the screen
  // as soon as it is asked for, and asking a sender can take a while. How it
  // went is the store's to say, after this dialog has gone.
  function unsubscribe() {
    asking = null
    onclose()
    void feed.unsubscribeSources([original.id])
  }

  function notNewsletter(category: MailCategory | null) {
    asking = null
    onclose()
    void feed.markNotNewsletters([original.id], category)
  }

  // A phone's back button is its Escape.
  closesOnBack(
    () => true,
    () => onclose(),
  )

  /**
   * Draw this over the window rather than where it is declared. It is raised
   * from the Feed's sidebar, which on a phone is a drawer, and a drawer that
   * has been moved (`translate`, even to nowhere) is the box that `position:
   * fixed` inside it is measured against -- the sheet came out as wide as the
   * screen, laid from the drawer's left edge, cut off by the screen's.
   *
   * On the desktop too: the sidebar can be that box there as well -- folded
   * and peeking out, it is moved with `translate` just the same -- and the
   * phone check's desktop pass found the sheet centred on the sidebar, a
   * third of it off the window's left edge, in Chromium and WebKit alike.
   */
  function portal(node: HTMLElement) {
    document.body.append(node)
    return {
      destroy() {
        node.remove()
      },
    }
  }
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape' && asking === null) onclose()
  }}
/>

<div class="portal" use:portal>
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="scrim phone-fit" onclick={onclose}></div>
  <div
    class="sheet wide phone-fit"
    role="dialog"
    aria-modal="true"
    aria-label="Settings for {sourceLabel(original)}"
    use:trapFocus
  >
    <!-- A compact header, tabs for the sections, and a footer that never
         scrolls away: only the tab's body does. -->
    <header class="top">
      <span class="top-icon"><SourceIcon source={original} size={28} /></span>
      <div class="top-text">
        <h2>{sourceLabel(original)}</h2>
        <p class="hint line" title={following}>
          <span class="kind">{kindName}</span>{#if following}<span class="dot">·</span
            >{following}{/if}{#if found}<span class="dot">·</span>Found among your newsletters{/if}
        </p>
      </div>
    </header>

    <SubTabs
      {tabs}
      bind:value={() => shownTab, (v: Tab) => (tab = v)}
      label="Settings for this source"
    />

    <div class="body">
      {#if shownTab === 'general'}
        <div class="pair">
          <div class="cell grow">
            <label class="field-label" for="src-title">Name</label>
            <input
              id="src-title"
              class="field"
              placeholder={sourceLabel({ ...original, title: '' })}
              bind:value={title}
              use:focusOnMount
            />
          </div>
          {#if isWeb}
            <div class="cell">
              <label class="field-label" for="src-category">Categorize as</label>
              <select
                id="src-category"
                class="field"
                value={category}
                onchange={(e) => chooseCategory(e.currentTarget.value as 'feed' | 'podcast')}
              >
                <option value="feed">Feed</option>
                <option value="podcast">Podcast</option>
              </select>
            </div>
          {/if}
        </div>
        {#if isWeb}
          <p class="hint under">
            {#if isShow}
              A show: its episodes can be downloaded, lined up in Up Next and transcribed.
            {:else}
              A feed of articles. Choose Podcast for a show whose stories are audio or video.
            {/if}
          </p>
        {/if}
        {#if kind.type === 'earnings'}
          <p class="hint under">
            The companies are chosen in Money: turn on Follow results on a stock.
          </p>
        {/if}

        <div class="switches">
          <label class="check-row">
            <input type="checkbox" bind:checked={images} />
            <span>
              <b>Load pictures</b>
              <small>
                Fetched when a story is opened and kept on this device. The site that published them
                sees the request.
              </small>
            </span>
          </label>

          {#if isWeb && !isShow}
            <label class="check-row">
              <input type="checkbox" bind:checked={fullText} />
              <span>
                <b>Always fetch the full article</b>
                <small>
                  For feeds that carry only a few lines. Each new story's page is fetched and read
                  for you; otherwise the button on a story does it when you ask.
                </small>
              </span>
            </label>
          {/if}

          {#if isMail}
            <label class="check-row">
              <input type="checkbox" bind:checked={keepOutOfInbox} />
              <span>
                <b>Keep these out of the inbox</b>
                <small>
                  New issues are archived in your mail as they arrive, so they live here and not in
                  your inbox. Your mail server sees that move.
                </small>
              </span>
            </label>
          {/if}

          <label class="check-row">
            <input type="checkbox" bind:checked={paused} />
            <span>
              <b>Pause</b>
              <small
                >A paused source is not refreshed. What it already fetched stays readable.</small
              >
            </span>
          </label>
        </div>
      {:else if shownTab === 'automation'}
        <div class="switches first">
          <label class="check-row">
            <input
              type="checkbox"
              bind:checked={auto.summarize}
              onchange={() => (autoEdited = true)}
            />
            <span>
              <b>{isShow ? 'Write an article from each transcript' : 'Summarise new stories'}</b>
              <small>
                {#if isShow}
                  Once an episode has a transcript, an article is written from it and kept in Files:
                  the Summary tab. A show does this unless it is turned off.
                {:else}
                  Each new story is summarised as it arrives, and the summary is kept in Files.
                  Otherwise the Summary tab makes it when you ask.
                {/if}
              </small>
            </span>
          </label>

          {#if !isShow}
            <label class="check-row">
              <input type="checkbox" bind:checked={auto.audio} />
              <span>
                <b>Make each new article into audio</b>
                <small>
                  Each new article is recorded and kept in Files, so it plays from Up Next without
                  asking.
                </small>
              </span>
            </label>
          {/if}
        </div>
      {:else if shownTab === 'podcast'}
        <div class="pair">
          <div class="cell grow">
            <label class="field-label" for="pod-download">Download episodes</label>
            <div class="choice">
              <select id="pod-download" class="field" bind:value={form.download}>
                <option value="default">
                  {useDefault(defaults ? downloadPolicyLabel(defaults.download) : null)}
                </option>
                <option value="off">Off</option>
                <option value="newest">The newest</option>
                <option value="all">Every episode</option>
              </select>
              {#if form.download === 'newest'}
                <input
                  class="field days"
                  type="number"
                  min="1"
                  max="999"
                  aria-label="How many of the newest episodes to download"
                  bind:value={form.downloadCount}
                />
                <span class="hint">episodes</span>
              {/if}
            </div>
          </div>

          <div class="cell grow">
            <label class="field-label" for="pod-keep">Keep downloaded episodes</label>
            <div class="choice">
              <select id="pod-keep" class="field" bind:value={form.keep}>
                <option value="default">
                  {useDefault(defaults ? keepPolicyLabel(defaults.keep) : null)}
                </option>
                <option value="forever">Forever</option>
                <option value="afterPlayed">For a while after they are played</option>
                <option value="newest">Only the newest</option>
              </select>
              {#if form.keep === 'afterPlayed'}
                <input
                  class="field days"
                  type="number"
                  min="1"
                  max="365"
                  aria-label="Days to keep an episode after it is played to the end"
                  bind:value={form.keepNumber}
                />
                <span class="hint">days</span>
              {:else if form.keep === 'newest'}
                <input
                  class="field days"
                  type="number"
                  min="1"
                  max="999"
                  aria-label="How many of the newest episodes to keep"
                  bind:value={form.keepNumber}
                />
                <span class="hint">episodes</span>
              {/if}
            </div>
          </div>
        </div>
        <p class="hint under">
          An episode is fetched into your files folder, and plays from there. Favourites, saved
          stories and what is in Up Next are never removed. Transcripts are kept.
        </p>

        <div class="pair spaced">
          <div class="cell grow">
            <label class="field-label" for="pod-transcribe">Transcribe</label>
            <select id="pod-transcribe" class="field" bind:value={form.transcribe}>
              <option value="default">
                {useDefault(defaults ? transcribePolicyLabel(defaults.transcribe) : null)}
              </option>
              <option value="off">{transcribePolicyLabel('off')}</option>
              <option value="whenDownloaded">{transcribePolicyLabel('whenDownloaded')}</option>
              <option value="whenPlayed">{transcribePolicyLabel('whenPlayed')}</option>
            </select>
          </div>

          <div class="cell grow">
            <label class="field-label" for="pod-queue">Put new episodes in Up Next</label>
            <select id="pod-queue" class="field" bind:value={form.queueNew}>
              <option value="default">
                {useDefault(defaults ? (defaults.queueNew ? 'Yes' : 'No') : null)}
              </option>
              <option value="yes">Yes</option>
              <option value="no">No</option>
            </select>
          </div>
        </div>

        <div class="pair spaced">
          <div class="cell grow">
            <label class="field-label" for="pod-speed">Speed</label>
            <select id="pod-speed" class="field" bind:value={form.speed}>
              <option value={null}>The player's own</option>
              {#each PLAYER_SPEEDS as speed (speed)}
                <option value={speed}>{speedLabel(speed)}</option>
              {/each}
            </select>
          </div>

          <div class="cell grow">
            <label class="field-label" for="pod-skip">Skip the intro</label>
            <div class="choice">
              <input
                id="pod-skip"
                class="field days"
                type="number"
                min="0"
                max="600"
                bind:value={form.skipIntroS}
              />
              <span class="hint">seconds. 0 plays from the start.</span>
            </div>
          </div>
        </div>
        <p class="hint under">Skipping applies to an episode not started yet.</p>
      {:else}
        <label class="field-label" for="src-clean">Clean up after</label>
        <div class="choice">
          <select id="src-clean" class="field" bind:value={keepChoice, chooseKeep}>
            <option value="default">Use the default ({retentionLabel(keepDefault)})</option>
            <option value="custom">Choose for this source</option>
          </select>
          {#if keep.custom}
            <input
              class="field days"
              type="number"
              min="1"
              max={MAX_RETENTION_DAYS}
              aria-label="Days to keep a story after it is read"
              bind:value={keep.readDays}
              oninput={() => (keepEdited = true)}
            />
            <span class="hint">days once read, and</span>
            <input
              class="field days"
              type="number"
              min="1"
              max={MAX_RETENTION_DAYS}
              aria-label="Days to keep a story that was never read"
              bind:value={keep.unreadDays}
              oninput={() => (keepEdited = true)}
            />
            <span class="hint">days if not.</span>
          {/if}
        </div>
        <p class="hint under">
          {#if fromSender}
            An old issue is removed from the Feed; its email stays in Mail unless you say otherwise
            below.
          {:else if isMail}
            An old issue is removed from the Feed; its email stays in Mail.
          {:else}
            An old story is removed from the Feed.
          {/if}
          Saved stories are kept for good.
        </p>

        {#if fromSender}
          <div class="switches">
            <label class="check-row">
              <input type="checkbox" bind:checked={trashMail} />
              <span>
                <b>Also move each issue’s email to Trash when it is cleaned up</b>
                <small>
                  Starred ones stay. The email goes to Trash in Mail like any other you delete,
                  where it can be got back.
                </small>
              </span>
            </label>
          </div>
        {/if}

        <label class="field-label spaced" for="src-mute">Mute words</label>
        <input
          id="src-mute"
          class="field"
          placeholder="sponsored, giveaway"
          spellcheck="false"
          bind:value={mute}
        />
        <p class="hint under">
          Separated by commas. A story with one of them in its title is dropped as it arrives.
        </p>
      {/if}
    </div>

    <div class="sheet-row ends foot">
      {#if fromSender}
        <button class="btn btn-ghost-danger" onclick={() => (asking = 'unsubscribe')}>
          Unsubscribe…
        </button>
      {/if}
      <button
        class="btn btn-ghost-danger"
        onclick={() => (asking = found ? 'notNewsletter' : 'unfollow')}
      >
        {found ? 'Not a newsletter…' : 'Unfollow…'}
      </button>
      <span class="spacer"></span>
      <button class="btn" onclick={onclose}>Cancel</button>
      <button class="btn btn-primary" disabled={saving} onclick={() => void save()}>Save</button>
    </div>
  </div>

  {#if asking === 'unfollow'}
    <ConfirmDialog
      title={'Unfollow “' + sourceLabel(original) + '”?'}
      detail={unfollowDetail(original)}
      confirmLabel="Unfollow"
      onconfirm={() => void unfollow()}
      oncancel={() => (asking = null)}
    />
  {:else if asking === 'unsubscribe'}
    <ConfirmDialog
      title={unsubscribeTitle([original])}
      detail={unsubscribeDetail([original])}
      confirmLabel="Unsubscribe"
      danger={false}
      onconfirm={unsubscribe}
      oncancel={() => (asking = null)}
    />
  {:else if asking === 'notNewsletter'}
    <ChoiceDialog
      title={notNewslettersTitle([sourceLabel(original)])}
      detail={notNewslettersDetail(1)}
      options={notNewsletterChoices(1).map((choice) => ({
        label: choice.label,
        run: () => notNewsletter(choice.category),
      }))}
      oncancel={() => (asking = null)}
    />
  {/if}
</div>

<style>
  .portal {
    display: contents;
  }
  /* A newsletter's two ways out beside Cancel and Save can be more than a
     narrow window's width: the row wraps rather than squeezing them. */
  .ends {
    flex-wrap: wrap;
  }
  /* Centred rather than hung from the shared sheet's 22%. The sheet is a
     column: header and tabs on top, the footer under, and only the body
     between them scrolls, so Save is always in reach. */
  .wide {
    top: 50%;
    translate: -50% -50%;
    width: min(560px, calc(100vw - var(--sp-8)));
    max-height: min(80vh, calc(100vh - var(--sp-8)));
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 2px 2px var(--sp-2);
  }
  .foot {
    flex: none;
    margin-top: var(--sp-3);
  }

  .top {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin-bottom: var(--sp-3);
  }
  .top-icon {
    flex: none;
    display: grid;
    place-items: center;
  }
  .top-text {
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 620;
    letter-spacing: -0.008em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind {
    font-weight: 600;
  }
  .dot {
    margin: 0 0.35em;
  }
  .line {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: text;
  }

  /* Related fields on one line: each cell is a label over its control, and
     the line wraps on a narrow window. */
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3);
  }
  .cell {
    min-width: 0;
  }
  .cell.grow {
    flex: 1 1 200px;
  }
  .cell .choice > select {
    min-width: 0;
    flex: 1 1 120px;
  }

  .spaced {
    margin-top: var(--sp-4);
  }
  .under {
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
  }

  .switches {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
  /* First thing in a tab, which has the gap already. */
  .switches.first {
    margin-top: 0;
  }
  .choice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  /* The select takes what the number beside it leaves. */
  .choice > select {
    flex: 1;
    min-width: 200px;
    width: auto;
  }
  .days {
    width: 76px;
  }

  /* A phone: a tick to hit, and fields at the size that keeps iOS from
     zooming into them. */
  :global([data-phone]) .check-row input {
    width: 24px;
    height: 24px;
  }
  :global([data-phone]) .sheet input:not([type='checkbox']),
  :global([data-phone]) .sheet select {
    font-size: max(16px, 1em);
  }
</style>
