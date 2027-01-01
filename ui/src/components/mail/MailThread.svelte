<script lang="ts">
  // The messages in an open thread: every earlier one a single line of who
  // said what, the newest open on a card, each open body in its own reused
  // `<iframe sandbox srcdoc>` -- see `mailview.ts`'s `bodyDocument`/`loadBody`
  // for what goes in it, and `renderBody` for how it is drawn.
  //
  // The sandbox is exactly `allow-popups allow-popups-to-escape-sandbox`,
  // nowhere else in this component or its caller, and it stays that way:
  // `allow-scripts` would let a message run code in this window's process;
  // `allow-same-origin` would let this window read the message back out
  // again, which is the one permission a "never trust the message" design
  // exists to withhold. A link inside a message still has to *open*
  // something -- `allow-popups` plus letting it escape the sandbox is what
  // lets that link become an ordinary new tab rather than dead text.

  import { onDestroy, untrack } from 'svelte'
  import { api, isMock } from '../../lib/api'
  import { APPS } from '../../lib/apps'
  import {
    firstName,
    formatAddresses,
    isCurrentInviteResponse,
    messageEmails,
    inviteIsCancelled,
    isBulkCategory,
    messageDateLabel,
    peopleLine,
    remoteImagesAllowed,
    snippetText,
    threadListDate,
  } from '../../lib/mail/mail'
  import * as mailApi from '../../lib/mail/mail-api'
  import { mail } from '../../lib/mail/mail.svelte'
  import {
    applyPlatformOrigin,
    bodyDocument,
    draftDocument,
    loadBody,
    mockPartUrl,
    partIdentifier,
    partUrl,
    renderBody,
    type RenderedBody,
  } from '../../lib/mail/mailview'
  import { measureBody, readPictures, type PictureSizes } from '../../lib/mail/mailheight'
  import { formatInstantTime, humanBytes, longDate, plural } from '../../lib/format'
  import { isoDate } from '../../lib/time'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { files } from '../../lib/files/files.svelte'
  import { saveWord, sharesFiles } from '../../lib/files/handoff'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, type MenuItem } from '../../lib/ui/menu'
  import { notify } from '../../lib/ui/notify.svelte'
  import { listening } from '../../lib/player/listen.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { splitQuoted } from '../../lib/mail/mailwrite'
  import type {
    Draft,
    FileEntry,
    MailAddress,
    MailAttachment,
    MailMessageDetail,
    RemoteImageAllowances,
  } from '../../lib/types'
  import AttachmentViewer from './AttachmentViewer.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import MailQuickReplies from './MailQuickReplies.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  interface Props {
    messages: MailMessageDetail[]
    expanded: Set<string>
    /** Replies on their way, or sent and not synced back yet: drawn open
     *  after the messages, as the messages they are about to be. */
    sending?: Draft[]
    /** Rows for a message's sender -- what right-clicking their name offers,
     *  and what the open message's menu ends with. */
    senderMenu?: (message: MailMessageDetail) => MenuItem[]
  }
  let { messages, expanded, sending = [], senderMenu }: Props = $props()

  /** What a reply on its way says about itself. */
  function sendingWord(draft: Draft): string {
    if (draft.state.type === 'sent') return 'Sent'
    return draft.sendError ? 'Trying again…' : 'Sending…'
  }

  /** A reply's own words, as the frame draws them: without the quote under
   *  them, which the message it answers is already above to read. */
  function sendingBody(draft: Draft): RenderedBody {
    return renderBody(draftDocument(splitQuoted(draft.bodyHtml).own), {
      dark,
      frame: app.frame,
      showHistory: false,
      subject: draft.subject,
      imagesHidden: false,
    })
  }

  /** A reply's attachments that are files, not pictures in its words. */
  function sendingFiles(draft: Draft): Draft['attachments'] {
    // A picture's own entry is the last with its blob; one before it is the
    // same bytes attached as a file as well (`MailCompose`'s `pictureEntries`).
    const last = new Map<string, number>()
    draft.attachments.forEach((a, i) => {
      if (draft.bodyHtml.includes(`data-blob="${a.blob}"`)) last.set(a.blob, i)
    })
    const pictures = new Set(last.values())
    return draft.attachments.filter((_, i) => !pictures.has(i))
  }

  /** Fetching state for a part left `available: false` -- keyed by
   *  `${messageId}:${index}`, so two chips never share one spinner. */
  let fetching = $state<Set<string>>(new Set())

  function attachmentKey(messageId: string, index: number): string {
    return `${messageId}:${index}`
  }

  async function download(messageId: string, attachment: MailAttachment) {
    const key = attachmentKey(messageId, attachment.index)
    fetching = new Set([...fetching, key])
    try {
      const updated = await mailApi.fetchAttachment(messageId, attachment.index)
      const message = messages.find((m) => m.id === messageId)
      if (message) {
        message.attachments = message.attachments.map((a) =>
          a.index === updated.index ? updated : a,
        )
      }
    } catch (e) {
      await handle(e)
    } finally {
      fetching = new Set([...fetching].filter((k) => k !== key))
    }
  }

  /** Save a part that is already here, and say so on its chip for a moment.
   *  `saved` holds the same keys `fetching` does. Answers whether it was. */
  let saved = $state<Set<string>>(new Set())

  async function save(message: MailMessageDetail, attachment: MailAttachment): Promise<boolean> {
    const identifier = partIdentifier(attachment)
    const url =
      partUrl(message.id, identifier) ??
      mockPartUrl(attachment.mimeType, `${message.id}:${attachment.index}`)
    if (!url) return false
    const key = attachmentKey(message.id, attachment.index)
    fetching = new Set([...fetching, key])
    try {
      const done = await mailApi.saveAttachment(
        url,
        message.id,
        identifier,
        attachment.filename || 'attachment',
      )
      if (done) {
        saved = new Set([...saved, key])
        setTimeout(() => (saved = new Set([...saved].filter((k) => k !== key))), 2500)
      }
      return done
    } catch (e) {
      await handle(e)
      return false
    } finally {
      fetching = new Set([...fetching].filter((k) => k !== key))
    }
  }

  /** Which parts are being saved to Files, by the same keys as `fetching`. */
  let filing = $state<Set<string>>(new Set())

  /**
   * Keep a part that is already here in Files, as a file of its own that
   * outlives the message, and say so with a way to go and look at it. The
   * part is named the way its address is (`partIdentifier`), which is what
   * the service looks it up by. Answers whether it was saved.
   */
  async function saveToFiles(
    message: MailMessageDetail,
    attachment: MailAttachment,
  ): Promise<boolean> {
    const key = attachmentKey(message.id, attachment.index)
    if (filing.has(key)) return false
    filing = new Set([...filing, key])
    try {
      const file = await api.saveMailPartToFiles(message.id, partIdentifier(attachment))
      notify.success(`Saved ${file.name} to Files`, {
        action: { label: 'Open', run: () => void showInFiles(file) },
      })
      return true
    } catch (e) {
      await handle(e)
      return false
    } finally {
      filing = new Set([...filing].filter((k) => k !== key))
    }
  }

  /** Go to the Files app with `file` picked out: in the folder it is in, or
   *  among the encrypted files, which have no folder. */
  async function showInFiles(file: FileEntry) {
    if (handedOver('files', `show:${file.id}`)) return
    if (!(await app.goTo('files'))) return
    if (file.storage.kind === 'plain') {
      const slash = file.storage.path.lastIndexOf('/')
      files.openFolder(slash < 0 ? '' : file.storage.path.slice(0, slash))
    } else {
      files.setView('encrypted')
    }
    // Picked out, and described in the inspector.
    files.select(file.id)
  }

  /** The attachment open in the viewer, by message and place in its parts. */
  let viewing = $state<{ messageId: string; index: number } | null>(null)

  // Another thread opened while the viewer was up: it goes with the message
  // it was opened on, and must not come back by itself when that is.
  $effect(() => {
    const open = viewing
    if (open && !messages.some((m) => m.id === open.messageId)) viewing = null
  })

  /** What the viewer steps through: a message's attachments that are here
   *  and can be looked at. */
  function viewable(message: MailMessageDetail): MailAttachment[] {
    return message.attachments.filter((a) => a.available && a.preview)
  }

  type LoadedBody = { html: string; imagesHidden: boolean }
  let bodies = $state<Map<string, LoadedBody | 'loading' | 'error'>>(new Map())

  /** How many bodies of messages no longer in the pane are kept, so `k` back
   *  to the thread before draws at once. The rest go: this component lives as
   *  long as Mail does, a whole day in a window of its own. */
  const KEPT_BODIES = 24

  // Bodies of threads left behind, beyond the last `KEPT_BODIES`, are let go
  // -- the oldest first. `bodies` untracked: a load is no reason to look.
  $effect(() => {
    const here = new Set(messages.map((m) => m.id))
    untrack(() => {
      const others = [...bodies.keys()].filter((id) => !here.has(id))
      if (others.length <= KEPT_BODIES) return
      const drop = new Set(others.slice(0, others.length - KEPT_BODIES))
      bodies = new Map([...bodies].filter(([id]) => !drop.has(id)))
    })
  })

  /**
   * Each body as drawn, by what drawing it depends on -- the theme, whether
   * its history is open, the subject it is folded against -- so the thread
   * read afresh after a sync pass, which hands over new copies of the same
   * messages, does not run every open body through `renderBody` again. Kept
   * with the loaded body itself, so it goes when that does; a few looks each.
   * Anything `renderBody` comes to depend on belongs in the key.
   */
  const views = new WeakMap<LoadedBody, Map<string, RenderedBody>>()

  function viewOf(loaded: LoadedBody, subject: string, showHistory: boolean): RenderedBody {
    const frame = app.frame
    const key = `${dark ? 1 : 0}|${frame.card}|${frame.text}|${showHistory ? 1 : 0}|${subject}`
    let seen = views.get(loaded)
    if (!seen) {
      seen = new Map()
      views.set(loaded, seen)
    }
    const drawn = seen.get(key)
    if (drawn) return drawn
    const view = renderBody(loaded.html, {
      dark,
      frame,
      showHistory,
      subject,
      imagesHidden: loaded.imagesHidden,
    })
    if (seen.size >= 4) seen.delete(seen.keys().next().value as string)
    seen.set(key, view)
    return view
  }
  /** The messages whose folded history has been opened by hand. */
  let historyOpen = $state<Set<string>>(new Set())
  /** The messages whose full addresses have been asked for. */
  let detailsOpen = $state<Set<string>>(new Set())

  function flip(set: Set<string>, id: string): Set<string> {
    const next = new Set(set)
    if (!next.delete(id)) next.add(id)
    return next
  }

  /** The address (or whole address list) just copied, for the tick on the
   *  button that did it. */
  let copied = $state<string | null>(null)
  let copyTimer: ReturnType<typeof setTimeout> | null = null
  onDestroy(() => {
    if (copyTimer) clearTimeout(copyTimer)
  })

  async function copyText(key: string, text: string) {
    try {
      // First, in the press itself: an iPhone's webview refuses a clipboard
      // write made after the handler has returned.
      await navigator.clipboard.writeText(text)
      // A phone copies from a menu, which is gone: there is no button left to
      // show that it worked.
      if (phone.on) notify.success('Addresses copied', { key: 'mail-copy-address' })
      copied = key
      if (copyTimer) clearTimeout(copyTimer)
      copyTimer = setTimeout(() => {
        copied = null
        copyTimer = null
      }, 1600)
    } catch {
      notify.error('Couldn’t copy the addresses.', { key: 'mail-copy-address' })
    }
  }

  /** One-off "Show images" grants this session -- see `mail-api.ts`'s
   *  `allowRemoteImages`; the standing list below is what "Always from
   *  sender/domain" actually joins. */
  let oneOff = $state<Set<string>>(new Set())
  let allowances = $state<RemoteImageAllowances | null>(null)
  /** The messages whose sender has been asked about this session, so a body
   *  that comes back with its pictures still hidden is not asked about again. */
  const asked = new Set<string>()
  /** The messages whose pictures an established company's name allows: only the
   *  mock needs this, since the real service answers it in the body itself. */
  const companies = new Set<string>()

  void mailApi
    .listRemoteImageAllowances()
    .then((r) => (allowances = r))
    .catch(() => {})

  const dark = $derived(app.dark)

  function senderName(message: MailMessageDetail, own: ReadonlySet<string>): string {
    if (own.has(message.from.email.toLowerCase())) return 'Me'
    // An automated sender goes by the whole of what it is called.
    const automated = isBulkCategory(message.category)
    return (automated && message.from.name.trim()) || firstName(message.from)
  }

  /** Mock mode has nothing to fetch, so it simulates
   *  `X-Mail-Images-Hidden` itself -- a newsletter message hides its images
   *  until the message is one-off shown or its sender/domain joins the
   *  standing allow-list. Real mode reads the header instead; see
   *  `loadOne`. */
  function mockImagesHidden(message: MailMessageDetail): boolean {
    if (message.category !== 'newsletter' && message.category !== 'promotion') return false
    if (oneOff.has(message.id) || companies.has(message.id)) return false
    if (allowances && remoteImagesAllowed(allowances, message.from.email)) return false
    return true
  }

  async function loadOne(message: MailMessageDetail) {
    bodies.set(message.id, 'loading')
    bodies = new Map(bodies)
    try {
      // The sample bodies, where nothing answers the body's address. `DEV` is
      // what keeps them out of a release build (`scripts/no-mock.mjs`).
      const sample =
        import.meta.env.DEV && isMock
          ? (await import('../../lib/mock/mock-mail')).mockMessageBodyHtml
          : null
      const read = () =>
        loadBody(
          bodyDocument(
            message.id,
            sample
              ? { html: sample(message.id), imagesHidden: mockImagesHidden(message) }
              : undefined,
          ),
        )
      const loaded = await read()
      const drawn = { html: applyPlatformOrigin(loaded.html), imagesHidden: loaded.imagesHidden }
      // Pictures hidden may only be for want of anyone having asked whether
      // the sender is an established company. Asked once per message, and the
      // line saying they are hidden stays out of the way until it is answered.
      const ask = loaded.imagesHidden && !asked.has(message.id)
      if (ask) asked.add(message.id)
      bodies.set(message.id, ask ? { ...drawn, imagesHidden: false } : drawn)
      bodies = new Map(bodies)
      if (!ask) return
      const vouch = await mailApi.vouchForSender(message.id).catch(() => null)
      let shown = drawn
      if (vouch?.allowed) {
        companies.add(message.id)
        // The message is on screen already: failing to read it again only
        // leaves it as it is.
        const again = await read().catch(() => null)
        if (again) {
          shown = { html: applyPlatformOrigin(again.html), imagesHidden: again.imagesHidden }
        }
      }
      bodies.set(message.id, shown)
    } catch {
      bodies.set(message.id, 'error')
    }
    bodies = new Map(bodies)
  }

  // Load every message that is open and not loaded yet -- runs again when
  // `expanded` changes (a fresh thread, or a row toggled open), and when the
  // thread is read afresh. That is also another try at a body that could not
  // be had: a sync pass stores a message before it fetches its body, so one
  // reload can catch it in between, and the reload after it finds it there.
  // `bodies` untracked, or a failure would be its own reason to try again.
  $effect(() => {
    for (const id of expanded) {
      const message = messages.find((m) => m.id === id)
      const loaded = untrack(() => bodies.get(id))
      if (message && (loaded === undefined || loaded === 'error')) {
        untrack(() => void loadOne(message))
      }
    }
  })

  function toggle(id: string) {
    mail.toggleExpanded(id)
  }

  /** What answering one message offers, under its ⋯. A phone has listening
   *  and copying the addresses there too. */
  function answerMenu(message: MailMessageDetail): MenuItem[] {
    const sender = senderMenu?.(message) ?? []
    return [
      ...(listening.available
        ? [
            {
              label: reading(message) ? 'Stop reading aloud' : 'Listen to this message',
              icon: reading(message) ? ('stop' as const) : ('play' as const),
              run: () => toggleListen(message),
            },
          ]
        : []),
      { label: 'Reply', icon: 'reply', run: () => void mail.reply(message.id, false) },
      { label: 'Reply all', icon: 'reply-all', run: () => void mail.reply(message.id, true) },
      { label: 'Forward', icon: 'forward', run: () => void mail.forward(message.id) },
      ...(phone.on
        ? [
            {
              label: 'Copy all addresses',
              icon: 'copy' as const,
              run: () => void copyText(`all:${message.id}`, messageEmails(message).join(', ')),
            },
          ]
        : []),
      ...(sender.length > 0 ? [SEP, ...sender] : []),
    ]
  }

  /** Whether this very message is being read aloud now. */
  function reading(message: MailMessageDetail): boolean {
    return listening.isReading({ type: 'mailMessage', messageId: message.id })
  }

  /**
   * Read one message as it was written, or stop doing so. It needs only a
   * place to play, not the AI switch: nothing is summarised, so no mail goes
   * to a model that was not already sent there.
   */
  function toggleListen(message: MailMessageDetail) {
    if (reading(message)) listening.stop()
    else
      void listening.start(
        { type: 'mailMessage', messageId: message.id },
        message.subject || '(no subject)',
      )
  }

  async function showOnce(message: MailMessageDetail) {
    oneOff = new Set([...oneOff, message.id])
    try {
      await mailApi.allowRemoteImages({ messageId: message.id })
    } catch (e) {
      await handle(e)
    }
    await loadOne(message)
  }

  async function allowSender(message: MailMessageDetail) {
    try {
      await mailApi.allowRemoteImages({ sender: message.from.email })
      allowances = await mailApi.listRemoteImageAllowances()
    } catch (e) {
      await handle(e)
    }
    await loadOne(message)
  }

  async function allowDomain(message: MailMessageDetail) {
    const domain = message.from.email.split('@')[1]
    if (!domain) return
    try {
      await mailApi.allowRemoteImages({ domain })
      allowances = await mailApi.listRemoteImageAllowances()
    } catch (e) {
      await handle(e)
    }
    await loadOne(message)
  }

  /** (i) TODO: see `mail-api.ts`'s own TODO(i) for `respond_to_invite`. */
  function inviteWhen(invite: NonNullable<MailMessageDetail['invite']>): string {
    // `longDate` wants a local `YYYY-MM-DD`, the same as `threadListDate` in
    // `mail.ts` narrows a message's own instant before formatting it --
    // `invite.start`/`.end` are full ISO instants, not local dates.
    // An all-day invitation is a date, not an instant: the backend sends it
    // as that date at midnight UTC, so it is read as written. Turning it into
    // local time would show the day before anywhere west of Greenwich.
    if (invite.allDay) return longDate(invite.start.slice(0, 10))
    const day = longDate(isoDate(new Date(invite.start)))
    return `${day} · ${formatInstantTime(invite.start)}–${formatInstantTime(invite.end)}`
  }

  /** See `autoSize`'s `resized`. */
  const RESIZE_EVERY_MS = 110

  /** How many times its column a designed message may be and still be scaled
   *  down to it on a phone: a newsletter 700 px wide is. A wider one would be
   *  too small to make out, and scrolls sideways instead. */
  const FIT_MOST = 2.2
  /** Smaller than this and its words are small, so it has a button to read it
   *  at its own size (`.fullsize`). A touch inside the frame never reaches this
   *  page, so there is no pinching it. */
  const FIT_SMALL = 0.85

  /** Sizes the one iframe inside `node`, from its body string and never from
   *  what the iframe renders -- see the top of this file -- and again when the
   *  pane changes width, which rewraps everything in it, or a picture arrives,
   *  which says what the markup could not. Setting the height resizes `node`
   *  too, which is not a reason to work it out again. On a phone a designed
   *  message wider than its column is laid out at its own width and scaled
   *  down into it (`FIT_MOST`). */
  function autoSize(node: HTMLElement, first: RenderedBody) {
    const iframe = node.querySelector('iframe')
    let view = first
    let heightAt = measureBody(view)
    const pictures: PictureSizes = new Map()
    let sizedAt = -1
    let appliedAt = -Infinity
    let trailing: ReturnType<typeof setTimeout> | null = null
    /** At its own size, scrolled sideways: the button was pressed. */
    let whole = false
    const fullsize = node.querySelector<HTMLButtonElement>('.fullsize')
    function look() {
      whole = !whole
      again()
    }
    fullsize?.addEventListener('click', look)
    /** The width to lay it out at to be scaled into `width`, or 0 to leave it. */
    function fitWidth(width: number): number {
      if (!phone.on || !view.paper || whole) return 0
      let wide = heightAt.widthNeeded(width)
      if (wide <= width) return 0
      // Laid out wider, other rules of its sheet hold, and it may ask for more.
      wide = Math.max(wide, heightAt.widthNeeded(wide))
      return wide <= width * FIT_MOST ? wide : 0
    }
    function apply() {
      const width = node.clientWidth
      if (!iframe || width === sizedAt) return
      sizedAt = width
      appliedAt = performance.now()
      const wide = fitWidth(width)
      const height = heightAt(wide || width)
      iframe.style.height = `${height}px`
      iframe.style.width = wide ? `${wide}px` : ''
      iframe.style.transformOrigin = wide ? 'top left' : ''
      iframe.style.transform = wide ? `scale(${width / wide})` : ''
      // Scaling leaves the frame's room as it was: the wrapper says what it takes.
      node.style.height = wide ? `${Math.ceil((height * width) / wide)}px` : ''
      if (fullsize) {
        fullsize.hidden = !whole && (!wide || width / wide > FIT_SMALL)
        fullsize.setAttribute('aria-pressed', String(whole))
      }
    }
    function again() {
      sizedAt = -1
      apply()
    }
    // A width change laid out at once, and then no more than every
    // `RESIZE_EVERY_MS` while it keeps changing -- a divider dragged, a window
    // resized -- with the width it ends on always laid out last. Working out a
    // designed newsletter's height again is several milliseconds, and the
    // pane moves every frame of a drag.
    function resized() {
      if (node.clientWidth === sizedAt) return
      if (performance.now() - appliedAt > RESIZE_EVERY_MS) {
        apply()
        return
      }
      if (trailing) return
      trailing = setTimeout(() => {
        trailing = null
        apply()
      }, RESIZE_EVERY_MS)
    }
    let stopReading = readPictures(heightAt, again, pictures)
    apply()
    const ro = new ResizeObserver(resized)
    ro.observe(node)
    return {
      update(next: RenderedBody) {
        if (next.html === view.html) return
        view = next
        stopReading()
        heightAt = measureBody(view)
        stopReading = readPictures(heightAt, again, pictures)
        again()
      },
      destroy() {
        ro.disconnect()
        fullsize?.removeEventListener('click', look)
        if (trailing) clearTimeout(trailing)
        stopReading()
      },
    }
  }
</script>

<div class="thread">
  {#each messages as message, i (message.id)}
    {@const isOpen = expanded.has(message.id)}
    {@const isLast = i === messages.length - 1}
    {@const loaded = bodies.get(message.id)}
    {@const own = accounts.ownAddresses(message.accountId)}
    {@const view =
      loaded && loaded !== 'loading' && loaded !== 'error'
        ? viewOf(loaded, message.subject, historyOpen.has(message.id))
        : null}
    <article class="message" class:open={isOpen}>
      <div class="head">
        <!-- The whole line toggles the message: folded, it is who said what,
             the way a stack of replies is skimmed; open, who wrote to whom. -->
        <button
          class="toggle"
          onclick={(e) => {
            const target = e.target instanceof Element ? e.target : null
            if (isOpen && target?.closest('.addr')) {
              e.preventDefault()
              void copyText(`from:${message.id}`, message.from.email)
              return
            }
            toggle(message.id)
          }}
          oncontextmenu={(e) => {
            const target = e.target instanceof Element ? e.target : null
            if (!target?.closest('.from')) return
            const items = senderMenu?.(message)
            if (!items?.length) return
            e.preventDefault()
            e.stopPropagation()
            menu.show(e, items)
          }}
          aria-expanded={isOpen}
          title={formatAddresses([message.from])}
        >
          <span class="from">{senderName(message, own)}</span>
          {#if isOpen}
            <!-- Where it really came from stays in view: a display name says
                 whatever its sender likes, and a forged one could say "Me".
                 A click on the address copies it instead of folding. -->
            <span
              class="addr copyable"
              class:on={copied === `from:${message.id}`}
              title={`Copy ${message.from.email}`}>{message.from.email}</span
            >
            <span class="to">
              to {peopleLine([...message.to, ...message.cc], own) || 'undisclosed recipients'}
            </span>
          {:else}
            <span class="snippet">{snippetText(message.snippet)}</span>
          {/if}
          {#if message.attachments.length > 0}
            <span class="clip" title="Has an attachment"><Icon name="paperclip" size={13} /></span>
          {/if}
          <span class="date" title={messageDateLabel(message.date)}>
            {threadListDate(message.date)}
          </span>
        </button>
        {#if isOpen}
          <!-- This message's own answers: the action pane answers the
               newest, and a reply to something said further up is written
               to that, quoting it. Beside a pointer its Listen and the
               addresses are buttons of their own. -->
          <!-- A phone has these two in the ⋯, to leave the name its room. -->
          {#if !phone.on}
            <IconButton
              icon={copied === `all:${message.id}` ? 'check' : 'copy'}
              label="Copy all addresses"
              size="small"
              class={copied === `all:${message.id}` ? 'act on' : 'act'}
              onclick={() => void copyText(`all:${message.id}`, messageEmails(message).join(', '))}
            />
            {#if listening.available}
              {@const now = reading(message)}
              <IconButton
                icon={now ? 'stop' : 'play'}
                label={now ? 'Stop reading aloud' : 'Listen to this message'}
                size="small"
                class="act"
                on={now}
                onclick={() => toggleListen(message)}
              />
            {/if}
          {/if}
          <IconButton
            icon="more"
            label="Message actions"
            size="small"
            class="act"
            menu
            onclick={(e: MouseEvent) => menu.show(e, answerMenu(message))}
          />
          <IconButton
            icon="chevron"
            label="Show recipients"
            size="small"
            class={detailsOpen.has(message.id) ? 'more shown' : 'more'}
            aria-expanded={detailsOpen.has(message.id)}
            onclick={() => (detailsOpen = flip(detailsOpen, message.id))}
          />
        {/if}
      </div>

      {#if isOpen}
        <div class="body">
          {#if detailsOpen.has(message.id)}
            <dl class="details">
              <dt>From</dt>
              <dd>{@render addressLinks(message.id, 'from', [message.from])}</dd>
              {#if message.to.length > 0}
                <dt>To</dt>
                <dd>{@render addressLinks(message.id, 'to', message.to)}</dd>
              {/if}
              {#if message.cc.length > 0}
                <dt>Cc</dt>
                <dd>{@render addressLinks(message.id, 'cc', message.cc)}</dd>
              {/if}
              <dt>Date</dt>
              <dd>{messageDateLabel(message.date)}</dd>
            </dl>
          {/if}

          {#if message.invite}
            {@const invite = message.invite}
            <div class="invite-card" class:cancelled={inviteIsCancelled(invite)}>
              <div class="invite-top">
                <Icon name="calendar" size={16} />
                <div class="invite-info">
                  <span class="invite-summary">{invite.summary}</span>
                  <span class="invite-when">{inviteWhen(invite)}</span>
                  {#if invite.location}<span class="invite-loc">{invite.location}</span>{/if}
                </div>
              </div>
              <p class="invite-meta">
                Organized by {invite.organizer.name || invite.organizer.email} ·
                {plural(invite.attendees.length, 'guest')}
              </p>
              {#if inviteIsCancelled(invite)}
                <p class="invite-cancelled">This event was canceled.</p>
              {:else}
                <div class="invite-actions">
                  <button
                    class="invite-btn"
                    class:sel={isCurrentInviteResponse(invite, 'accepted')}
                    onclick={() => void mail.respondToInvite(message.id, 'accepted')}
                  >
                    Accept
                  </button>
                  <button
                    class="invite-btn"
                    class:sel={isCurrentInviteResponse(invite, 'tentative')}
                    onclick={() => void mail.respondToInvite(message.id, 'tentative')}
                  >
                    Maybe
                  </button>
                  <button
                    class="invite-btn"
                    class:sel={isCurrentInviteResponse(invite, 'declined')}
                    onclick={() => void mail.respondToInvite(message.id, 'declined')}
                  >
                    Decline
                  </button>
                </div>
              {/if}
            </div>
          {/if}

          {#if !loaded || loaded === 'loading'}
            <Loading />
          {:else if loaded === 'error' || !view}
            <p class="loading">Couldn’t load this message. Open the conversation again.</p>
          {:else}
            <div class="frame-wrap" class:paper={view.paper} use:autoSize={view}>
              <iframe
                title={message.subject || 'Message body'}
                sandbox="allow-popups allow-popups-to-escape-sandbox"
                srcdoc={view.html}
              ></iframe>
              <div class="edge" aria-hidden="true"></div>
              {#if phone.on && view.paper}
                <button class="fullsize" hidden aria-label="Show at full size" aria-pressed="false">
                  <Icon name="zoom" size={18} />
                </button>
              {/if}
            </div>
            {#if view.hasHistory}
              <button
                class="history"
                aria-expanded={historyOpen.has(message.id)}
                aria-label={historyOpen.has(message.id)
                  ? 'Hide the earlier messages quoted here'
                  : 'Show the earlier messages quoted here'}
                onclick={() => (historyOpen = flip(historyOpen, message.id))}>•••</button
              >
            {/if}
          {/if}

          {#if message.attachments.length > 0}
            <!-- A button, not a link: following an `jatayu:` address, however
                 it is asked for, is a download the webview has nowhere to put.
                 See `mailApi.saveAttachment`. -->
            <div class="chips">
              {#each message.attachments as a (a.index)}
                {@const key = attachmentKey(message.id, a.index)}
                {@const isFetching = fetching.has(key)}
                {#if a.available && a.preview}
                  <!-- Opens it to look at; the arrow beside it saves it, as the
                       whole chip does for a file that cannot be looked at. -->
                  <span class="chip split">
                    <button
                      class="chip-open"
                      title="Open {a.filename || 'this attachment'}"
                      onclick={() => (viewing = { messageId: message.id, index: a.index })}
                    >
                      <Icon name={a.preview === 'image' ? 'image' : 'paperclip'} size={12} />
                      <span class="chip-name">{a.filename || 'attachment'}</span>
                      <span class="chip-size">
                        {saved.has(key) ? 'Saved' : humanBytes(a.size)}
                      </span>
                    </button>
                    <button
                      class="chip-save"
                      disabled={isFetching}
                      aria-label="{saveWord} {a.filename || 'this attachment'}"
                      onclick={() => void save(message, a)}
                    >
                      <Icon name={sharesFiles ? 'share' : 'download'} size={13} />
                    </button>
                    {#if app.canShow('files')}
                      <button
                        class="chip-files"
                        disabled={filing.has(key)}
                        aria-label="Save {a.filename || 'this attachment'} to Files"
                        title="Save to Files"
                        onclick={() => void saveToFiles(message, a)}
                      >
                        <Icon name={APPS.files.icon} size={13} />
                      </button>
                    {/if}
                  </span>
                {:else if a.available && app.canShow('files')}
                  <!-- The whole chip saves it, as it does without Files; the
                       icon beside it keeps it in Files instead. -->
                  <span class="chip split">
                    <button
                      class="chip-open"
                      disabled={isFetching}
                      title="{saveWord} {a.filename || 'this attachment'}"
                      onclick={() => void save(message, a)}
                    >
                      <Icon name="paperclip" size={12} />
                      <span class="chip-name">{a.filename || 'attachment'}</span>
                      <span class="chip-size">
                        {saved.has(key) ? 'Saved' : humanBytes(a.size)}
                      </span>
                    </button>
                    <button
                      class="chip-files"
                      disabled={filing.has(key)}
                      aria-label="Save {a.filename || 'this attachment'} to Files"
                      title="Save to Files"
                      onclick={() => void saveToFiles(message, a)}
                    >
                      <Icon name={APPS.files.icon} size={13} />
                    </button>
                  </span>
                {:else if a.available}
                  <button
                    class="chip"
                    disabled={isFetching}
                    title="{saveWord} {a.filename || 'this attachment'}"
                    onclick={() => void save(message, a)}
                  >
                    <Icon name="paperclip" size={12} />
                    <span class="chip-name">{a.filename || 'attachment'}</span>
                    <span class="chip-size">
                      {saved.has(key) ? 'Saved' : humanBytes(a.size)}
                    </span>
                  </button>
                {:else}
                  <span class="chip unavailable">
                    <Icon name="paperclip" size={12} />
                    <span class="chip-name">{a.filename || 'attachment'}</span>
                    <span class="chip-size">{humanBytes(a.size)}</span>
                    <button
                      class="chip-download"
                      disabled={isFetching}
                      onclick={() => void download(message.id, a)}
                    >
                      {isFetching ? 'Downloading…' : 'Download'}
                    </button>
                  </span>
                {/if}
              {/each}
            </div>
          {/if}

          {#if view?.hidesImages}
            <div class="images-bar">
              <span>Pictures hidden</span>
              <button class="link" onclick={() => void showOnce(message)}>Show</button>
              <span class="sep">·</span>
              <button class="link" onclick={() => void allowSender(message)}
                >Always from this sender</button
              >
              <span class="sep">·</span>
              <button class="link" onclick={() => void allowDomain(message)}
                >Always from this domain</button
              >
            </div>
          {/if}
        </div>
      {/if}

      <!-- Not while a reply is being written right underneath: a row of
           pills between the message and the answer to it would only be in
           the way. Hidden
           rather than taken out: `MailQuickReplies` holds the suggestions
           the model already wrote, and would ask it all over again. -->
      {#if isOpen && isLast && sending.length === 0}
        {@render quickReplies(message)}
      {/if}
    </article>
  {/each}
  {#each sending as draft (draft.id)}
    {@const view = sendingBody(draft)}
    {@const files = sendingFiles(draft)}
    <article class="message open sending">
      <div class="head">
        <div class="toggle" title={draft.identity}>
          <span class="from">Me</span>
          <span class="addr">{draft.identity}</span>
          <span class="to">
            to {peopleLine([...draft.to, ...draft.cc], accounts.ownAddresses(draft.accountId)) ||
              'undisclosed recipients'}
          </span>
          <span class="state" class:sent={draft.state.type === 'sent'}>{sendingWord(draft)}</span>
          <span class="date" title={messageDateLabel(draft.updatedAt)}>
            {threadListDate(draft.updatedAt)}
          </span>
        </div>
      </div>
      <div class="body">
        <div class="frame-wrap" use:autoSize={view}>
          <iframe
            title={draft.subject || 'Reply'}
            sandbox="allow-popups allow-popups-to-escape-sandbox"
            srcdoc={view.html}
          ></iframe>
          <div class="edge" aria-hidden="true"></div>
        </div>
        {#if files.length > 0}
          <div class="chips">
            {#each files as a, i (i)}
              <span class="chip">
                <Icon name="paperclip" size={12} />
                <span class="chip-name">{a.filename || 'attachment'}</span>
              </span>
            {/each}
          </div>
        {/if}
      </div>
    </article>
  {/each}
</div>

{#snippet addressLinks(messageId: string, field: string, addresses: MailAddress[])}
  {#each addresses as a, i (`${a.email}:${i}`)}
    {#if i > 0}<span class="addr-comma">, </span>{/if}<button
      class="address"
      class:on={copied === `${messageId}:${field}:${i}`}
      aria-label={`Copy ${a.email}`}
      onclick={() => void copyText(`${messageId}:${field}:${i}`, a.email)}
      >{formatAddresses([a])}</button
    >
  {/each}
{/snippet}

{#snippet quickReplies(message: MailMessageDetail)}
  <!-- Quick replies and "Write with AI…": nothing is drawn when writing help
       is off for this account, the newest message is the account's own, or
       there is simply nothing to suggest. Reply, Reply all and Forward are
       in the action pane. -->
  <div class="actions" hidden={mail.composeInline}>
    <MailQuickReplies {message} />
  </div>
{/snippet}

{#if viewing}
  {@const open = viewing}
  {@const message = messages.find((m) => m.id === open.messageId)}
  {#if message}
    <AttachmentViewer
      {message}
      attachments={viewable(message)}
      index={open.index}
      {dark}
      onsave={(a: MailAttachment) => save(message, a)}
      onfiles={app.canShow('files') ? (a: MailAttachment) => saveToFiles(message, a) : undefined}
      onclose={() => (viewing = null)}
    />
  {/if}
{/if}

<style>
  .thread {
    display: flex;
    flex-direction: column;
    max-width: 808px;
    padding: var(--sp-2) var(--sp-6) var(--sp-5);
    container-type: inline-size;
  }

  /* Messages are on the page, told apart by a hairline. Their words stand on
     the subject's left edge; the fills under them reach a little past it. */
  .message {
    padding-block: 2px;
  }
  .message + .message {
    border-top: 1px solid var(--border);
  }

  .head {
    position: relative;
    display: flex;
    align-items: center;
    margin-inline: calc(-1 * var(--sp-3));
  }
  .toggle {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    padding: 10px var(--sp-3);
    border-radius: var(--radius);
    text-align: left;
  }
  .message:not(.open) .toggle:hover {
    background: var(--bg-hover);
  }
  .from {
    flex: none;
    width: 6em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
  }
  .snippet {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-base);
    color: var(--fg-subtle);
  }
  .clip {
    flex: none;
    align-self: center;
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .date {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }

  .message.open .head,
  .message.open .body {
    margin-inline: calc(-1 * var(--sp-3));
    padding: 0 var(--sp-3) var(--sp-3);
    border-radius: 0 0 var(--radius) var(--radius);
  }
  .message.open .head {
    border-radius: var(--radius) var(--radius) 0 0;
  }
  .message.open .toggle {
    padding-inline: 0 var(--sp-1);
    border-radius: inherit;
  }
  .message.open .from {
    width: auto;
    font-weight: 600;
    color: var(--fg);
  }
  .addr {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .addr.copyable {
    cursor: pointer;
  }
  .addr.copyable:hover {
    color: var(--fg);
    text-decoration: underline;
  }
  .addr.copyable.on {
    color: var(--accent);
  }
  .to {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* A reply on its way: the same card as a message, with a word beside the
     time to say where it is. */
  .message.sending .toggle {
    padding-right: var(--sp-4);
  }
  .state {
    flex: none;
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-muted);
  }

  /* Out of the way until someone wants the full addresses. */
  .head :global(.icon-button.more) {
    margin: 0 var(--sp-1);
    transform: rotate(90deg);
    transition: transform var(--fast);
  }
  .head :global(.icon-button.more.shown) {
    transform: rotate(-90deg);
  }

  .message.open .body {
    padding: 2px var(--sp-4) var(--sp-4);
    border-radius: 0 0 var(--radius-lg) var(--radius-lg);
  }

  .details {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px var(--sp-3);
    margin: 0 0 var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .details dt {
    color: var(--fg-subtle);
  }
  .details dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .address {
    padding: 0;
    border-radius: 3px;
    color: inherit;
    font: inherit;
    text-align: left;
    text-decoration: underline;
    text-decoration-color: color-mix(in oklab, currentColor 30%, transparent);
    text-underline-offset: 2px;
  }
  .address:hover,
  .address:focus-visible {
    color: var(--fg);
    text-decoration-color: currentColor;
  }
  .address.on {
    color: var(--accent);
    text-decoration-color: currentColor;
  }
  .addr-comma {
    pointer-events: none;
  }

  .loading {
    padding: var(--sp-3) 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .history {
    display: block;
    margin-top: var(--sp-1);
    padding: 0 var(--sp-2);
    margin-left: calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    font-size: var(--text-xs);
    line-height: 20px;
    color: var(--fg-subtle);
  }
  .history:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  /* What goes with a message but is not part of it sits under a hairline, the
     quieter of the two. */
  .images-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px var(--sp-2);
    margin-top: var(--sp-3);
    padding-top: var(--sp-2);
    border-top: 1px solid var(--border);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  /* Each choice wraps whole or not at all -- "Always from / sender" broken
     over two lines read as two different offers. */
  .images-bar > :global(*) {
    white-space: nowrap;
  }
  .sep {
    opacity: 0.5;
  }
  .link {
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .link:hover {
    color: var(--fg);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--ctl);
    padding: 0 var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    font-size: var(--text-sm);
    color: var(--fg);
  }
  button.chip:hover {
    background: var(--bg-active);
    color: var(--fg);
  }
  button.chip:disabled {
    opacity: 0.6;
  }
  .chip.unavailable {
    color: var(--fg-muted);
  }
  .chip-name {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip-size {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* A chip that opens the file, with a save arrow of its own at the end. */
  .chip.split {
    padding: 0;
    gap: 0;
  }
  .chip-open,
  .chip-save,
  .chip-files {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: stretch;
    color: inherit;
    border-radius: var(--radius);
  }
  .chip-open {
    padding: 0 4px 0 var(--sp-3);
  }
  .chip-save {
    padding: 0 var(--sp-2) 0 5px;
    color: var(--fg-subtle);
  }
  /* The second icon on a chip, beside the save arrow: keep it in Files. */
  .chip-files {
    padding: 0 var(--sp-2) 0 2px;
    color: var(--fg-subtle);
  }
  .chip-open:hover,
  .chip-save:hover:not(:disabled),
  .chip-files:hover:not(:disabled) {
    background: var(--bg-active);
    color: var(--fg);
  }
  .chip-save:disabled,
  .chip-files:disabled {
    opacity: 0.6;
  }
  .chip-download {
    color: var(--accent);
    text-decoration: underline;
  }
  .chip-download:disabled {
    opacity: 0.6;
    text-decoration: none;
  }

  /* (i) TODO: the invite card, above the message it belongs to -- see
     `mail-api.ts`'s own TODO(i). */
  .invite-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin-bottom: var(--sp-2);
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
  }
  .invite-card.cancelled {
    opacity: 0.7;
  }
  .invite-top {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    color: var(--fg-subtle);
  }
  .invite-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .invite-summary {
    font-weight: 600;
    color: var(--fg);
  }
  .invite-when,
  .invite-loc {
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .invite-meta {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .invite-cancelled {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
    font-style: italic;
  }
  .invite-actions {
    display: flex;
    gap: var(--sp-2);
    padding-top: 2px;
  }
  .invite-btn {
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg);
  }
  .invite-btn:hover {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
  }
  /* The answer already given. */
  .invite-btn.sel {
    box-shadow: inset 0 0 0 1.5px var(--accent);
    font-weight: 600;
  }

  /* A message's height is a guess, made to err tall (`mailheight.ts`), and where
     it still falls short the frame scrolls what is left rather than clipping
     it. No box around it with a height of its own: a long message is read by
     scrolling the thread.

     A designed message paints its own white page, and the corners here round
     it off. Anything else paints nothing, and lies on the thread's own page. */
  .frame-wrap.paper {
    border-radius: var(--radius);
    overflow: hidden;
  }
  .frame-wrap iframe {
    display: block;
    width: 100%;
    border: 0;
  }
  /* A sandboxed frame takes every touch that lands on it, so a swipe from the
     screen's left edge to go back dies over one. On a phone a strip of the
     page's own, laid over the frame's left edge, takes those touches instead,
     and a drag that starts on it scrolls the thread as a drag on the page
     does. */
  .edge {
    display: none;
  }
  :global([data-phone]) .frame-wrap {
    position: relative;
  }
  :global([data-phone]) .edge {
    display: block;
    position: absolute;
    inset: 0 auto 0 0;
    /* The frame starts 16px in, and a swipe back within 24px of the screen's
       edge: past that, the words and links are the message's. */
    width: 8px;
  }

  /* On the message's own white page, whatever the theme: on top of it, and out
     of the way of what most of them have at the top left. */
  .fullsize {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--float);
    color: var(--fg-muted);
    box-shadow:
      0 0 0 1px var(--border),
      var(--shadow);
  }
  .fullsize[hidden] {
    display: none;
  }
  .fullsize:global([aria-pressed='true']) {
    color: var(--accent);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) 0 var(--sp-2);
  }
  .actions[hidden] {
    display: none;
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     Messages a finger can read and press: a folded one a row to tap; the
     open one a card whose header is who and when over where it came from,
     instead of five things in one line; every control forty pixels. */
  :global([data-phone]) .thread {
    padding: var(--sp-1) var(--sp-4) var(--sp-4);
  }
  :global([data-phone]) .head,
  :global([data-phone]) .message.open .body {
    margin-inline: calc(-1 * var(--sp-2));
  }
  :global([data-phone]) .toggle {
    min-height: 48px;
    padding: 12px var(--sp-2);
  }
  :global([data-phone]) .from {
    width: 6.5em;
  }
  :global([data-phone]) .message.open .head {
    align-items: flex-start;
  }
  :global([data-phone]) .message.open .toggle {
    display: grid;
    /* Two lines: who and when, then where it really came from and to whom. */
    grid-template-columns: minmax(0, auto) minmax(0, 1fr) auto;
    grid-template-areas:
      'from clip date'
      'addr to to';
    gap: 0 var(--sp-2);
    align-items: baseline;
    padding: 12px 0 6px;
  }
  :global([data-phone]) .message.open .from {
    grid-area: from;
  }
  :global([data-phone]) .message.open .clip {
    grid-area: clip;
  }
  :global([data-phone]) .message.open .date {
    grid-area: date;
  }
  :global([data-phone]) .message.open .addr {
    grid-area: addr;
    max-width: 55vw;
    margin-top: 2px;
  }
  :global([data-phone]) .message.open .to {
    grid-area: to;
  }
  :global([data-phone]) .head :global(.icon-button.act),
  :global([data-phone]) .head :global(.icon-button.more) {
    width: 40px;
    height: 40px;
    margin: 0;
  }
  :global([data-phone]) .message.open .head :global(.icon-button.act) {
    margin-top: 2px;
  }
  :global([data-phone]) .head :global(.icon-button.more) {
    margin: 2px var(--sp-1) 0 0;
  }
  :global([data-phone]) .message.open .body {
    padding: 0 var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .chips {
    gap: var(--sp-2);
  }
  :global([data-phone]) .chip {
    min-height: 40px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .chip.split {
    padding: 0;
  }
  :global([data-phone]) .chip-open {
    min-height: 40px;
    padding: 0 var(--sp-1) 0 var(--sp-3);
  }
  :global([data-phone]) .chip-save,
  :global([data-phone]) .chip-files {
    min-width: 40px;
    min-height: 40px;
    justify-content: center;
    padding: 0;
  }
  :global([data-phone]) .chip-name {
    max-width: 38vw;
  }
  :global([data-phone]) .chip-download {
    min-height: 40px;
  }
  :global([data-phone]) .history {
    min-height: 32px;
    padding: 0 var(--sp-3);
    line-height: 28px;
  }
  :global([data-phone]) .images-bar {
    gap: 0 var(--sp-1);
  }
  :global([data-phone]) .images-bar .link {
    min-height: 40px;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .images-bar .sep {
    display: none;
  }
  :global([data-phone]) .invite-btn {
    min-height: 40px;
    padding: 0 var(--sp-4);
  }
  :global([data-phone]) .invite-actions {
    gap: var(--sp-2);
  }
  :global([data-phone]) .actions {
    gap: var(--sp-2);
    padding: var(--sp-2) 0;
  }
</style>
