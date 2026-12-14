<script lang="ts">
  // A phone's way to answer an open thread: a bar at the foot of the reading
  // pane that stays put however long the thread is, so what to do next is
  // never a scroll away. A round button at the left reads the thread aloud,
  // then a pill -- how to answer (a menu), the likely answer's name (opens it), and
  // a round filled microphone at its right end, which answers by voice.
  //
  // Reply by voice is one tap: the microphone starts listening inside the tap
  // (a browser lets a page record only from one), the bar turns into what is
  // being heard, and "Write reply" -- or a silence -- opens the reply and has
  // it written from the words (`mailwrite.writeOnNextCompose`). Nothing said
  // is lost to a failure: the words stay in the panel with a way to try again.
  //
  // MailView draws it on a phone only, with a thread open, a message to answer
  // and no reply being written. Beside a pointer the toolbar above the thread
  // has these buttons.

  import { onDestroy, tick, untrack } from 'svelte'
  import { accounts } from '../lib/accounts.svelte'
  import { dictation } from '../lib/dictation.svelte'
  import { listening } from '../lib/listen.svelte'
  import { mail } from '../lib/mail.svelte'
  import { defaultReplyAll } from '../lib/mail-reply'
  import { mailwrite } from '../lib/mailwrite.svelte'
  import { menu } from '../lib/menu.svelte'
  import type { MenuItem } from '../lib/menu'
  import { app, errorMessage, handle } from '../lib/state.svelte'
  import type { MailMessageDetail, ThreadDetail } from '../lib/types'
  import { voice } from '../lib/voice.svelte'
  import Icon from './Icon.svelte'

  let {
    open,
    newest,
    canListen,
    listeningThread,
    onlisten,
  }: {
    open: ThreadDetail
    /** The message an answer is to. */
    newest: MailMessageDetail
    /** The thread can be read to a summary (summaries are on, and there is a
     *  speaker). */
    canListen: boolean
    /** The thread's summary is being read now. */
    listeningThread: boolean
    /** Start or stop the thread's summary. */
    onlisten: () => void
  } = $props()

  // ── How to answer ────────────────────────────────────────────────

  type Way = 'reply' | 'all'

  const way = $derived<Way>(
    defaultReplyAll(newest, accounts.ownAddresses(newest.accountId)) ? 'all' : 'reply',
  )

  function answer(next: Way | 'forward') {
    if (next === 'forward') void mail.forward(newest.id).catch((e: unknown) => handle(e))
    else void mail.reply(newest.id, next === 'all').catch((e: unknown) => handle(e))
  }

  /** What the menu offers, each opening that answer at once. */
  function answerMenu(withForward: boolean): MenuItem[] {
    const items: MenuItem[] = [
      {
        label: 'Reply',
        icon: 'reply',
        checked: !withForward && spokenWay === 'reply',
        run: () => (withForward ? answer('reply') : (spokenWay = 'reply')),
      },
      {
        label: 'Reply all',
        icon: 'reply-all',
        checked: !withForward && spokenWay === 'all',
        run: () => (withForward ? answer('all') : (spokenWay = 'all')),
      },
    ]
    if (withForward) items.push({ label: 'Forward', icon: 'forward', run: () => answer('forward') })
    return items
  }

  function showMenu(e: MouseEvent, withForward: boolean) {
    if (menu.at) {
      menu.close()
      return
    }
    menu.show(e, answerMenu(withForward))
  }

  // ── Listening to it ──────────────────────────────────────────────

  /** With no summary to read (writing help is off), the newest message is read
   *  as it was written. */
  const readsMessage = $derived(!canListen && listening.available)
  const reading = $derived(
    canListen
      ? listeningThread
      : listening.isReading({ type: 'mailMessage', messageId: newest.id }),
  )
  const preparing = $derived(reading && listening.state === 'preparing')
  const listenLabel = $derived(
    reading
      ? 'Stop reading aloud'
      : canListen
        ? 'Listen to a summary of this thread'
        : 'Listen to the newest message',
  )

  function listen() {
    if (canListen) {
      onlisten()
      return
    }
    if (reading) listening.stop()
    else
      void listening.start(
        { type: 'mailMessage', messageId: newest.id },
        newest.subject || open.thread.subject || '(no subject)',
      )
  }

  // ── Answering by voice ───────────────────────────────────────────

  const owner = `mail-reply-bar-${Math.random().toString(36).slice(2)}`
  const hearing = $derived(dictation.active && dictation.owner === owner)
  /** The microphone is another's: voice mode, or a field being dictated into. */
  const micBusy = $derived(voice.active || app.screen !== 'main' || (dictation.active && !hearing))

  /** The words, an answer being opened for them, or an answer that could not
   *  be opened -- kept with why, so nothing said is lost. */
  let opening = $state(false)
  const NOT_OPENED = 'Could not open your reply'
  let stuck = $state<{ text: string; heading: string; error: string } | null>(null)

  /** What the voice answer is for, fixed when the microphone was pressed:
   *  words said about one message never go into the answer to another. */
  let target: { messageId: string; threadId: string } | null = null
  /** How the voice answer goes out, fixed then too: a message arriving
   *  meanwhile does not turn a Reply into a Reply all. Only the panel's own
   *  menu changes it. */
  let spokenWay = $state<Way>('reply')
  let reported = false

  function startVoice() {
    if (micBusy || hearing || opening) return
    stuck = null
    target = { messageId: newest.id, threadId: open.thread.id }
    spokenWay = way
    reported = false
    // Not awaited before it starts: this is inside the tap.
    void dictation
      .start(owner, (text, reason) => {
        if (reason === 'cancelled') return
        const said = text.trim()
        if (reason === 'failed') {
          reportOnce(dictation.error ?? 'Dictation stopped unexpectedly.')
          if (said) {
            stuck = {
              text: said,
              heading: 'Stopped listening',
              error: dictation.error ?? 'Dictation stopped.',
            }
          }
          return
        }
        if (said) void writeFrom(said)
      })
      .then(() => {
        if (!dictation.active) reportOnce(dictation.error)
      })
  }

  function reportOnce(message: string | null) {
    if (!message || reported) return
    reported = true
    void handle(new Error(message))
  }

  /** Open the answer, in the way chosen by now, and hand it the words. */
  async function writeFrom(text: string) {
    const aim = target
    // Another thread: not what was spoken to. A message that arrived in this
    // one meanwhile changes nothing: the answer is to the one it was said to.
    if (!aim || aim.threadId !== open.thread.id) {
      stuck = {
        text,
        heading: NOT_OPENED,
        error: 'The conversation changed while you were talking.',
      }
      return
    }
    opening = true
    stuck = null
    mailwrite.writeOnNextCompose(text, aim.messageId)
    try {
      await mail.reply(aim.messageId, spokenWay === 'all')
      if (!mail.composing) throw new Error('The reply could not be opened.')
    } catch (e) {
      mailwrite.dropWriteOnNextCompose()
      stuck = { text, heading: NOT_OPENED, error: errorMessage(e) }
      opening = false
      return
    }
    // The sheet takes it as it appears; one that has not by now is not coming.
    await tick()
    mailwrite.dropWriteOnNextCompose()
    opening = false
    target = null
  }

  function finish() {
    dictation.stop()
  }

  function cancelVoice() {
    dictation.cancel()
    stuck = null
    target = null
  }

  const stateWord = $derived(
    opening
      ? 'Opening your reply…'
      : stuck
        ? stuck.heading
        : dictation.state === 'hearing'
          ? 'Hearing…'
          : dictation.state === 'finishing'
            ? 'Finishing…'
            : 'Listening…',
  )

  /** What the panel shows of the words: heard now, or the ones kept. */
  const words = $derived(stuck ? stuck.text : hearing ? dictation.text : '')

  // The newest words stay in sight as they come.
  let transcript: HTMLElement | undefined = $state()
  $effect(() => {
    void words
    const el = transcript
    if (el) el.scrollTop = el.scrollHeight
  })

  // Another thread, or a lock: nothing being said goes with it.
  const threadId = $derived(open.thread.id)
  $effect(() => {
    const id = threadId
    untrack(() => {
      if (target && target.threadId !== id && hearing) cancelVoice()
    })
  })
  onDestroy(() => {
    if (untrack(() => hearing)) dictation.cancel()
  })

  const panel = $derived(hearing || opening || stuck !== null)
</script>

<div class="bar" class:panel role="group" aria-label="Answer this conversation">
  {#if panel}
    <div class="voice">
      <div class="head">
        <span class="dot" class:live={hearing && dictation.state !== 'finishing'} aria-hidden="true"
        ></span>
        <span class="state" role="status" aria-live="polite">{stateWord}</span>
        <button
          class="mode"
          aria-haspopup="menu"
          aria-label="Answering with {spokenWay === 'all' ? 'Reply all' : 'Reply'}. Change"
          disabled={opening}
          onclick={(e) => showMenu(e, false)}
        >
          <Icon name={spokenWay === 'all' ? 'reply-all' : 'reply'} size={16} />
          {spokenWay === 'all' ? 'Reply all' : 'Reply'}
          <span class="down"><Icon name="chevron" size={11} /></span>
        </button>
      </div>
      <div class="transcript" bind:this={transcript} aria-label="What you said" tabindex="-1">
        {#if words}
          <p>{words}</p>
        {:else}
          <p class="hint">Say what your reply should be</p>
        {/if}
      </div>
      {#if stuck}
        <p class="problem" role="alert">{stuck.error} Your words are kept.</p>
      {/if}
      <div class="buttons">
        <button
          class="cancel"
          disabled={opening}
          onclick={cancelVoice}
          aria-label={stuck ? 'Throw away what you said' : 'Cancel, and throw away what you said'}
        >
          {stuck ? 'Discard' : 'Cancel'}
        </button>
        {#if stuck}
          <button class="write" onclick={() => stuck && void writeFrom(stuck.text)}>
            Try again
          </button>
        {:else}
          <button
            class="write"
            disabled={opening || dictation.state === 'finishing' || !hearing}
            onclick={finish}
            aria-label="Write the reply from what you said"
          >
            <Icon name="sparkle" size={16} />
            Write reply
          </button>
        {/if}
      </div>
    </div>
  {:else}
    {#if canListen || readsMessage}
      <button
        class="round"
        class:on={reading}
        class:busy={preparing}
        aria-label={listenLabel}
        aria-pressed={reading}
        title={listenLabel}
        onclick={listen}
      >
        <Icon name={preparing ? 'refresh' : reading ? 'stop' : 'play'} size={18} />
      </button>
    {/if}
    <div class="pill">
      <button
        class="mode"
        aria-haspopup="menu"
        aria-label="Choose how to answer: Reply, Reply all or Forward"
        onclick={(e) => showMenu(e, true)}
      >
        <Icon name={way === 'all' ? 'reply-all' : 'reply'} size={18} />
        <span class="down"><Icon name="chevron" size={11} /></span>
      </button>
      <button class="go" onclick={() => answer(way)}>
        {way === 'all' ? 'Reply all' : 'Reply'}
      </button>
      {#if dictation.available}
        <button
          class="mic"
          disabled={micBusy}
          aria-label="Reply by voice"
          title={micBusy ? 'The microphone is in use' : 'Reply by voice'}
          onclick={startVoice}
        >
          <Icon name="mic" size={20} />
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* Not drawn on a desktop at all: MailView leaves it out. Under the thread's
     scroll, so it is always in sight, and above the app's bottom bar, which
     is outside the pane. */
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) calc(var(--sp-3) + var(--safe-right)) var(--sp-2)
      calc(var(--sp-3) + var(--safe-left));
    border-top: 1px solid var(--border);
    background: var(--bg-raised);
  }
  .bar.panel {
    align-items: stretch;
  }

  .round {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    background: var(--bg-hover);
    color: var(--fg-muted);
  }
  .round.on {
    border-color: transparent;
    background: color-mix(in oklab, var(--accent) 16%, transparent);
    color: var(--accent);
  }
  .round.busy :global(svg) {
    animation: ky-spin 0.9s linear infinite;
  }

  .pill {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 44px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
  }
  .pill .mode {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 100%;
    padding: 0 var(--sp-2) 0 var(--sp-4);
    border-radius: var(--radius-pill) 0 0 var(--radius-pill);
    color: var(--fg-muted);
  }
  .down {
    display: grid;
    transform: rotate(90deg);
  }
  .go {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 var(--sp-2);
    font-size: var(--text-base);
    font-weight: 600;
    text-align: left;
    white-space: nowrap;
  }
  .mic {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin: -1px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .mic:disabled {
    opacity: 0.45;
  }
  .round:active,
  .pill .mode:active,
  .go:active {
    background: var(--bg-active);
  }

  /* What is being heard. */
  .voice {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 32px;
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--fg-faint);
  }
  .dot.live {
    background: var(--accent);
    animation: ky-pulse 1.4s ease-in-out infinite;
  }
  @keyframes ky-pulse {
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot.live,
    .round.busy :global(svg) {
      animation: none;
    }
  }
  .state {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
  .voice .mode {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .transcript {
    max-height: 35vh;
    min-height: 3.2em;
    overflow-y: auto;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    overscroll-behavior: contain;
  }
  .transcript p {
    margin: 0;
    font-size: var(--text-base);
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  .transcript .hint {
    color: var(--fg-subtle);
  }
  .problem {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
  }
  .buttons {
    display: flex;
    gap: var(--sp-2);
  }
  .cancel,
  .write {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 44px;
    padding: 0 var(--sp-4);
    border-radius: var(--radius-pill);
    font-size: var(--text-base);
    font-weight: 600;
  }
  .cancel {
    flex: none;
    border: 1px solid var(--border-strong);
    color: var(--fg-muted);
  }
  .write {
    flex: 1;
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .write:disabled,
  .cancel:disabled {
    opacity: 0.5;
  }
</style>
