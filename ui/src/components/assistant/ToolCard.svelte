<script lang="ts">
  // One thing the assistant did, or is asking to do.
  //
  // The card exists so that a turn which changed something says so in the
  // transcript rather than only in the prose around it — a model that claims
  // to have added a task and did not is a thing that happens, and the card is
  // the part that cannot lie about it.
  //
  // Its most important state is `waiting`. That is a call stopped before it
  // ran, and the buttons on it are the last point at which anything can be
  // undone, because this application has no undo.

  import { siteOf, sitesCover, toolLabel, type ToolCard } from '../../lib/assistant/agent'
  import { agent } from '../../lib/assistant/agent.svelte'
  import type { IconName } from '../../lib/icons'
  import { mail } from '../../lib/mail/mail.svelte'
  import Icon from '../ui/Icon.svelte'

  let {
    card,
    onanswer,
  }: {
    card: ToolCard
    onanswer: (answer: 'confirm' | 'decline' | 'later' | 'always') => void
  } = $props()

  /**
   * What the call is called, in the tense the card is in -- "Searching the
   * web for", "Listed tasks". Derived from the name rather than looked up;
   * see `toolLabel` for why, and for the few tools that say more.
   */
  const label = $derived(toolLabel(card.name, card.arguments, card.state))

  /**
   * The tools that reach outside the vault get a mark of their own. They
   * are the ones somebody scanning a long turn most wants to find: what it
   * looked up, and where.
   */
  const ICONS: Record<string, IconName> = {
    web_search: 'search',
    show_links: 'link',
    read_web_page: 'globe',
    get_weather: 'sun',
    // Another service, reached through a connection's MCP server.
    find_connection_tools: 'link',
    use_connection_tool: 'link',
  }
  /** Every browser tool is the web, and drawn as it. */
  const icon = $derived(
    ICONS[card.name] ??
      (card.name.startsWith('browser_') || card.name.startsWith('tab_') ? 'globe' : null),
  )

  /**
   * Whether this card is asking about something leaving the vault rather
   * than something being removed. Drawn in the accent colour rather than
   * the danger one, because these are a different kind of decision: one
   * asks "can this be undone" and the others ask "should this go out at
   * all". See `ConfirmKind` in `lib/types.ts`.
   */
  const outward = $derived(
    card.confirmKind === 'outward' ||
      card.confirmKind === 'search' ||
      card.confirmKind === 'fetch' ||
      card.confirmKind === 'type' ||
      card.confirmKind === 'click' ||
      card.confirmKind === 'routine' ||
      card.confirmKind === 'connection' ||
      card.confirmKind === 'keep' ||
      card.confirmKind === 'desktop' ||
      card.confirmKind === 'copy' ||
      card.confirmKind === 'control' ||
      card.confirmKind === 'relay' ||
      card.confirmKind === 'own_browser' ||
      card.confirmKind === 'place' ||
      card.confirmKind === 'place_name' ||
      card.confirmKind === 'enter' ||
      card.confirmKind === 'learn_app' ||
      card.confirmKind === 'shortcuts',
  )

  /** The question, and the button that says yes to it, per kind. */
  const ASKS = {
    destructive: {
      ask: 'Items that can be restored go to Recently deleted. The rest can’t be undone.',
      yes: 'Delete',
      icon: 'trash',
    },
    outward: { ask: 'This sends something to someone else.', yes: 'Send', icon: 'mail' },
    search: {
      ask: 'This sends words from your mail to a search engine.',
      yes: 'Search',
      icon: 'search',
    },
    fetch: {
      ask: 'Jatayu chose this web address. The site will see everything in it.',
      yes: 'Open',
      icon: 'globe',
    },
    type: {
      ask: 'The site sees this as soon as it’s typed. Check it’s the right site.',
      yes: 'Type',
      icon: 'globe',
    },
    click: {
      ask: 'Jatayu read something of yours here, so this click could send some of it.',
      yes: 'Click',
      icon: 'globe',
    },
    routine: {
      ask: 'This address didn’t come from you or a search. The routine will open it every run without asking.',
      yes: 'Save',
      icon: 'globe',
    },
    connection: {
      ask: 'This acts as you in a service you connected.',
      yes: 'Run',
      icon: 'link',
    },
    keep: {
      ask: 'Jatayu read someone else’s text here. Check that you want this saved.',
      yes: 'Save',
      icon: 'check',
    },
    rewrite: {
      ask: 'Jatayu read someone else’s text here. Check before it changes many transactions.',
      yes: 'Change',
      icon: 'wallet',
    },
    mail: {
      ask: 'Jatayu read someone else’s text here. Check before it moves or hides mail.',
      yes: 'Allow',
      icon: 'mail',
    },
    desktop: {
      ask: 'This types into your last window. Check the text.',
      yes: 'Type',
      icon: 'pencil',
    },
    copy: {
      ask: 'Jatayu read someone else’s text here. Check this before you paste it.',
      yes: 'Copy',
      icon: 'copy',
    },
    control: {
      ask: 'Jatayu will use your mouse and keyboard. Touch either one to stop it.',
      yes: 'Allow',
      icon: 'monitor',
    },
    relay: {
      ask: 'Check this is what you meant to send.',
      yes: 'Send',
      icon: 'mail',
    },
    own_browser: {
      ask: 'This site turned Jatayu away. Your browser can open the page in a tab behind yours, signed in if you are, and close it once it’s read.',
      yes: 'Read it there',
      icon: 'globe',
    },
    place: { ask: 'Check that this is the place you mean.', yes: 'Go', icon: 'monitor' },
    place_name: { ask: 'Jatayu will go there when you say it.', yes: 'Save', icon: 'check' },
    enter: { ask: 'In a chat, this sends what’s typed there.', yes: 'Press it', icon: 'monitor' },
    learn_app: {
      ask: 'This lasts for going places in this app, until you forget it in Settings.',
      yes: 'Allow',
      icon: 'monitor',
    },
    shortcuts: {
      ask: 'Jatayu checks that each one works before relying on it.',
      yes: 'Use these',
      icon: 'check',
    },
  } as const satisfies Record<string, { ask: string; yes: string; icon: IconName }>
  /**
   * A page question that is about a program or a file on this computer, not an
   * address: the gate names it "the application X" or "the file X".
   */
  const opensOnComputer = $derived(
    card.confirmKind === 'fetch' &&
      /^(the application |the file |a file from Files$)/.test(card.subject.trim()),
  )
  const asking = $derived(
    opensOnComputer
      ? {
          ask: 'You didn’t ask for this. Jatayu suggested it.',
          yes: 'Open',
          icon: 'globe' as const,
        }
      : ASKS[card.confirmKind ?? 'destructive'],
  )
  /**
   * The question as asked. A page question that can be answered "Always
   * allow" says what that does, once, here -- on the button it would be a
   * title nobody reads on a touch screen or a narrow rail.
   */
  const ask = $derived(
    card.confirmKind === 'own_browser'
      ? `${asking.ask} After that, most pages on ${siteOf(card.subject)} are read without asking.`
      : card.site
        ? `${asking.ask} “Always allow” opens any address on ${card.site} without asking again. ` +
          'Undo this in Settings → Web search.'
        : asking.ask,
  )
  /**
   * What "Always allow" did, said only when it is so: the settings the store
   * holds -- read again when the call finished -- cover the site. The service
   * logs a failed save and opens the page all the same, so the answer having
   * gone through is not the same as the site having been added.
   */
  const trustedNote = $derived(
    card.trusted && sitesCover(agent.settings?.safeSites ?? [], card.trusted)
      ? `${card.trusted} added to safe websites`
      : '',
  )
  /** One answer for several calls says so on its button. */
  const yes = $derived(card.name === 'confirm_together' ? `${asking.yes} all` : asking.yes)

  /**
   * A question's subject is one line naming what the call acts on -- drawn
   * in bold beside the label, as it always was -- and, for a message about
   * to be sent or an invitation's description, the whole of that text on
   * the lines after it. The backend sends all of it on purpose (a preview
   * is what injected text hides below), so none of it is cut here: it gets
   * a block of its own that keeps its line breaks and scrolls.
   */
  const newline = $derived(card.subject.indexOf('\n'))
  const subjectLine = $derived(newline < 0 ? card.subject : card.subject.slice(0, newline))
  const subjectText = $derived(newline < 0 ? '' : card.subject.slice(newline + 1).trim())
</script>

<!-- A question stopped for an answer is announced when it appears: the rest of the log is not. -->
<div
  class="card"
  role={card.state === 'waiting' ? 'alert' : undefined}
  class:waiting={card.state === 'waiting'}
  class:outward
  class:bad={card.state === 'failed'}
>
  <div class="row">
    {#if card.state === 'running'}
      <span class="spin" aria-hidden="true"></span>
    {:else if icon}
      <span class="mark" data-state={card.state}><Icon name={icon} size={13} weight={1.9} /></span>
    {:else}
      <span class="dot" data-state={card.state} class:outward></span>
    {/if}
    <!-- The label and what came of it share a line when both fit. A result
         that does not -- a remembered fact is a whole sentence -- drops to a
         line of its own under the label and wraps there, rather than
         squeezing the label down to one letter a line. -->
    <div class="text">
      <span class="what">
        {label.text}
        <!-- A question names its subject in full -- the whole address a page
             would be fetched from, the task a delete would remove -- because
             that is what is being decided. Otherwise the short form: a host,
             a query, a place. -->
        {#if card.subject}<b>{subjectLine}</b>{:else if label.detail}<b>{label.detail}</b>{/if}
      </span>
      {#if card.state === 'done' && card.mailLink}
        <!-- What the plan calls "the transcript links to what the assistant
             did": a mail write's own result named a thread, so the sentence
             that already describes it opens Mail there rather than sitting
             inert beside a card nobody can act on. -->
        <button
          class="said link"
          onclick={() => void mail.openFromElsewhere(card.mailLink!.threadId)}
        >
          {card.summary || `Opened ${card.mailLink.subject}`} &rarr;
        </button>
      {:else if card.state === 'done' && card.summary}
        <span class="said">{card.summary}</span>
      {:else if card.state === 'failed'}
        <span class="said bad">{card.summary || 'Couldn’t finish'}</span>
      {:else if card.state === 'declined'}
        <span class="said">Not allowed</span>
      {:else if card.state === 'later'}
        <span class="said">Saved for later, in Needs you</span>
      {:else if card.state === 'stopped'}
        <span class="said">Stopped</span>
      {/if}
      {#if trustedNote}
        <!-- What "Always allow" did, beside whatever the page came to: it
             stays true even if the page itself then failed to open. -->
        <span class="said note">{trustedNote}</span>
      {/if}
    </div>
  </div>

  {#if card.state === 'waiting'}
    {#if subjectText}
      <!-- Only while it is being decided: once answered, the card goes
           back to being one line in the transcript. -->
      <div class="long">{subjectText}</div>
    {/if}
    <p class="ask">{ask}</p>
    <div class="answer">
      <button class="btn btn-sm btn-outline no" onclick={() => onanswer('decline')}>Don’t</button>
      {#if card.canPark}
        <button class="btn btn-sm later" onclick={() => onanswer('later')}>Later</button>
      {/if}
      <button
        class="btn btn-sm yes"
        class:btn-danger={!outward}
        class:btn-primary={outward}
        onclick={() => onanswer('confirm')}
      >
        <Icon name={asking.icon} size={13} />
        {yes}
      </button>
    </div>
    {#if card.site}
      <!-- On a line of its own, as a pill: a fourth button beside these
           would not fit the rail, and it is not the answer a misread click
           should land on. -->
      <button class="btn btn-sm btn-outline always" onclick={() => onanswer('always')}>
        <Icon name="check" size={12} />
        <span class="always-text">Always allow {card.site}</span>
      </button>
    {/if}
  {/if}
</div>

<style>
  /* A step is one quiet line in the transcript, with nothing round it. */
  .card {
    padding: 2px 0;
    font-size: var(--text-sm);
  }
  /* A question is not a log line, so it does not look like one: it is a card,
     and its answers say what kind of decision it is. */
  .card.waiting {
    margin: var(--sp-1) 0;
    padding: var(--sp-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }

  /* The mark is pinned to the label's first line rather than centred on the
     whole card, which once the result has wrapped is two lines or more. Each
     mark below is offset by half of what its own height leaves of a line. */
  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    min-width: 0;
  }
  .text {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: baseline;
    column-gap: var(--sp-2);
    min-width: 0;
  }
  .what {
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .what b {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .waiting .what,
  .waiting .what b {
    color: var(--fg);
  }
  /* Free to shrink, so that once it has a line of its own it wraps inside it
     instead of running off the card. Right-aligned while it shares the
     label's line, as before. */
  .said {
    margin-left: auto;
    min-width: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }
  .said.bad {
    color: var(--danger);
  }
  /* A second note after the first stays beside it at the right-hand end,
     rather than sharing the free space with it. */
  .said + .said.note {
    margin-left: 0;
  }
  /* A card's own summary, made a link when a mail write named a thread --
     same size and place as the plain `.said` text, just clickable and in
     the accent colour that says "this goes somewhere". */
  button.said.link {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    font-size: var(--text-xs);
    color: var(--accent);
    cursor: pointer;
  }
  button.said.link:hover {
    text-decoration: underline;
  }

  /* A running call turns, rather than blinks: a dot pulsing at the same
     rate as every other dot in a long turn reads as decoration, and the one
     thing this card has to say while it runs is "still going". */
  .spin {
    width: 10px;
    height: 10px;
    flex: none;
    margin-top: calc((1lh - 10px) / 2);
    border: 1.5px solid color-mix(in oklab, var(--accent) 25%, transparent);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: ky-spin 0.8s linear infinite;
  }
  .mark {
    display: grid;
    flex: none;
    height: 1lh;
    place-items: center;
    color: var(--fg-subtle);
  }
  .mark[data-state='failed'] {
    color: var(--danger);
  }
  .dot {
    width: 6px;
    height: 6px;
    flex: none;
    margin-top: calc((1lh - 6px) / 2);
    border-radius: 50%;
    background: var(--fg-faint);
  }
  .dot[data-state='running'] {
    background: var(--accent);
    animation: pulse 1.1s ease-in-out infinite;
  }
  .dot[data-state='done'] {
    background: var(--fg-faint);
  }
  .dot[data-state='failed'],
  .dot[data-state='waiting'] {
    background: var(--danger);
  }
  .dot[data-state='waiting'].outward {
    background: var(--accent);
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 0.3;
    }
    50% {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot[data-state='running'] {
      animation: none;
    }
    .spin {
      animation: pulse 1.1s ease-in-out infinite;
    }
  }

  /* The text a question is about -- a message's whole body, an
     invitation's description -- as written, line breaks and all, scrolling
     inside the card rather than stretching it past the panel. */
  .long {
    max-height: 16rem;
    margin-top: var(--sp-2);
    padding: var(--sp-2);
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--fg);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .ask {
    margin: var(--sp-2) 0 0;
    color: var(--fg-muted);
  }
  .answer {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  /* Declining stands alone at the near end: it is the recoverable answer,
     well away from the one that cannot be taken back. */
  .no {
    justify-content: center;
    margin-right: auto;
  }
  /* The quiet third answer: no border colour of its own, so it never reads
     as urgently as "don't" or as committing as "delete"/"send". */
  .later {
    flex: none;
  }
  .yes {
    flex: none;
  }
  /* The shared pill, kept to the card's width: a long host name shortens
     rather than pushing the card wider than the rail. */
  .always {
    max-width: 100%;
    margin-top: var(--sp-2);
  }
  .always-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* A phone: the answers to a question are buttons a thumb can tell apart,
     on a line of their own if the three do not fit side by side. */
  :global([data-phone]) .card.waiting {
    padding: var(--sp-3);
  }
  :global([data-phone]) .answer {
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  :global([data-phone]) .answer button {
    min-height: 44px;
    padding: 0 var(--sp-4);
    font-size: var(--text-base);
    justify-content: center;
  }
  :global([data-phone]) .long {
    max-height: 40dvh;
  }
  :global([data-phone]) button.said.link {
    min-height: 36px;
    font-size: var(--text-sm);
  }
</style>
