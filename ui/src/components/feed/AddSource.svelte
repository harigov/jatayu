<script lang="ts">
  // Following something: four ways in, one sheet.
  //
  //   Address       paste any address -- a feed, or a page that has one -- and
  //                 pick from what is found there; or leave for Browse, the
  //                 directory of podcasts and feeds, for when there is no
  //                 address to paste
  //   Hacker News   one of its lists, optionally above a score
  //   From your mail  a sender whose newsletters already arrive in Mail
  //   Import OPML   what another reader exported, and the way back out
  //
  // Nothing here is fetched until somebody asks: the address is looked at when
  // "Find feeds" is pressed, and the senders when their tab is opened. The
  // OPML file is read here, in the webview, and handed over as text, so no
  // path crosses the bridge and "import" cannot be talked into reading a file
  // nobody picked -- the calendar's `.ics` import does the same.

  import { onMount } from 'svelte'
  import { feed } from '../../lib/feed/feed.svelte'
  import { HN_LIST_LABELS, HN_LIST_NOTES, clampPoints, hostOf } from '../../lib/feed/feed'
  import { plural } from '../../lib/format'
  import { focusOnMount } from '../../lib/ui/focus'
  import {
    HN_LISTS,
    type FoundFeed,
    type HnList,
    type OpmlImportReport,
    type NewsletterSender,
  } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import InfoTip from '../ui/InfoTip.svelte'
  import Loading from '../ui/Loading.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import SubTabs from '../ui/SubTabs.svelte'

  type Tab = 'address' | 'hackerNews' | 'mail' | 'opml'

  const TABS = $derived<{ id: Tab; label: string }[]>([
    { id: 'address', label: 'Address' },
    { id: 'hackerNews', label: 'Hacker News' },
    ...(feed.mailAvailable ? [{ id: 'mail' as const, label: 'Mail' }] : []),
    { id: 'opml', label: 'OPML' },
  ])

  let tab = $state<Tab>('address')

  let busy = $state(false)
  let problem = $state<string | null>(null)

  // ── Address ──────────────────────────────────────────────────────────

  // Starts with what was typed in the bar before "Follow" was chosen there.
  let address = $state(feed.addPrefill)
  /** What was found at the address, or `null` before anybody has looked. */
  let found = $state<FoundFeed[] | null>(null)
  let finding = $state(false)
  let chosen = $state('')

  async function find() {
    const url = address.trim()
    if (!url || finding) return
    finding = true
    problem = null
    found = null
    const feeds = await feed.discover(url)
    finding = false
    found = feeds
    chosen = feeds[0]?.url ?? ''
  }

  async function followFound() {
    const pick = found?.find((f) => f.url === chosen)
    if (!pick || busy) return
    busy = true
    problem = null
    const added = await feed.addSource({
      type: 'web',
      url: pick.url,
      title: pick.title || undefined,
    })
    busy = false
    if (added) feed.closeAdd()
    else problem = 'Couldn’t follow that. Check the address and try again.'
  }

  // ── Hacker News ──────────────────────────────────────────────────────

  let list = $state<HnList>('front')
  let minPoints = $state<number | null>(0)

  /** The one list that is nothing but a score has to have one. */
  const needsPoints = $derived(list === 'top' && clampPoints(minPoints) === 0)

  function pickList(next: HnList) {
    list = next
    if (next === 'top' && clampPoints(minPoints) === 0) minPoints = 100
  }

  async function followHackerNews() {
    if (needsPoints || busy) return
    busy = true
    problem = null
    const added = await feed.addSource({
      type: 'hackerNews',
      list,
      minPoints: clampPoints(minPoints),
    })
    busy = false
    if (added) feed.closeAdd()
    else problem = 'Couldn’t follow that. Check the address and try again.'
  }

  // ── From your mail ───────────────────────────────────────────────────

  /** Who sends newsletters here; `null` until the tab has been opened. */
  let senders = $state<NewsletterSender[] | null>(null)
  let loadingSenders = $state(false)
  let filter = $state('')
  /** Followed just now, which the list from before has no way of knowing. */
  let followedNow = $state<Set<string>>(new Set())
  let following = $state<string | null>(null)

  async function loadSenders() {
    loadingSenders = true
    senders = await feed.newsletterSenders()
    loadingSenders = false
  }

  const shownSenders = $derived.by(() => {
    const word = filter.trim().toLowerCase()
    return (senders ?? []).filter(
      (s) => !word || s.name.toLowerCase().includes(word) || s.email.toLowerCase().includes(word),
    )
  })

  async function followSender(sender: NewsletterSender) {
    if (following) return
    following = sender.email
    problem = null
    const added = await feed.addSource({
      type: 'mail',
      sender: sender.email,
      title: sender.name || undefined,
    })
    following = null
    if (added) followedNow = new Set([...followedNow, sender.email])
    else problem = 'Couldn’t follow that. Check the address and try again.'
  }

  /** Every newsletter at once -- the `newsletters` source -- followed. */
  const allFollowed = $derived(feed.sources.some((s) => s.source.kind.type === 'newsletters'))

  async function followAll() {
    if (following) return
    following = '*'
    problem = null
    const added = await feed.addSource({ type: 'newsletters' })
    following = null
    if (!added) problem = 'Couldn’t follow that. Check the address and try again.'
  }

  function choose(next: Tab) {
    tab = next
    problem = null
    if (next === 'mail' && senders === null) void loadSenders()
  }

  /** The directory is a dialog of its own: this sheet is put away for it, not left under it. */
  function browse() {
    feed.closeAdd()
    feed.openDirectory()
  }

  /** Ctrl/Cmd Enter: the open tab's main button, which each call checks is ready. */
  function submit() {
    if (tab === 'address') void followFound()
    else if (tab === 'hackerNews') void followHackerNews()
    else feed.closeAdd()
  }

  // ── OPML ─────────────────────────────────────────────────────────────

  let file = $state<HTMLInputElement | null>(null)
  let report = $state<OpmlImportReport | null>(null)
  /** The exported text, kept so it can be copied if the download did not land. */
  let exported = $state<string | null>(null)
  let copied = $state(false)

  async function pickFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const chosenFile = input.files?.[0]
    if (!chosenFile) return
    busy = true
    problem = null
    report = null
    const text = await chosenFile.text()
    report = await feed.importOpml(text)
    busy = false
    input.value = ''
    if (!report)
      problem = 'Couldn’t read that file. Choose an OPML file exported by another reader.'
  }

  /** Hand a file to the browser, the way the data export does outside the desktop shell. */
  function download(name: string, text: string) {
    const url = URL.createObjectURL(new Blob([text], { type: 'text/x-opml' }))
    const link = document.createElement('a')
    link.href = url
    link.download = name
    link.click()
    // Freed on the next turn rather than at once: revoking in the same tick
    // can cancel the download that was just started.
    setTimeout(() => URL.revokeObjectURL(url), 60_000)
  }

  async function exportFeeds() {
    if (busy) return
    busy = true
    problem = null
    copied = false
    const xml = await feed.exportOpml()
    busy = false
    if (xml === null) {
      problem = 'Couldn’t export your sources. Try again.'
      return
    }
    exported = xml
    download('subscriptions.opml', xml)
  }

  async function copyExport() {
    if (exported === null) return
    try {
      await navigator.clipboard.writeText(exported)
      copied = true
    } catch {
      problem = 'Couldn’t copy. Check that the file saved instead.'
    }
  }

  /** "Followed 12 new feeds." and what was left out, in one line each. */
  function reportLines(r: OpmlImportReport): string[] {
    const lines = [
      r.added === 0 ? 'Nothing new to follow.' : `Followed ${plural(r.added, 'new feed')}.`,
    ]
    if (r.skipped > 0) {
      lines.push(`${plural(r.skipped, 'entry', 'entries')} already followed or not readable.`)
    }
    return lines
  }

  // Choosing "Follow" on an address in the bar is the same as pressing "Find
  // feeds" on it, so the sheet does not wait to be asked.
  onMount(() => {
    if (address.trim()) void find()
  })
</script>

<Sheet
  title="Follow something"
  size="large"
  sheetClass="add-sheet"
  onclose={() => feed.closeAdd()}
  onsubmit={submit}
>
  <SubTabs tabs={TABS} bind:value={() => tab, choose} label="How to follow it" />

  {#if tab === 'address'}
    <label class="field-label" for="follow-address">Web address</label>
    <div class="find">
      <input
        id="follow-address"
        class="field"
        placeholder="Paste a site or feed address"
        spellcheck="false"
        autocomplete="off"
        bind:value={address}
        use:focusOnMount
        oninput={() => {
          found = null
          problem = null
        }}
        onkeydown={(e) => {
          // With a modifier it is the sheet's main button instead.
          if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) void find()
        }}
      />
      <button
        class="btn btn-outline"
        disabled={!address.trim() || finding}
        onclick={() => void find()}
      >
        {finding ? 'Looking…' : 'Look up'}
      </button>
    </div>
    <p class="hint under">
      Any site’s address works: blogs, news, YouTube, Substack, Mastodon, GitHub.
    </p>
    <p class="hint under">
      No address to hand?
      <button class="link" onclick={browse}>Browse podcasts and feeds</button>
    </p>

    {#if found !== null}
      {#if found.length === 0}
        <p class="hint none">
          Nothing to follow at that address. Try the page’s own address or its RSS link.
        </p>
      {:else}
        <ul class="choices" role="radiogroup" aria-label="Sources found">
          {#each found as f (f.url)}
            <li>
              <label class="choice" class:on={chosen === f.url}>
                <input type="radio" name="found" value={f.url} bind:group={chosen} />
                <span class="text">
                  <b>{f.title || hostOf(f.url) || f.url}</b>
                  <small>{f.url}</small>
                </span>
              </label>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}

    {#if problem}<p class="error spaced">{problem}</p>{/if}
  {:else if tab === 'hackerNews'}
    <ul class="choices" role="radiogroup" aria-label="Which list">
      {#each HN_LISTS as l (l)}
        <li>
          <label class="choice" class:on={list === l}>
            <input
              type="radio"
              name="hn-list"
              value={l}
              checked={list === l}
              onchange={() => pickList(l)}
            />
            <span class="text">
              <b>{HN_LIST_LABELS[l]}</b>
              <small>{HN_LIST_NOTES[l]}</small>
            </span>
          </label>
        </li>
      {/each}
    </ul>

    <label class="field-label spaced" for="follow-points"> Fewest points </label>
    <input
      id="follow-points"
      class="field points"
      type="number"
      min="0"
      step="10"
      bind:value={minPoints}
    />
    {#if needsPoints}
      <p class="hint under">Enter a number of points to follow this list.</p>
    {/if}

    {#if problem}<p class="error spaced">{problem}</p>{/if}
  {:else if tab === 'mail'}
    <p class="hint lead">
      Read your newsletters here. They stay in Mail, and reading one marks it read there.
    </p>

    <ul class="senders">
      <li class="sender">
        <span class="who">
          <b>All newsletters</b>
          <small>All your newsletters, except senders you follow separately</small>
        </span>
        {#if allFollowed}
          <span class="hint following"><Icon name="tick" size={14} /> Following</span>
        {:else}
          <button
            class="btn btn-outline"
            disabled={following !== null}
            onclick={() => void followAll()}
          >
            {following === '*' ? 'Following…' : 'Follow'}
          </button>
        {/if}
      </li>
    </ul>

    {#if loadingSenders && senders === null}
      <Loading label="Looking through your mail…" />
    {:else if senders !== null && senders.length === 0}
      <EmptyState lead="No newsletters have arrived in the last 90 days." centred={false} />
    {:else if senders !== null}
      {#if senders.length > 8}
        <input
          class="field find-sender"
          type="search"
          placeholder="Search senders"
          aria-label="Search senders"
          bind:value={filter}
        />
      {/if}
      <ul class="senders">
        {#each shownSenders as s (s.email)}
          {@const done = s.followed || followedNow.has(s.email)}
          <li class="sender">
            <span class="who">
              <b>{s.name || s.email}</b>
              <small>{s.name ? `${s.email} · ` : ''}{plural(s.messages, 'message')}</small>
            </span>
            {#if done}
              <span class="hint following">
                <Icon name="tick" size={14} /> Following
              </span>
            {:else}
              <button
                class="btn btn-outline"
                disabled={following !== null}
                onclick={() => void followSender(s)}
              >
                {following === s.email ? 'Following…' : 'Follow'}
              </button>
            {/if}
          </li>
        {:else}
          <li class="hint none">Nobody matches “{filter.trim()}”.</li>
        {/each}
      </ul>
    {/if}

    {#if problem}<p class="error spaced">{problem}</p>{/if}
  {:else}
    <p class="hint lead">
      Moving from another reader? Choose its OPML file to follow the same sources.
      <InfoTip
        label="OPML"
        text="OPML is a file listing the sites and shows you follow. Most readers can export one."
      />
    </p>

    <div class="sheet-row top">
      <button class="btn btn-outline" disabled={busy} onclick={() => file?.click()}>
        <Icon name="upload" size={14} />
        {busy ? 'Reading…' : 'Choose an OPML file'}
      </button>
      <input
        class="vh"
        type="file"
        accept=".opml,.xml,text/xml,application/xml,text/x-opml"
        bind:this={file}
        onchange={(e) => void pickFile(e)}
      />
    </div>

    {#if report}
      <div class="report" role="status">
        {#each reportLines(report) as line (line)}
          <p>{line}</p>
        {/each}
      </div>
    {/if}

    <hr class="sep spaced" />

    <p class="hint lead">Or export everything you follow, to open in another reader.</p>
    <div class="sheet-row top">
      <button
        class="btn btn-outline"
        disabled={busy || feed.sources.length === 0}
        onclick={() => void exportFeeds()}
      >
        Export OPML
      </button>
      {#if exported !== null}
        <span class="hint">Saved as subscriptions.opml.</span>
        <button class="link" onclick={() => void copyExport()}>
          {copied ? 'Copied' : 'Didn’t save? Copy it instead'}
        </button>
      {/if}
    </div>

    {#if problem}<p class="error spaced">{problem}</p>{/if}
  {/if}

  {#snippet footer()}
    <span class="spacer"></span>
    {#if tab === 'address'}
      <button class="btn" onclick={() => feed.closeAdd()}>Cancel</button>
      <button
        class="btn btn-primary"
        disabled={!found?.some((f) => f.url === chosen) || busy}
        onclick={() => void followFound()}
      >
        {busy ? 'Following…' : 'Follow'}
      </button>
    {:else if tab === 'hackerNews'}
      <button class="btn" onclick={() => feed.closeAdd()}>Cancel</button>
      <button
        class="btn btn-primary"
        disabled={needsPoints || busy}
        onclick={() => void followHackerNews()}
      >
        {busy ? 'Following…' : 'Follow'}
      </button>
    {:else}
      <button class="btn btn-primary" onclick={() => feed.closeAdd()}>Done</button>
    {/if}
  {/snippet}
</Sheet>

<style>
  /* The tabs sit closer to what they choose than a page's sections do. */
  :global(.sheet.add-sheet .subtabs) {
    margin-bottom: var(--sp-4);
  }

  /* One height whichever tab is open: the sheet is centred, so a shorter tab
     would move the tabs from under the pointer. */
  :global(.sheet.add-sheet) {
    height: min(600px, calc(100dvh - var(--sp-10)));
  }
  /* A phone's sheet hangs from the top, so nothing moves there. */
  :global([data-phone] .sheet.add-sheet) {
    height: auto;
  }

  .spaced {
    margin-top: var(--sp-4);
  }
  .under {
    margin-top: var(--sp-2);
    font-size: var(--text-xs);
  }
  .lead {
    margin-bottom: var(--sp-3);
  }
  .none {
    margin-top: var(--sp-3);
    padding: var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
  }

  .find {
    display: flex;
    gap: var(--sp-2);
  }
  .points {
    width: 120px;
  }
  .find-sender {
    margin-bottom: var(--sp-2);
  }

  /* One choice to make from several: a radio and what it means, as a row. */
  .choices {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .choice:hover {
    background: var(--bg-hover);
  }
  .choice.on {
    background: var(--bg-active);
  }
  .choice input {
    flex: none;
    margin-top: 3px;
    accent-color: var(--accent);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .text b {
    font-size: var(--text-base);
    font-weight: 500;
  }
  .text small {
    overflow-wrap: anywhere;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    user-select: text;
  }

  .senders {
    display: flex;
    flex-direction: column;
    max-height: 300px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .sender {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
  }
  .sender:hover {
    background: var(--bg-hover);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .who b,
  .who small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who b {
    font-size: var(--text-base);
    font-weight: 500;
  }
  .who small {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .following {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }

  .sheet-row.top {
    margin-top: 0;
    flex-wrap: wrap;
  }
  .report {
    margin-top: var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    text-decoration: underline;
  }

  /* Visually hidden, still reachable: the real file input behind the button. */
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .choice {
    min-height: 52px;
    align-items: center;
  }
  :global([data-phone]) .choice input {
    width: 20px;
    height: 20px;
    margin-top: 0;
  }
  /* The counts are what a sender is chosen by, so they wrap rather than be cut. */
  :global([data-phone]) .who small {
    white-space: normal;
  }
  :global([data-phone]) .sender {
    min-height: 52px;
  }
  /* These are not a dialog's answers, which sit at the right: they start where
     the words above them do. */
  :global([data-phone]) .sheet-row.top {
    justify-content: flex-start;
  }
  :global([data-phone]) .find {
    flex-wrap: wrap;
  }
  :global([data-phone]) .find .field {
    flex: 1 1 100%;
  }
  :global([data-phone]) .find .btn {
    flex: 1 1 auto;
  }

  /* A link in a line of text is a button a finger can hit: tall by its
     padding, which does not move the lines. */
  :global([data-phone]) .link {
    padding: 7px 2px;
  }
</style>
