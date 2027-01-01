<script module lang="ts">
  /** At most this often, while somebody scrolls an article, is where they are written down. */
  const PLACE_EVERY_MS = 5_000
  /** A move smaller than this, of the page's height, is the same place: not written again. */
  const SAME_PLACE = 0.002
  /** Nearer the top or the end than these, an article opens at its top. */
  const RETURN_FROM = 0.02
  const RETURN_UNTIL = 0.98
  /** How long an article opened again is given to grow to its height to be taken back to its place. */
  const RETURN_WAIT_MS = 2_000

  /**
   * The open article's way to write down where it is read to, for a flush
   * (`app.onFlush`, registered once below: a hook cannot be taken back, and a
   * pane is mounted again and again). One pane is open at a time.
   */
  let flushPlace: (() => Promise<unknown>) | null = null
  let flushHooked = false
</script>

<script lang="ts">
  // The Feed's reading pane: one story, its action pane, and its body.
  //
  // The body is drawn the way `MailThread.svelte` draws a message, and for the
  // same reason: it is markup somebody else wrote, and the only safe place
  // for that is a frame that can run nothing and read nothing back. That frame
  // is in `StoryTabs.svelte`, with the sandbox rules and the reason for them,
  // and nowhere else: this component loads the whole body -- which says where
  // it came from, and whether an article has been fetched in full -- and hands
  // it down for the tab that is the body itself.
  //
  // An episode is the same pane with a different head: the show's artwork, the
  // length and how far along, over its tabs. What can be done with it as
  // something to hear -- play it, get the file, line it up -- is in the action
  // pane, as an article's Listen and Save are. What only makes sense for an
  // article is left off the episode's: there is no page to read aloud and no
  // article to fetch behind a recording.
  //
  // The tabs are the words: an episode's Notes, Transcript and Summary (an
  // article written from the transcript, which replaces the body and keeps the
  // show notes under it), an article's Article and Summary. What is not made
  // yet is offered there, as the service's background work, with how far along
  // it is. An article, for its part, can be saved as audio, and its Listen
  // then plays that recording.

  import { untrack } from 'svelte'
  import { feed, type LoadedBody } from '../../lib/feed/feed.svelte'
  import {
    alsoOn,
    distinctAuthor,
    hostOf,
    looksCutOff,
    plainText,
    scopeTitle,
    sourceLabel,
  } from '../../lib/feed/feed'
  import { mediaUrl } from '../../lib/api'
  import { askByVoice } from '../../lib/ui/action-pane.svelte'
  import { playEpisode } from '../../lib/player/episodes'
  import { player } from '../../lib/player/player.svelte'
  import { dateFormat } from '../../lib/format'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { openExternal } from '../../lib/shell/open-external'
  import { phone } from '../../lib/phone/phone.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { downloadLine, episodeProgress, formatDuration, workLine } from '../../lib/player/podcast'
  import { COLUMN_PX, minutesToRead, paneStyle } from '../../lib/feed/reading'
  // Named apart: `reading` is also what being read aloud is called.
  import { reading as readingPrefs } from '../../lib/feed/reading.svelte'
  import { app } from '../../lib/state.svelte'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { swipeBetween } from '../../lib/ui/swipe-between'
  import type { ContentRef, Story, StoryId } from '../../lib/types'
  import EpisodeActions from './EpisodeActions.svelte'
  import type { ActionPaneSpec } from '../../lib/ui/action-pane'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import ActionPane from '../ui/ActionPane.svelte'
  import { listening } from '../../lib/player/listen.svelte'
  import { onScreen } from '../player/on-screen.svelte'
  import Icon from '../ui/Icon.svelte'
  import ReadingSettings from './ReadingSettings.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import SourceSettings from './SourceSettings.svelte'
  import StoryTabs from './StoryTabs.svelte'

  let { story }: { story: Story } = $props()

  const source = $derived(feed.sourceOf(story))
  const sourceName = $derived(source ? sourceLabel(source.source) : '')
  const author = $derived(distinctAuthor(story, sourceName))
  const also = $derived(alsoOn(story, feed.sources))
  /** Where "Open original" leads: worth saying for a story whose source is a list of links. */
  const host = $derived(hostOf(story.url))
  const published = $derived.by(() => {
    const at = new Date(story.publishedAt)
    if (Number.isNaN(at.getTime())) return ''
    return dateFormat({
      weekday: 'short',
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      hour: 'numeric',
      minute: '2-digit',
    }).format(at)
  })

  // ── An episode ────────────────────────────────────────────────────────

  const media = $derived(story.media)
  const length = $derived(media?.durationMs ?? null)
  /** "Season 2 · Episode 5", for a show that numbers them. */
  const numbering = $derived.by(() => {
    const parts: string[] = []
    if (media?.season) parts.push(`Season ${media.season}`)
    if (media?.episode) parts.push(`Episode ${media.episode}`)
    return parts.join(' · ')
  })
  const progress = $derived(
    media ? episodeProgress(upnext.progressOf({ type: 'story', id: story.id }), length) : null,
  )
  /** The show's own picture, when the first refresh found one; its initials otherwise. */
  const artwork = $derived(source?.source.icon ? mediaUrl(source.source.icon) : null)
  let artBroken = $state(false)
  $effect(() => {
    void artwork
    artBroken = false
  })

  // ── What was said in it ───────────────────────────────────────────────

  // The files an episode or an article links are looked up as the story is
  // opened -- somebody may have put one in the trash since -- so the tabs offer
  // to make what is gone and never to read what is not there.
  $effect(() => {
    void upnext.checkLinks([story.files?.transcript, story.files?.audio, story.files?.summary])
  })

  // ── The body ──────────────────────────────────────────────────────────

  let body = $state<LoadedBody | null>(null)
  let failed = $state(false)
  /** Which story `body` belongs to, so a new one never shows under the old one's. */
  let shownFor = ''
  /** Counts loads, so one that was overtaken by a newer story is ignored when it lands. */
  let loads = 0

  /**
   * Whether the body is the telling of the episode and not the feed's own text:
   * what its Summary tab reads. The document says so when the service does; and
   * this window's own memory of having just written it says so before the body
   * has been loaded again to hear it from the document.
   */
  const telling = $derived(
    !!media && (body?.origin === 'transcript' || upnext.wroteFromTranscript(story.id)),
  )

  // Reload when the story changes -- or gains a body, which is what fetching
  // the full article does -- and once more when an extraction ends, since a
  // feed's excerpt that has just been replaced by the article does not change
  // `hasBody`: it was already true.
  //
  // Keyed on these values and not on `story` itself: the store replaces
  // its story objects whenever the list reloads, and a refresh that changed
  // nothing about this one is no reason to fetch its body again. The stamp is
  // the third: an article written from a transcript replaces the body of a
  // story that had one already.
  const storyId = $derived(story.id)
  const hasBody = $derived(story.hasBody)
  const expired = $derived(story.expired)
  const stamp = $derived(feed.bodyStamp(story.id))

  $effect(() => {
    const id = storyId
    void hasBody
    void stamp
    // The body is drawn for the window's theme and the reading settings as it
    // is loaded, so a change of theme (or of light and dark), or of how an
    // article is set, loads it again.
    void app.dark
    void app.frame
    void readingPrefs.settings
    if (feed.extracting) return
    const target = untrack(() => story)
    const mine = ++loads
    if (shownFor !== id) {
      body = null
      failed = false
    }
    if (expired) return
    // Untracked: whatever the store reads on the way to its first `await` is
    // not a reason to load this story again.
    untrack(() => feed.loadBody(target))
      .then((loaded) => {
        if (mine !== loads) return
        shownFor = id
        failed = loaded === null
        body = loaded
      })
      .catch(() => {
        if (mine !== loads) return
        shownFor = id
        failed = true
        body = null
      })
  })

  // ── Where it was read to ──────────────────────────────────────────────
  //
  // An article opens where it was left. How far down the page somebody got
  // is written down as a fraction (`scroll`, and `progress`, which only grows
  // and calls an article read at nine tenths): while they scroll, at most
  // every few seconds; as they leave it; and before the window goes. Opening
  // it again scrolls back there once the page has its height, unless they
  // scroll first. An article on its Article tab only -- an episode's notes
  // and transcript are not reading, nor is a summary the article -- and only
  // a page that scrolls. Heard through the page's own `scroll` event,
  // passive: a wheel listener would make WebKitGTK scroll on the main thread.

  /** The pane's scrolling box, while a story is drawn in it. */
  let scroller = $state<HTMLElement | null>(null)
  /** Where to take the open article back to, until it has been, or it is given up. */
  let returnTo = $state.raw<{ id: StoryId; fraction: number } | null>(null)
  /** An article with a page to be at: not an episode, nor a story whose text is gone. */
  const readable = $derived(!media && !story.expired)

  if (!flushHooked) {
    flushHooked = true
    app.onFlush(() => flushPlace?.() ?? Promise.resolve())
  }

  /** Whether the Article tab is the one showing (`StoryTabs` draws the tabs). */
  function articleShowing(node: HTMLElement): boolean {
    return node.querySelector('[role="tab"][data-tab="article"][aria-selected="true"]') !== null
  }

  /** How far down `node` is, 0 to 1, or `null` when it does not scroll. */
  function fractionOf(node: HTMLElement): number | null {
    const range = node.scrollHeight - node.clientHeight
    if (range <= 0) return null
    return Math.min(1, Math.max(0, node.scrollTop / range))
  }

  /**
   * Follow article `id`'s place in `node` until it is left: written down as
   * it moves, and looked up to go back to. Answers what leaving does.
   */
  function followPlace(node: HTMLElement, id: StoryId): () => void {
    const what: ContentRef = { type: 'story', id }
    /** Where it is now, and where it was last written down (or the record says it was). */
    let at: number | null = null
    let sent: number | null = null
    let sentAt = 0
    let timer: ReturnType<typeof setTimeout> | null = null
    let scrolled = false
    let left = false

    const send = (): Promise<unknown> => {
      if (timer) clearTimeout(timer)
      timer = null
      if (at === null || (sent !== null && Math.abs(at - sent) < SAME_PLACE)) {
        return Promise.resolve()
      }
      sent = at
      sentAt = Date.now()
      return upnext.report({ what, mode: 'read', scroll: at, progress: at })
    }

    const onScroll = () => {
      // They got there first: where it was left is not where they are going.
      scrolled = true
      if (returnTo?.id === id) returnTo = null
      if (!articleShowing(node)) return
      const f = fractionOf(node)
      if (f === null) return
      at = f
      if (timer) return
      const wait = sentAt + PLACE_EVERY_MS - Date.now()
      if (wait <= 0) void send()
      else timer = setTimeout(() => void send(), wait)
    }
    node.addEventListener('scroll', onScroll, { passive: true })
    flushPlace = send

    void upnext.lookup(what).then((stored) => {
      const f = stored?.scroll
      if (left || f === null || f === undefined || !Number.isFinite(f)) return
      sent ??= f
      if (!scrolled && f > RETURN_FROM && f < RETURN_UNTIL) returnTo = { id, fraction: f }
    })

    return () => {
      left = true
      node.removeEventListener('scroll', onScroll)
      if (flushPlace === send) flushPlace = null
      if (returnTo?.id === id) returnTo = null
      // The box may be out of the page by now: what it last said is the place.
      void send()
    }
  }

  $effect(() => {
    const node = scroller
    const id = storyId
    if (!node || !readable) return
    return untrack(() => followPlace(node, id))
  })

  // Back to where it was left, once the article's frame has its height. It
  // is sized from the document as it is drawn (`StoryTabs`), a moment after
  // the body arrives, so it is looked for frame by frame -- for a couple of
  // seconds, and then not.
  $effect(() => {
    const target = returnTo
    const node = scroller
    if (!target || !node || target.id !== storyId || body === null) return
    const until = Date.now() + RETURN_WAIT_MS
    let frame = 0
    const look = () => {
      if (returnTo !== target) return
      const sized = !!node.querySelector<HTMLElement>('[role="tabpanel"] iframe')?.style.height
      const range = node.scrollHeight - node.clientHeight
      if (sized && range > 0 && articleShowing(node)) {
        // Taken before the scroll it makes is heard, so it is not their own.
        returnTo = null
        node.scrollTop = Math.round(target.fraction * range)
      } else if (Date.now() < until) {
        frame = requestAnimationFrame(look)
      } else {
        returnTo = null
      }
    }
    frame = requestAnimationFrame(look)
    return () => cancelAnimationFrame(frame)
  })

  // ── What can be done with it ──────────────────────────────────────────

  /** Only a web story has an article to fetch, and only when what is here is short of it. */
  const canFetch = $derived(
    story.url !== '' &&
      !story.mailMessage &&
      !story.media &&
      !story.expired &&
      (!story.hasBody || (body !== null && looksCutOff(body.html))),
  )

  // ── How it is set ─────────────────────────────────────────────────────

  /**
   * Whether the reading settings apply: not to a newsletter, which is mail's
   * own document (`feed.loadBody`), nor to a story whose text is gone.
   */
  const restyles = $derived(!story.mailMessage && !story.expired)
  let readingOpen = $state(false)
  // Never carried to the next story, nor left open over one it does not
  // apply to -- where it would come back, uninvited, at the next article.
  $effect(() => {
    void storyId
    readingOpen = false
  })
  $effect(() => {
    if (!restyles) readingOpen = false
  })
  /** The page the settings chose, around the frame as well as in it. */
  const pane = $derived(restyles ? paneStyle(readingPrefs.settings) : '')
  /** How wide the column may grow; a phone's is the screen. */
  const columnPx = $derived(phone.on ? null : COLUMN_PX[readingPrefs.settings.width])

  // ── What the page said about it ───────────────────────────────────────

  /**
   * Who wrote it, from the page the article was read from, when the feed did
   * not say: the feed's own author, when there is one, is the one shown.
   */
  const pageByline = $derived.by(() => {
    const named = body?.byline?.trim() ?? ''
    if (!named || author) return ''
    return named.toLowerCase() === sourceName.trim().toLowerCase() ? '' : named
  })
  /**
   * What the publication calls itself, beside its address unless it is the
   * source's own name. Never in place of the address: a page names itself
   * whatever it likes, and the address is where it really came from.
   */
  const site = $derived.by(() => {
    const named = body?.site?.trim() ?? ''
    return named && named.toLowerCase() !== sourceName.trim().toLowerCase() ? named : ''
  })
  /** "6 min read", for an article long enough for it to be worth saying. */
  const minutes = $derived(!media && body ? minutesToRead(plainText(body.html)) : null)

  /** Stories put on the Library's shelf this session, so the button can say so. */
  let shelved = $state<Set<string>>(new Set())

  async function addToLibrary() {
    const item = await feed.addToLibrary(story.id)
    if (item) shelved = new Set([...shelved, story.id])
  }

  // ── Keeping it in Practice ────────────────────────────────────────────

  /**
   * The whole story: its body is in a frame nothing can be read out of, so
   * there is no selection to take. The title and the summary, or the text
   * itself for a story that came with no summary.
   */
  function keepStory() {
    const headline = story.title.trim()
    const text = story.summary.trim() || (body && shownFor === story.id ? plainText(body.html) : '')
    void practice.keep([headline, text].filter(Boolean).join('\n\n'), {
      label: headline || host || 'a story in the Feed',
      link: { type: 'story', id: story.id },
    })
  }

  // ── Saving it as audio ─────────────────────────────────────────────────
  //
  // Listen -- reading it aloud now -- is the pane's listen slot, which plays
  // the recording instead once there is one. Saving it as a recording in
  // Files is rarer, so it is in the ⋯ menu; how far it has got is a status
  // line under the title.

  const audioWork = $derived(upnext.workFor({ story: story.id }, 'audio'))
  const savingAudio = $derived(!!audioWork && audioWork.state !== 'failed')
  const audioFailed = $derived(audioWork?.state === 'failed')
  /** Saved already: its recording plays from the pane's listen slot. */
  const hasAudio = $derived(upnext.linkedFile(story.files?.audio) !== null)
  const canSaveAudio = $derived(!story.media && !story.expired && !hasAudio)

  let settings = $state(false)

  // ── Hearing it, and lining it up ──────────────────────────────────────

  const ref = $derived<ContentRef>({ type: 'story', id: story.id })
  const queued = $derived(upnext.isQueued(ref))
  const played = $derived(!!upnext.progressOf(ref)?.finished)
  const started = $derived.by(() => {
    const at = upnext.progressOf(ref)
    return !!at && !at.finished && (at.positionMs ?? 0) > 0
  })
  const current = $derived(player.isCurrent(ref))
  const playing = $derived(player.isPlaying(ref))
  /** "Play", "Pause", or "Resume" for one that was left part way. */
  const playWord = $derived(playing ? 'Pause' : current || started ? 'Resume' : 'Play')

  const downloaded = $derived(!!story.files?.media)
  const download = $derived(upnext.downloadOf(story.id))
  const downloading = $derived(download?.state === 'downloading' || download?.state === 'waiting')
  const downloadFailed = $derived(download?.state === 'failed')

  // A phone's bar has play and pause for this, so the strip over it steps
  // aside while this is what plays (`PhoneStrip`).
  $effect(() => {
    if (!phone.on || !(story.media ? downloaded : hasAudio)) return
    onScreen.what = ref
    return () => (onScreen.what = null)
  })

  function toggleQueued() {
    if (queued) void upnext.removeFor(ref)
    else void upnext.add(ref)
  }

  // ── What can be done with it ──────────────────────────────────────────
  //
  // One strip for an article and an episode (`ActionPane`), the slots the
  // same in both. The listen slot is how it is heard: an article read aloud,
  // or the recording it was saved as; an episode played, or fetched first.
  // The main one is what is likeliest wanted: an article is kept (the star),
  // and an episode is lined up in Up Next, which is what a podcast app's
  // episode is opened for -- keeping one past its age is rarer and is the
  // first of the rest.

  /** Where the way back goes: what the list was called. */
  const listName = $derived(scopeTitle(feed.scope, feed.sources, feed.kind))

  /** A pointer's keys are in the label, as they were on the old buttons; a phone has none. */

  const thisStory = $derived({ type: 'story' as const, storyId: story.id })
  const hearing = $derived(listening.isReading(thisStory))
  const preparing = $derived(hearing && listening.state === 'preparing')

  const listenAction = $derived.by((): TopBarAction | null => {
    if (story.media) {
      if (downloaded) {
        return {
          id: 'listen',
          label: playWord,
          icon: playing ? 'pause' : 'play',
          on: playing || undefined,
          run: () => playEpisode(story),
        }
      }
      return {
        id: 'listen',
        label: downloading
          ? `${downloadLine(download)}. Cancel the download`
          : downloadFailed
            ? `Download failed${download?.error ? `: ${download.error}` : ''}. Try again`
            : 'Download',
        icon: downloading ? 'close' : 'download',
        busy: downloading,
        run: () =>
          downloading ? void upnext.cancelDownload(story.id) : void upnext.download(story.id),
      }
    }
    if (hasAudio) {
      return {
        id: 'listen',
        label: playing ? 'Pause saved audio' : 'Play saved audio',
        icon: playing ? 'pause' : 'play',
        on: playing || undefined,
        run: () => playEpisode(story),
      }
    }
    if (!listening.available || story.expired) return null
    return {
      id: 'listen',
      label: hearing
        ? preparing
          ? 'Preparing to read aloud. Stop'
          : 'Stop reading aloud'
        : 'Listen',
      icon: hearing ? 'stop' : 'play',
      on: hearing || undefined,
      busy: preparing || undefined,
      run: () =>
        hearing
          ? listening.stop()
          : void listening.start(thisStory, story.title.trim() || 'Untitled'),
    }
  })

  const saveAction = $derived<TopBarAction>({
    id: 'save',
    label: story.saved ? 'Unsave' : 'Save',
    icon: 'star',
    on: story.saved,
    run: () => void feed.toggleSaved(story.id),
  })
  const queueAction = $derived<TopBarAction>({
    id: 'upnext',
    label: queued ? 'Remove from Up Next' : 'Add to Up Next',
    icon: 'queue-add',
    on: queued,
    run: toggleQueued,
  })
  const readAction = $derived<TopBarAction>({
    id: 'read',
    label: story.read ? 'Mark unread' : 'Mark read',
    shortcut: story.read ? 'feed:unread' : 'feed:read',
    icon: 'tick',
    run: () => void feed.toggleRead(story.id),
  })
  const playedAction = $derived<TopBarAction>({
    id: 'played',
    label: played ? 'Mark unplayed' : 'Mark played',
    icon: 'tick',
    on: played,
    run: () => void upnext.markFinished(ref, !played),
  })

  function moreItems(): MenuItem[] {
    const items: (MenuItem | false)[] = [
      // An episode has Played among the actions; whether it is read, as a
      // story in the list, is here.
      !!story.media && {
        label: story.read ? 'Mark unread' : 'Mark read',
        icon: 'tick',
        run: () => void feed.toggleRead(story.id),
      },
      !!story.discussionUrl && {
        label: 'Open discussion',
        icon: 'people',
        run: () => void feed.openDiscussion(story.id),
      },
      canFetch && {
        label: feed.extracting ? 'Fetching…' : 'Fetch the full article',
        icon: 'globe',
        disabled: feed.extracting,
        run: () => void feed.fetchFullArticle(story.id),
      },
      canSaveAudio && SEP,
      canSaveAudio &&
        (savingAudio
          ? { label: workLine(audioWork), icon: 'volume', disabled: true }
          : {
              label: audioFailed ? 'Couldn’t save as audio. Try again' : 'Save as audio',
              icon: 'volume',
              run: () => void upnext.renderAudio(story.id),
            }),
      // The strip opens the player, and is away while this plays.
      phone.on &&
        current &&
        (story.media ? downloaded : hasAudio) && {
          label: 'Now playing',
          icon: 'volume',
          run: () => (player.expanded = true),
        },
      !!story.media &&
        downloaded && {
          label: 'Remove download',
          icon: 'trash',
          run: () => void upnext.removeDownload(story.id),
        },
      restyles && SEP,
      restyles && {
        label: 'Reading settings',
        icon: 'text-size',
        run: () => (readingOpen = true),
      },
      !!source && SEP,
      !!source && {
        label: 'Source settings…',
        icon: 'settings',
        run: () => (settings = true),
      },
    ]
    return tidyMenu(items)
  }

  // ── The one before and after ──────────────────────────────────────────
  //
  // On a phone the list is out of sight, so the top bar steps through it, and
  // so does a drag across the heading. Not the body: its frame takes its own
  // touches. Only for a story that is in the list.

  const place = $derived(feed.visible.findIndex((s) => s.id === story.id))
  const hasPrev = $derived(place > 0)
  const hasNext = $derived(place >= 0 && (place < feed.visible.length - 1 || !!feed.next))

  // The page says its own name in large type, so the bar has no title.
  // Closing clears the store's story a moment before this page is gone.
  inTopBar(() =>
    feed.story === null
      ? null
      : {
          back: { label: listName, run: () => feed.close() },
          step:
            place < 0
              ? undefined
              : {
                  prev: { label: 'Previous story', run: () => feed.move(-1), disabled: !hasPrev },
                  next: { label: 'Next story', run: () => feed.move(1), disabled: !hasNext },
                },
        },
  )

  const actionSpec = $derived<ActionPaneSpec>({
    back: phone.on ? undefined : { label: 'Back to the list', run: () => feed.close() },
    listen: listenAction,
    main: story.media ? queueAction : saveAction,
    // Kept or queued with one press and taken back with another.
    plain: true,
    voice: askByVoice(),
    actions: [
      story.media ? saveAction : readAction,
      story.media ? playedAction : queueAction,
      app.canShow('library') && {
        id: 'library',
        label: shelved.has(story.id) ? 'In the Library' : 'Add to Library',
        icon: 'book',
        disabled: shelved.has(story.id),
        run: () => void addToLibrary(),
      },
      app.canShow('practice') && {
        id: 'keep',
        label: 'Keep in Practice',
        icon: 'flashcards',
        run: keepStory,
      },
      {
        id: 'delete',
        label: 'Delete',
        icon: 'trash',
        danger: true,
        run: () => void feed.deleteStories([story.id], { advance: !phone.on }),
      },
      !!story.url && {
        id: 'original',
        label: 'Open original',
        icon: 'link',
        run: () => void feed.openOriginal(story.id),
      },
      !story.expired && {
        id: 'summarise',
        label: 'Summarize',
        icon: 'sparkle',
        run: () => void feed.summarise(story.id),
      },
    ],
    more: moreItems,
  })
</script>

<article class="story">
  <!-- A phone's pane floats at the foot of the page, below. -->
  {#if !phone.on}
    <!-- What the reading settings hang from: the popover is placed under it. -->
    <div class="anchor">
      <ActionPane spec={actionSpec} label="Actions for this story" />
      {#if readingOpen && restyles}
        <ReadingSettings onclose={() => (readingOpen = false)} />
      {/if}
    </div>
  {/if}

  {#key story.id}
    <div class="scroll" style={pane} bind:this={scroller}>
      <div class="column" style:max-width={columnPx ? `${columnPx}px` : null}>
        <header
          class="subject-block"
          use:swipeBetween={{
            next: hasNext ? () => feed.move(1) : null,
            prev: hasPrev ? () => feed.move(-1) : null,
          }}
        >
          <div class="head">
            {#if media}
              <span class="art" class:pictured={artwork && !artBroken}>
                {#if artwork && !artBroken}
                  <img
                    src={artwork}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    onerror={() => (artBroken = true)}
                  />
                {:else if source}
                  <SourceIcon source={source.source} size={phone.on ? 72 : 88} />
                {/if}
              </span>
            {/if}
            <div class="head-text">
              <h1>{story.title.trim() || host || 'Untitled'}</h1>
              <p class="meta dotted">
                {#if source}
                  <span class="from">
                    <SourceIcon source={source.source} size={18} />
                    {sourceName}
                  </span>
                {/if}
                {#if author || pageByline}
                  <span>{author || pageByline}</span>
                {/if}
                {#if published}
                  <span>{published}</span>
                {/if}
                {#if length}
                  <span>{formatDuration(length)}</span>
                {/if}
                {#if numbering}
                  <span>{numbering}</span>
                {/if}
                {#if minutes}
                  <span>{minutes} min read</span>
                {/if}
                {#if site && !media}
                  <span>{site}</span>
                {/if}
                {#if host && !media}
                  <span class="host" title={story.url}>{host}</span>
                {/if}
              </p>
              {#if also.length > 0}
                <p class="also">
                  <span>Also on</span>
                  {#each also as place, i (i)}
                    {#if i > 0}<span class="sep">·</span>{/if}
                    {#if place.url}
                      <button class="link" onclick={() => void openExternal(place.url)}>
                        {place.name}
                      </button>
                    {:else}
                      <b>{place.name}</b>
                    {/if}
                    {#if place.detail}<span>{place.detail}</span>{/if}
                  {/each}
                </p>
              {/if}
            </div>
          </div>

          {#if media || savingAudio}
            <!-- Only how far along it is: what to do is in the action pane. -->
            <div class="episode">
              <EpisodeActions {story} />
              {#if savingAudio}
                <span class="status" role="status">
                  <Icon name="volume" size={15} />
                  {workLine(audioWork)}
                </span>
              {/if}
              {#if progress}
                <div class="along">
                  <div
                    class="bar"
                    role="progressbar"
                    aria-label="How much has been played"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow={Math.round(progress.fraction * 100)}
                  >
                    <span style:width="{progress.fraction * 100}%"></span>
                  </div>
                  <span class="along-label">{progress.label}</span>
                </div>
              {/if}
            </div>
          {/if}
        </header>

        <div class="reading">
          {#if story.expired}
            <p class="loading">
              Jatayu removed this old story’s text to save space. Try the original.
            </p>
          {:else}
            <StoryTabs {story} {body} {failed} {telling} onsettings={() => (settings = true)} />
          {/if}
        </div>
      </div>
    </div>
  {/key}
  {#if phone.on}
    <ActionPane spec={actionSpec} label="Actions for this story" />
  {/if}
</article>

{#if settings && source}
  <SourceSettings source={source.source} onclose={() => (settings = false)} />
{/if}

{#if readingOpen && phone.on && restyles}
  <ReadingSettings onclose={() => (readingOpen = false)} />
{/if}

<style>
  /* Saving it as audio, while it is being made: words, not a button. */
  .status {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .story {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  /* What the reading settings hang from: the popover is placed under the pane. */
  .anchor {
    position: relative;
    flex: none;
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  /* A measure to read at: an article across a wide window is a line too long
     for the eye to find the next one. */
  .column {
    width: 100%;
    max-width: 780px;
    margin-inline: auto;
  }

  .subject-block {
    padding: var(--sp-5) var(--sp-6) var(--sp-2);
  }
  h1 {
    margin: 0;
    font-size: var(--text-2xl);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-tight);
    overflow-wrap: anywhere;
    user-select: text;
  }
  /* An episode's artwork beside its title; an article has no picture, and the
     text takes the whole width. */
  .head {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-4);
  }
  .head-text {
    flex: 1;
    min-width: 0;
  }
  .art {
    flex: none;
    display: flex;
    width: 88px;
    height: 88px;
    overflow: hidden;
    border-radius: var(--radius-lg);
  }
  /* A source's round mark in a square hairline was a circle in a box. */
  .art.pictured {
    box-shadow: inset 0 0 0 1px var(--border);
  }
  .art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .episode {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: var(--sp-4);
  }
  .along {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    max-width: 360px;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .bar {
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }
  .along-label {
    flex: none;
  }
  .meta,
  .also {
    margin: 6px 0 0;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .also {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .also b {
    font-weight: 600;
    color: var(--fg-muted);
  }
  .from {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-muted);
    font-weight: 500;
  }
  .host {
    color: var(--fg-subtle);
  }
  /* A small round dot between the facts, drawn rather than typed: the
     middle-dot glyph sits on whatever baseline the font gives it. */
  .sep {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.6;
    font-size: 0;
  }

  .reading {
    padding: var(--sp-2) var(--sp-6) var(--sp-8);
  }
  .loading {
    padding: var(--sp-3) 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .link {
    color: var(--accent);
    text-decoration: underline;
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .subject-block {
    padding: var(--sp-4) var(--sp-4) var(--sp-2);
  }
  :global([data-phone]) h1 {
    font-size: var(--text-lg);
  }
  :global([data-phone]) .art {
    width: 72px;
    height: 72px;
  }
  :global([data-phone]) .head {
    gap: var(--sp-3);
  }
  :global([data-phone]) .reading {
    padding: var(--sp-2) var(--sp-3) var(--sp-8);
  }

  /* The facts wrap often here, and a wrapped line would leave a dot dangling
     at its end: the gap alone separates them. */
  :global([data-phone]) .sep {
    display: none;
  }

  :global([data-phone]) .link {
    padding: 7px 2px;
  }
  /* Scrolled to its end, the last of it stands clear of the floating bar. */
  :global([data-phone]) .scroll::after {
    content: '';
    display: block;
    height: var(--fab-clear);
  }
</style>
