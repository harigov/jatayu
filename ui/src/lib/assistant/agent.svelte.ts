// The conversation with the assistant: the Assistant app's whole page, and the
// rail that works in every other app.
//
// One store for both, and one thread on screen in both, on purpose. The app
// is where somebody sits down to talk; the rail is the same conversation
// carried into whichever app they went to next, so "add that to my list"
// from the todo app means the thing they were just discussing. Routines,
// runs, memory and proposals are `assistant.svelte.ts`, and are drawn in
// Settings now -- this store is only the talking.
//
// It is the only store whose state is mostly *in flight*: a turn arrives over
// a channel as a stream of events, and this is what turns those into
// something a panel can draw. See `AgentEvent` in `types.ts` for the shapes,
// and `crate::agent` in the shell for what emits them.
//
// What is deliberately not here: any notion of what a tool does. The panel
// draws a card saying `create_task` ran and what it said about itself; it has
// no table mapping tool names to behaviour, because that table would go stale
// the moment the catalogue changed and nobody would notice.

import { api, sendMessage } from '../api'
import { assistantDay } from './assistant-day.svelte'
import {
  applyEvent,
  cutReply,
  DeltaBatch,
  emptyTurn,
  isRegular,
  liveTurn,
  newestRegular,
  ownThread,
  pickedByAll,
  pinnedThreads,
  replay,
  rowsBetween,
  saidNow,
  settle,
  type Turn,
} from './agent'
import { plural } from '../format'
import { registerApply } from '../live-apply'
import { models } from '../models/models.svelte'
import { pref } from '../prefs'
import { pinned } from '../shell/appwindow'
import { deviceHour24 } from '../time'
import { app, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { notify } from '../ui/notify.svelte'
import { VaultError } from '../types'
import type {
  AgentEvent,
  AgentSettings,
  GrowthSettings,
  Attachment,
  ConversationId,
  ConversationSummary,
  FileId,
  Memory,
  OnScreen,
} from '../types'

export type { ToolCard, Turn } from './agent'

/** Whether the rail is showing. `'1'`/`'0'`, from before this file used `pref`. */
const openPref = pref<boolean>(
  'jatayu:assistant-open',
  (raw) => raw === '1',
  false,
  (v) => (v ? '1' : '0'),
)

/** How many everyday chats the list holds; the pinned ones come on top. All of
 *  them while chats are being picked, so that "All" is all. */
const LISTED = 50

/** The last message in Jatayu's own chat that was on screen here. */
const ownSeenPref = pref<string>('jatayu:own-chat-seen', (raw) => raw ?? '', '')

class AgentState {
  /** Threads, newest first, then every pinned one. Loaded when the panel
   *  opens. */
  threads = $state<ConversationSummary[]>([])
  /** The thread on screen. Null before the panel has opened one. */
  conversationId = $state<ConversationId | null>(null)
  turns = $state<Turn[]>([])
  settings = $state<AgentSettings | null>(null)
  memories = $state<Memory[]>([])

  /** Whether the panel is showing. Persisted; see `restore`. */
  open = $state(false)
  /** Set while a turn is in flight, so the composer disables and spins. */
  busy = $state(false)
  /** Shown above the composer. Cleared by the next send. */
  error = $state<string | null>(null)
  /**
   * Bumped to ask whichever composer is on screen to take the caret.
   *
   * A counter rather than a flag, so asking twice in a row still moves it:
   * the composer watches the number, and a flag already `true` would not
   * change when it was asked again.
   */
  focusTick = $state(0)
  /**
   * Whether somebody has something typed in the composer and not yet sent.
   * Only the bird reads it -- it listens while you write to it.
   */
  composing = $state(false)

  constructor() {
    // A conversation quotes the vault back at you — entry titles, task names,
    // whatever you asked about. It goes when the key does, for the same
    // reason the search index does.
    app.onLock(() => this.reset())
    // `live.svelte.ts`'s opt-in, only to hear which chat changed: `false`
    // leaves the list to be read again as it always is. This window's own
    // writes do not come this way.
    registerApply(
      'threads',
      (changes) => {
        const id = this.conversationId
        if (id && changes.some((c) => c.id === id || c.ids?.includes(id))) void this.#reread()
        return false
      },
      'thread-on-screen',
    )
  }

  reset() {
    this.#words.flush()
    this.#opening += 1
    this.left = false
    this.#listing.next()
    this.threads = []
    this.selecting = false
    this.clearChecked()
    this.conversationId = null
    this.turns = []
    this.settings = null
    this.#kept = null
    this.#changes = []
    this.#round += 1
    this.memories = []
    this.busy = false
    this.#spoken = null
    this.error = null
    this.composing = false
  }

  /**
   * What to call it on screen: always Jatayu. The wake word is trained on that
   * name, so the assistant is no longer named by the person; a vault that
   * still holds an old name keeps it in the record and nowhere else.
   */
  get displayName(): string {
    return 'Jatayu'
  }

  /** Does this vault's backend carry the assistant's domain at all? */
  get supported(): boolean {
    return app.status?.capabilities?.agent === true
  }

  /**
   * Is there enough configuration to send anything?
   *
   * The three states the panel draws differently: unsupported (no panel),
   * supported but unconfigured (a link to settings), and ready.
   */
  get ready(): boolean {
    // Switched on, and the medium model -- the assistant's -- configured and
    // keyed. A model on this machine needs no key; see `models.usable`.
    return this.settings?.enabled === true && models.usable('medium')
  }

  async toggle() {
    this.open = !this.open
    // Only the main window's choice is remembered: see `restore`.
    if (!pinned) openPref.set(this.open)
    if (this.open) await this.load()
  }

  /** Restore whether the panel was showing. Called once, at startup. */
  restore() {
    this.open = openPref.get()
  }

  /**
   * Load if the panel is showing and has nothing.
   *
   * `toggle` is not enough on its own. The rail can be on screen without
   * anybody having clicked it this session -- restored at startup, or still
   * open after a lock cleared its state -- and in both cases a fully
   * configured assistant would otherwise draw its "not set up yet" screen
   * until somebody closed the panel and opened it again.
   */
  async ensureLoaded() {
    if (this.open && this.supported && !this.settings) await this.load()
  }

  /** Settings and threads. Cheap, and repeated whenever the panel opens. */
  /**
   * The settings alone, without the threads.
   *
   * What `quick` needs, and it needs it without the rest: `load` also fetches
   * fifty conversations and *starts a thread*, which is a write, and nothing
   * about a shelf filling in its own fields should mint a conversation.
   */
  async loadSettings() {
    if (!this.supported) return
    if (this.settings) return
    try {
      ;[this.settings] = await Promise.all([api.agentSettings(), models.load()])
      this.#seedClock()
    } catch (e) {
      // Quiet: every caller of this draws a suggestion or nothing, and the
      // rail's own `load` reports properly for the case somebody is looking.
      await quietly(e)
    }
  }

  /**
   * Settings and threads, and a conversation to be in.
   *
   * The conversation is the last everyday one, not a fresh one -- nor a
   * pinned one or Jatayu's own, which are a press away. It used to start a new
   * thread every time the rail first opened in a session, which made the
   * assistant something you asked one question at a time and then lost --
   * and made "what did we decide yesterday" a trip to the history list. Now
   * it is one long conversation that carries on until somebody presses New;
   * the service keeps the model's view of it to the recent part, so a thread
   * months long costs no more per turn than one a day old.
   */
  async load() {
    if (!this.supported) return
    try {
      ;[this.settings] = await Promise.all([api.agentSettings(), models.load()])
      this.#seedClock()
      await this.#readThreads()
      if (!this.conversationId) await this.openRegular()
    } catch (e) {
      if (isLocked(e)) return void (await handle(e))
      this.error = e instanceof Error ? e.message : String(e)
    }
  }

  /** The clock that reminders and notices are written in follows the person,
   *  and they are written where no device is looking: a vault that has none
   *  yet takes this device's. Not a vault that can only be read: nobody asked
   *  for this write, so there is nobody to tell that it was refused. */
  #seedClock() {
    if (app.status?.writable === false) return
    if (this.settings && this.settings.hour24 == null) void this.change({ hour24: deviceHour24() })
  }

  /** Begin a thread. Not saved until something is said in it. */
  async startThread() {
    if (await this.#begin()) this.focusComposer()
  }

  /** A new thread on screen, with the caret left where it is. */
  async #begin(): Promise<boolean> {
    if (this.busy) return false
    const asked = ++this.#opening
    this.left = false
    try {
      const conversation = await api.newConversation()
      if (asked !== this.#opening || this.busy) return false
      this.conversationId = conversation.id
      this.turns = []
      this.error = null
      return true
    } catch (e) {
      await handle(e)
      return false
    }
  }

  /** Ask the composer on screen to take the caret. See `focusTick`. */
  focusComposer() {
    this.focusTick += 1
  }

  /** The thread on screen, as the list knows it -- for a title to draw. */
  get current(): ConversationSummary | null {
    return this.threads.find((t) => t.id === this.conversationId) ?? null
  }

  // ── Chats kept at hand ──────────────────────────────────────────────
  //
  // Pinned chats are each for one subject, and Jatayu has one of its own to
  // write to the person in. Both have a button over the Assistant. Everything
  // else asked in the app -- from the command bar, Help, a page's "Ask by
  // voice", a call that belongs to no chat -- goes to an everyday chat, and
  // every one of those ways in calls `openRegular` first.

  /** Pinned chats, in the order they were pinned. */
  get pinned(): ConversationSummary[] {
    return pinnedThreads(this.threads)
  }

  /** The chat Jatayu writes to the person in, while it has a recent one. */
  get own(): ConversationSummary | null {
    return ownThread(this.threads)
  }

  /** When the message last seen in Jatayu's own chat was written. */
  #ownSeen = $state(ownSeenPref.get())

  /** Whether Jatayu has written something there that was not on screen here. */
  get ownFresh(): boolean {
    const own = this.own
    return own !== null && own.updatedAt !== this.#ownSeen
  }

  /** The chat on screen has been drawn: called by the thread itself, since
   *  the one that is open can be behind a list, a page or a closed panel. */
  sawOwn() {
    const own = this.own
    if (!own || own.id !== this.conversationId || own.updatedAt === this.#ownSeen) return
    this.#ownSeen = own.updatedAt
    ownSeenPref.set(own.updatedAt)
  }

  /** Whether the chat on screen is an everyday one. One not in the list has
   *  just been begun, or is a routine's record; neither is kept at hand. */
  get onRegular(): boolean {
    const current = this.current
    return this.conversationId !== null && (current === null || isRegular(current))
  }

  /**
   * Have an everyday chat on screen: the one there is, else the last one,
   * else a new one. Answers whether there is -- a reply still being written
   * into a pinned chat is not interrupted -- and whoever is about to say
   * something in it must not when there is not.
   */
  async openRegular(): Promise<boolean> {
    if (this.onRegular) return true
    if (this.busy || this.talking) return false
    const last = newestRegular(this.threads)
    if (last) await this.openThread(last.id)
    else await this.startThread()
    return this.onRegular
  }

  /** The Assistant's page was left while something was being written or said in
   *  a chat kept at hand. The side panel, which shows the same one, puts an
   *  everyday chat back once that is over (`ChatPanel`). */
  left = $state(false)

  /** The Assistant's page is going away: what is asked beside the other apps
   *  belongs in an everyday chat. */
  leave() {
    // Locked, there is no chat to leave and none to begin.
    if (this.conversationId === null) return
    // One still being read would be put in the panel after the page has gone.
    this.#opening += 1
    if (this.onRegular) return
    if (this.busy || this.talking) this.left = true
    else void this.openRegular()
  }

  /** Pin a chat, or give a pinned one a new name or emoji. The backend's
   *  refusal is thrown, for the dialog to show. */
  async pinThread(id: ConversationId, title: string, emoji: string) {
    await api.pinConversation(id, title, emoji)
    await this.refreshThreads()
  }

  async unpinThread(id: ConversationId) {
    try {
      await api.unpinConversation(id)
      await this.refreshThreads()
    } catch (e) {
      await handle(e)
    }
  }

  /** Counts the threads asked for, a new one among them, so that of two
   *  pressed one after the other the second is the one shown, whichever is
   *  read first. */
  #opening = 0

  /** Open a thread from the history list and replay it. False when it was
   *  not opened: a reply is under way, another was asked for since, or it
   *  could not be read (and why has been said). */
  async openThread(id: ConversationId): Promise<boolean> {
    if (this.busy) return false
    const asked = ++this.#opening
    this.left = false
    try {
      const messages = await api.conversationMessages(id)
      if (asked !== this.#opening || this.busy) return false
      this.conversationId = id
      this.turns = replay(messages)
      this.error = null
      return true
    } catch (e) {
      await handle(e)
      return false
    }
  }

  /**
   * The thread on screen was written to from somewhere else -- Jatayu
   * reaching out, another window -- so its turns are read again. Not while a
   * reply is streaming or somebody is talking in it, and left as drawn when
   * there is nothing new, which keeps what only a live turn knows.
   */
  async #reread() {
    const id = this.conversationId
    if (!id || this.busy || this.talking) return
    try {
      const turns = replay(await api.conversationMessages(id))
      if (this.conversationId !== id || this.busy || this.talking) return
      const last = (of: Turn[]) =>
        [...of]
          .reverse()
          .find((t) => t.text.trim() !== '')
          ?.text.trim() ?? ''
      const latest = last(turns)
      if (!latest || last(this.turns).includes(latest)) return
      this.turns = turns
    } catch (e) {
      await quietly(e)
    }
  }

  async renameThread(id: ConversationId, title: string) {
    try {
      const renamed = await api.renameConversation(id, title)
      this.threads = this.threads.map((t) => (t.id === id ? { ...t, title: renamed.title } : t))
    } catch (e) {
      await handle(e)
    }
  }

  // ── Deleting, one or many ───────────────────────────────────────────
  //
  // One chat and forty go the same way: off the list at once, into Recently
  // deleted, with an Undo that brings all of them back.

  /** Whether chats are being picked from the list. */
  selecting = $state(false)
  /** The chats picked. Replaced whole rather than changed in place. */
  #checked = $state.raw<ReadonlySet<ConversationId>>(new Set())
  /** The last one picked by itself: where a press with Shift picks from. */
  #anchor: ConversationId | null = null

  /** The chats picked that are still there, in the list's order. */
  get checked(): ConversationSummary[] {
    return this.threads.filter((t) => this.#checked.has(t.id))
  }

  isChecked(id: ConversationId): boolean {
    return this.#checked.has(id)
  }

  /** Pick chats from the list, `id` the first of them. */
  startSelecting(id?: ConversationId) {
    this.selecting = true
    if (id && !this.isChecked(id)) this.toggleChecked(id)
    void this.refreshThreads()
  }

  /** Stop picking, and let go of what was picked. */
  stopSelecting() {
    if (!this.selecting) return
    this.selecting = false
    this.clearChecked()
    void this.refreshThreads()
  }

  /** Pick a chat, or put it back. With `order`, the rows as they are drawn,
   *  every one from the last pressed to this comes with it. */
  toggleChecked(id: ConversationId, order?: readonly ConversationId[]) {
    const next = new Set(this.#checked)
    const pick = !next.has(id)
    for (const one of order ? rowsBetween(order, this.#anchor, id) : [id]) {
      if (!pick) next.delete(one)
      else if (this.canDelete(one)) next.add(one)
    }
    this.#anchor = id
    this.#checked = next
  }

  /** What "All" picks now. */
  get checkable(): ConversationId[] {
    return pickedByAll(this.threads).filter((id) => this.canDelete(id))
  }

  /** Pick every chat listed by date, beside what was picked above them. */
  checkAll() {
    this.#checked = new Set([...this.#checked, ...this.checkable])
  }

  clearChecked() {
    this.#anchor = null
    if (this.#checked.size > 0) this.#checked = new Set()
  }

  /** Whether a chat can be deleted now: not the one a reply is being written
   *  in, nor the one being talked in. */
  canDelete(id: ConversationId): boolean {
    return id !== this.conversationId || !(this.busy || this.talking)
  }

  /**
   * Delete chats, and offer them back. Where the one on screen is among them a
   * new one is begun in its place first, so that nothing can be said into a
   * chat that is going; `replaced` is called then. Undo opens it again unless
   * `reopen` is false, for a phone that shows the list it was deleted from.
   */
  async deleteThreads(
    ids: readonly ConversationId[],
    { reopen = true, replaced }: { reopen?: boolean; replaced?: () => void } = {},
  ): Promise<void> {
    const wanted = ids.filter((id) => this.canDelete(id))
    if (wanted.length === 0) return
    const round = this.#round
    const open = wanted.find((id) => id === this.conversationId) ?? null
    if (open) {
      if (!(await this.#begin())) return
      replaced?.()
    }

    this.selecting = false
    this.clearChecked()
    this.#listing.next()
    this.threads = this.threads.filter((t) => !wanted.includes(t.id))
    let gone: ConversationId[] = []
    try {
      gone = await this.#delete(wanted)
    } catch (e) {
      await handle(e)
    }
    if (round !== this.#round) return
    if (gone.length > 0) {
      const left = wanted.length - gone.length
      notify.info(gone.length === 1 ? 'Chat deleted' : `${plural(gone.length, 'chat')} deleted`, {
        key: 'chats-deleted',
        body:
          left > 0
            ? `${plural(left, 'chat')} couldn’t be deleted. Jatayu may be replying or talking there. Try again when it’s done.`
            : undefined,
        timeout: 10_000,
        action: {
          label: 'Undo',
          run: () => void this.#putBack(gone, reopen ? open : null, round),
        },
      })
    }
    // Which also brings back any that could not be deleted, and the older ones
    // there is room for now.
    await this.refreshThreads()
    if (open && reopen && !gone.includes(open)) await this.#openAgain(open)
  }

  async #delete(ids: ConversationId[]): Promise<ConversationId[]> {
    try {
      return await api.deleteConversations(ids)
    } catch (e) {
      // A server from before it could delete several at once.
      if (!(e instanceof VaultError && e.code === 'unknown_command')) throw e
    }
    const gone: ConversationId[] = []
    for (const id of ids) {
      try {
        await api.deleteConversation(id)
      } catch (e) {
        // One that went is still to be told of, and offered back. The rest
        // would fail as this did: the connection went, or the vault locked.
        if (gone.length === 0) throw e
        break
      }
      gone.push(id)
    }
    return gone
  }

  /** Go back to the chat a new one was begun in place of, if nothing has been
   *  started there. */
  async #openAgain(id: ConversationId) {
    if (this.turns.length === 0 && !this.composing && !this.talking) await this.openThread(id)
  }

  /** Take a delete back, and open `open` again if nothing has been started in
   *  its place. */
  async #putBack(ids: readonly ConversationId[], open: ConversationId | null, round: number) {
    if (round !== this.#round) return
    const wanted = new Set<string>(ids)
    try {
      // Newest first, so of a chat deleted twice it is the last that comes back.
      for (const kept of await api.listTrash()) {
        if (kept.kind !== 'conversation' || !wanted.delete(kept.recordId)) continue
        await api.restoreTrash(kept.id)
      }
    } catch (e) {
      await handle(e)
    }
    if (round !== this.#round) return
    await this.refreshThreads()
    if (open) await this.#openAgain(open)
  }

  /**
   * Say something, and draw what comes back as it arrives.
   *
   * The person's turn is appended locally before the request goes out, so the
   * panel shows what was asked even while the model is still thinking about
   * it — and if the request fails, the question is still on screen rather
   * than having vanished with it.
   *
   * `pictures` go with it, each made ready by `api.preparePicture`; and
   * `files`, any file at all, by its id in the files catalog -- `addFiles`
   * has already put it there, so nothing large goes through this call. A
   * picture or a file with nothing typed is a message too.
   */
  /** A conversation is being talked here: what is said is its next turn, and
   *  a typed one beside it would run alongside and be stopped with it. */
  talking = $state(false)

  async send(
    prompt: string,
    onScreen: OnScreen | null,
    pictures: Attachment[] = [],
    files: FileId[] = [],
  ): Promise<boolean> {
    const text = prompt.trim()
    if ((!text && pictures.length === 0 && files.length === 0) || this.busy || this.talking) {
      return false
    }
    if (!this.conversationId) {
      // Nothing to send into: an unlock cleared the thread, or minting one
      // failed. Said out loud, because the composer clears on the strength
      // of this answer and silence would eat what was typed.
      this.error = 'No chat is open. Try again in a moment.'
      return false
    }

    this.error = null
    this.busy = true
    this.turns.push(saidNow(emptyTurn('user', this.#nextLocalId(), text, pictures, files)))

    // Pushed first, then read back out. `turns` is `$state`, so pushing an
    // object stores a *proxy* of it and the reference handed in is not the
    // one the panel watches: folding the stream into that raw object updates
    // nothing on screen -- no prose, no tool cards, and so no confirm
    // buttons on a destructive call. Everything below must go through the
    // array.
    this.turns.push(liveTurn(this.#nextLocalId()))
    const reply = this.turns[this.turns.length - 1]!
    this.#reply = reply
    const conversationId = this.conversationId

    try {
      await sendMessage(conversationId, text, onScreen, pictures, files, (event) =>
        this.#fold(reply, event),
      )
      // The thread has a title now, and has moved to the top of the list.
      await this.#readThreads()
    } catch (e) {
      if (isLocked(e)) {
        await handle(e)
        // Accepted, then interrupted. The prompt was written down before the
        // model was called, so it is not lost and must not be put back in
        // the composer to be asked twice.
        return true
      }
      reply.error = e instanceof Error ? e.message : String(e)
    } finally {
      this.#words.flush()
      this.busy = false
      this.#reply = null
      // A card still open when the turn ends is stranded: the run has gone,
      // so no result can arrive and no answer can reach it.
      settle(reply)
    }
    return true
  }

  /** The reply being streamed into, while there is one. For `stop`. */
  #reply: Turn | null = null

  /**
   * Stop the turn that is running.
   *
   * Marked on the turn before the request goes, so the panel says "Stopped"
   * at once rather than after a round trip, and so `settle` draws a card
   * that was still running as stopped rather than failed. The turn then
   * ends the ordinary way -- the service sends `finished` with whatever had
   * been said -- which is what clears `busy`.
   *
   * A spoken turn is stopped the same way. If the service says there was
   * nothing of that kind to stop, the mark comes off again, so a reply that
   * carries on is not drawn as stopped.
   */
  async stop() {
    const typed = this.#reply
    const reply = typed ?? this.#spoken
    if (!this.busy || !reply || !this.conversationId || reply.stopped) return
    reply.stopped = true
    try {
      const reached = await api.cancelTurn(this.conversationId)
      if (!reached && !typed) reply.stopped = false
    } catch (e) {
      await handle(e)
    }
  }

  // ── A turn spoken aloud ─────────────────────────────────────────────
  //
  // The voice session runs its own turns and tells the window about them
  // (`voice.svelte.ts`), so what `send` does for a typed turn -- push the
  // question, push a live reply, fold the stream into it -- is done here in
  // pieces, by whoever is hearing the events.

  /** The reply a spoken turn is streaming into, while there is one. */
  #spoken: Turn | null = null

  /**
   * Somebody has said something out loud: draw it as their message, and open
   * the reply it is about to get.
   *
   * A reply still open from before is settled first -- a person who talks over
   * the assistant starts a new turn, and the old one must not be left
   * spinning above it.
   */
  beginSpoken(text: string) {
    this.endSpoken()
    this.error = null
    this.busy = true
    this.turns.push(saidNow(emptyTurn('user', this.#nextLocalId(), text)))
    // Pushed first and read back, for the reason `send` gives: `turns` is
    // `$state`, and only the proxy the array hands out is watched.
    this.turns.push(liveTurn(this.#nextLocalId()))
    this.#spoken = this.turns[this.turns.length - 1]!
  }

  /**
   * One thing from the spoken turn, folded into its reply as a typed turn's
   * stream is. `finished` and `failed` end it. Nothing is drawn for an event
   * that arrives with no turn open.
   */
  applySpoken(event: AgentEvent) {
    const reply = this.#spoken
    if (!reply) return
    this.#fold(reply, event)
    if (event.type === 'finished' || event.type === 'failed') this.endSpoken()
  }

  /** The person talked over reply `messageId`: it now reads what they heard. */
  cutSpoken(messageId: string, text: string) {
    // What was held back was said before the cut, and the cut replaces it.
    this.#words.flush()
    cutReply(this.turns, messageId, text)
  }

  /**
   * The spoken turn is over, one way or another. A card still open is
   * stranded and is settled, as `send` does after its request returns.
   */
  endSpoken() {
    const reply = this.#spoken
    if (!reply) return
    this.#words.flush()
    this.#spoken = null
    // Not while a typed turn is running beside it: that one clears it.
    if (this.#reply === null) this.busy = false
    settle(reply)
  }

  /**
   * A conversation changed: its title was written, which happens a moment
   * after its first answer, or it was renamed or carried on elsewhere. The
   * list alone is read again, never the thread on screen; and not during a
   * turn, which reads it when it ends.
   */
  async threadsChanged() {
    if (!this.ready || this.busy) return
    await this.refreshThreads()
  }

  /** The reads of the list, so that an older one never lands over a newer. */
  #listing = latest()

  async #readThreads() {
    const token = this.#listing.next()
    const threads = await api.conversations(this.selecting ? undefined : LISTED)
    if (this.#listing.isCurrent(token)) this.threads = threads
  }

  /** Read the thread list again: a spoken turn gives a new thread its title. */
  async refreshThreads() {
    try {
      await this.#readThreads()
    } catch (e) {
      await quietly(e)
    }
  }

  /**
   * An id for a turn the vault has not named yet.
   *
   * Unique per turn rather than a shared literal, because the panel keys its
   * `{#each}` on it: two turns sharing one key is a runtime error that takes
   * the whole render down, and a turn keeps its local id whenever a request
   * fails before the backend reports the real one.
   */
  #localSeq = 0
  #nextLocalId(): string {
    this.#localSeq += 1
    return `local-${this.#localSeq}`
  }

  /**
   * Answer a confirmation: confirm, decline, or -- for a card that offers it
   * -- park the call as a proposal for later. See `docs/plans/dreaming.md`'s
   * Phase 5. `'always'` is a yes that also adds the question's website to the
   * safe websites; only a card with a `site` offers it, and the backend reads
   * it as a plain yes for one that does not.
   *
   * A false result means nothing was waiting any more — the turn was
   * cancelled between the question and the click — so the card is marked
   * rather than left with buttons that do nothing.
   */
  async confirm(callId: string, answer: 'confirm' | 'decline' | 'later' | 'always') {
    const card = this.turns.flatMap((t) => t.cards).find((c) => c.callId === callId)
    if (!card || card.state !== 'waiting') return
    // Marked before the round trip so a second click cannot answer twice.
    const yes = answer === 'confirm' || answer === 'always'
    card.state = yes ? 'running' : answer === 'later' ? 'later' : 'declined'
    // `site` is what the card offered; `trusted` is what this answer asked
    // to add -- the card says it was added only once the settings show it.
    if (answer === 'always') card.trusted = card.site ?? null
    try {
      const answered = await api.confirmToolCall(
        callId,
        yes,
        answer === 'later',
        answer === 'always',
      )
      if (!answered) {
        card.state = 'failed'
        card.trusted = null
      }
    } catch (e) {
      card.trusted = null
      await handle(e)
    }
  }

  /**
   * The words streaming in, drawn once a frame rather than once a fragment;
   * see `DeltaBatch`. Flushed before anything else touches the turn.
   */
  #words = new DeltaBatch()

  /**
   * Fold an event into the turn it belongs to -- and, when it is the end of a
   * call somebody answered "Always allow", read the settings. The service
   * saves the website as it takes that answer, and by the time the call has
   * finished it has either done so or logged why not; nothing sooner says
   * which, so this is the one read, and the card's note waits for it.
   */
  #fold(turn: Turn, event: AgentEvent) {
    if (event.type === 'delta' || event.type === 'thinking') return this.#words.add(turn, event)
    // Anything else lands after the words that came before it.
    this.#words.flush()
    applyEvent(turn, event)
    if (event.type !== 'toolFinished') return
    // Told how to say a word: the list Settings draws is the store's.
    if (event.name === 'remember_pronunciation' && event.ok) {
      void this.#reloadSettings()
      return
    }
    if (turn.cards.some((c) => c.callId === event.callId && c.trusted)) void this.#reloadSettings()
  }

  /**
   * Read the settings again once an answer has changed them behind this
   * store's back -- "always allow" adds a website -- so Settings and the
   * card's note show what is stored. A failure here changes nothing: the
   * settings stay as they were and the note stays unsaid.
   */
  async #reloadSettings() {
    try {
      this.#keep(await api.agentSettings())
    } catch (e) {
      await quietly(e)
    }
  }

  // ── Settings ──────────────────────────────────────────────────────────

  async saveSettings(settings: AgentSettings) {
    this.#keep(await api.saveAgentSettings(settings))
  }

  /** Changes on their way to the vault, oldest first. */
  #changes: Partial<AgentSettings>[] = []
  #saving: Promise<unknown> = Promise.resolve()
  /** What the vault was last known to hold, without those changes. */
  #kept: AgentSettings | null = null
  /** Counts the locks, so that a save begun before one lands nowhere after. */
  #round = 0

  /** The vault holds `stored`: draw it, with what is still waiting over it. */
  #keep(stored: AgentSettings) {
    this.#kept = stored
    this.settings = Object.assign({}, stored, ...this.#changes) as AgentSettings
  }

  /**
   * Change some of the assistant's settings and save them at once.
   *
   * What several pages of Settings save through: the time zone is General's,
   * quiet hours Notifications', the web switches Web search's. The backend
   * saves the settings whole, so each save reads what is stored and puts only
   * `patch` on it -- a page's older copy never undoes what another page, or
   * another window, has saved since. One at a time, in order.
   *
   * Drawn at once, and taken back if the save is refused. Answers whether it
   * was saved; a refusal has been said by then.
   */
  async change(patch: Partial<AgentSettings>): Promise<boolean> {
    if (!this.settings) return false
    // Nothing waiting: what is drawn is what the vault holds.
    if (this.#changes.length === 0) this.#kept = this.settings
    this.#changes.push(patch)
    this.settings = { ...this.settings, ...patch }
    const round = this.#round
    const save = this.#saving.then(async () => {
      if (round !== this.#round) return false
      let stored = this.#kept
      try {
        stored = await api.agentSettings()
        // Locked while it was read, and perhaps another vault opened since:
        // these are not that one's settings to write.
        if (round !== this.#round) return false
        stored = await api.saveAgentSettings({ ...stored, ...patch })
        // Whether it is proactive, its quiet hours and the time zone decide
        // its day, which What it did and About you draw.
        if (assistantDay.loaded) void assistantDay.refresh()
        return true
      } catch (e) {
        await handle(e)
        return false
      } finally {
        if (round === this.#round) {
          this.#changes = this.#changes.filter((c) => c !== patch)
          if (stored) this.#keep(stored)
        }
      }
    })
    this.#saving = save
    return save
  }

  /**
   * How often feedback may come and where it may look. Not `saveSettings`:
   * like the safe websites, the backend keeps what is stored for feedback
   * when the rest is saved whole, so another window's older copy never puts
   * a choice back.
   */
  async saveGrowth(growth: GrowthSettings) {
    this.#keep(await api.saveGrowthSettings(growth))
  }

  /**
   * Let the assistant open pages on `site` without asking. `site` may be an
   * address or a host; what the backend stores is in the settings it answers
   * with. Throws its refusal -- "not a website's address" -- for the pane to
   * show beside the box that was typed in.
   *
   * Not `saveSettings`: the list is the backend's to change only through
   * these two, so saving the pane's other settings never carries it.
   */
  async trustSite(site: string) {
    this.#keep(await api.trustSite(site))
  }

  /** Take `site` off the safe websites. Throws as `trustSite` does. */
  async untrustSite(site: string) {
    this.#keep(await api.untrustSite(site))
  }

  /** Let `site` be read in the person's own browser. Throws as `trustSite` does. */
  async allowOwnBrowserSite(site: string) {
    this.#keep(await api.allowOwnBrowserSite(site))
  }

  /** Ask again before `site` is read there. Throws as `trustSite` does. */
  async forgetOwnBrowserSite(site: string) {
    this.#keep(await api.forgetOwnBrowserSite(site))
  }

  /**
   * Have every voice say `word` as `say`. Throws the backend's refusal for
   * the pane to show. Like the safe websites, never part of `saveSettings`:
   * the assistant can add one while the pane is open.
   */
  async setPronunciation(word: string, say: string) {
    this.#keep(await api.setPronunciation(word, say))
  }

  /** Let the voices say `word` their own way again. Throws as `setPronunciation` does. */
  async removePronunciation(word: string) {
    this.#keep(await api.removePronunciation(word))
  }

  async loadMemories() {
    try {
      this.memories = await api.memories()
    } catch (e) {
      await handle(e)
    }
  }

  async forget(id: string) {
    try {
      await api.deleteMemory(id)
      this.memories = this.memories.filter((m) => m.id !== id)
    } catch (e) {
      await handle(e)
    }
  }
}

export const agent = new AgentState()
