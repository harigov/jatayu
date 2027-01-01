<script lang="ts">
  // One turn of the conversation, as `ChatThread` draws each: what was said,
  // or what the assistant did about it and answered. What outlives a turn
  // being drawn -- which are unfolded, the copy tick, the files looked up,
  // the jobs, the clock -- is the thread's, and comes in from there.

  import {
    activity,
    choicesOf,
    elapsed,
    isChoices,
    isPlan,
    madeInfographics,
    madePictures,
    planOf,
    shownLinks,
    waitingForAnswer,
    workSummary,
    type Turn,
  } from '../../lib/assistant/agent'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { pictures } from '../../lib/ui/pictures.svelte'
  import { fileUrl, fileVersion, mediaUrl, thumbnailUrl } from '../../lib/api'
  import InfographicFrame from './InfographicFrame.svelte'
  import { splitDigest } from '../../lib/assistant/dream'
  import { openEntryLink } from '../../lib/goals/plan-actions'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import { openExternal } from '../../lib/shell/open-external'
  import { isWebUrl, pageAskLabel, splitPageAsk } from '../../lib/assistant/page-ask'
  import type { ReaderPlaceRequest } from '../../lib/reader/reader.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { app } from '../../lib/state.svelte'
  import type { FileEntry, FileId, Job } from '../../lib/types'
  import { voice } from '../../lib/voice/voice.svelte'
  import ChatReply from './ChatReply.svelte'
  import FileCard from '../files/FileCard.svelte'
  import Icon from '../ui/Icon.svelte'
  import JobCard from './JobCard.svelte'
  import LinkCards from './LinkCards.svelte'
  import ToolCardView from './ToolCard.svelte'
  import WingPulse from '../ui/WingPulse.svelte'

  let {
    turn,
    entries,
    startedJobs,
    now,
    copied,
    unfolded,
    oncopy,
    onfold,
    onopen,
    onlinked,
    onsend,
  }: {
    turn: Turn
    /** The files turns carry, as the thread has looked them up. */
    entries: Record<FileId, FileEntry | null | undefined>
    /** Each job-starting call that has become its job, by call id. */
    startedJobs: Map<string, Job>
    /** The thread's clock, for how long a running turn has been at it. */
    now: number
    /** This turn's copy button has just been pressed. */
    copied: boolean
    /** Somebody has unfolded this turn's steps. */
    unfolded: boolean | undefined
    oncopy: () => void
    onfold: () => void
    onopen: (ids: FileId[], id: FileId) => void
    onlinked: (id: FileId, place: ReaderPlaceRequest, atMs: number | null) => void
    onsend: (text: string) => void
  } = $props()

  // ── Keeping a reply in Practice ─────────────────────────────────────

  /** What was selected in a reply as its button was pressed: on a phone the
   *  tap that follows puts the selection away before the click arrives. */
  let held = ''

  /** The words selected, when all of them are in the reply beside `button`;
   *  empty when nothing is, or the selection is somewhere else. */
  function selectedInReply(button: EventTarget | null): string {
    const reply = (button as HTMLElement).closest('article')?.querySelector('.reply')
    const selection = document.getSelection()
    if (!reply || !selection || selection.isCollapsed || selection.rangeCount === 0) return ''
    const range = selection.getRangeAt(0)
    if (!reply.contains(range.startContainer)) return ''
    if (!reply.contains(range.endContainer)) {
      // A triple click on the last line ends just past the reply, having
      // taken no words from there.
      const past = document.createRange()
      past.setStartAfter(reply)
      past.setEnd(range.endContainer, range.endOffset)
      if (past.toString().trim() !== '') return ''
    }
    return selection.toString().trim()
  }

  /** The selected words, else the whole reply. A keyboard's press has no
   *  pointer before it, so the selection is read then. */
  function keepReply(e: MouseEvent, reply: string) {
    const words = e.detail === 0 ? selectedInReply(e.currentTarget) : held
    const id = agent.conversationId
    held = ''
    void practice.keep(words || reply, {
      label: 'a chat with Jatayu',
      link: id ? { type: 'conversation', id } : null,
    })
  }

  // ── Folding a finished turn's steps ────────────────────────────────
  //
  // Three cards are a sentence and twelve are a wall. Once a turn is over,
  // more than a couple of steps fold under one line -- "Worked for 18s · 5
  // steps" -- and the answer is what the eye lands on. While it runs they
  // are all open, because then they *are* the answer so far.

  const FOLD_OVER = 2

  function foldable(turn: Turn, steps: number): boolean {
    return turn.phase === 'done' && steps > FOLD_OVER
  }

  /** A picture's tile: the catalog's own thumbnail when it has drawn one,
   *  else the small copy the model was shown -- named as the file is -- and
   *  only then the file itself, which may be a camera's whole frame. */
  function tileOf(turn: Turn, file: FileEntry): string {
    const copy = turn.pictures.find((p) => p.filename === file.name)
    return thumbnailUrl(file) ?? (copy ? mediaUrl(copy.blob) : fileUrl(file.id, fileVersion(file)))
  }

  /** How big a picture the assistant made is drawn: its own size, shrunk
   *  to fit -- one alone large enough to read, several as smaller tiles.
   *  Worked out here because a frame that shrinks to fit its picture takes
   *  the picture's full width from it before any CSS limit applies. */
  function fitted(file: FileEntry, alone: boolean): { width: number; height: number } | null {
    const { width, height } = file.media
    if (!width || !height) return null
    const [most, tallest] = alone ? [560, 480] : [240, 240]
    const k = Math.min(1, most / width, tallest / height)
    return { width: Math.round(width * k), height: Math.round(height * k) }
  }

  /** One of a turn's pictures, opened. A phone looks at it over the whole
   *  screen, with the turn's other pictures a swipe away; the rest is the
   *  thread's viewer. */
  function openPicture(ids: FileId[], id: FileId) {
    const shown = ids.flatMap((i) => {
      const file = entries[i]
      return file?.kind === 'image' ? [file] : []
    })
    const at = shown.findIndex((f) => f.id === id)
    if (!phone.on || at < 0) return onopen(ids, id)
    pictures.show(
      shown.map((f) => ({ src: fileUrl(f.id, fileVersion(f)), alt: f.caption || f.name })),
      at,
    )
  }

  /** A sent picture that is not in Files is a link, which a phone's shell
   *  cannot follow. */
  function lookAtSent(e: MouseEvent, at: number) {
    if (!phone.on) return
    e.preventDefault()
    pictures.show(
      turn.pictures.map((p) => ({ src: mediaUrl(p.blob), alt: p.filename })),
      at,
    )
  }

  /** On a reply: a press on one of its `files:` chips opens the file. One
   *  listener on the reply rather than one on each, because the chips
   *  arrive inside `{@html}` and are drawn again as the reply streams. */
  function chips(node: HTMLElement) {
    const onclick = (e: MouseEvent) => {
      const chip = e.target instanceof Element ? e.target.closest<HTMLElement>('.file-chip') : null
      if (chip?.dataset.entry) {
        e.preventDefault()
        void openEntryLink(chip.dataset.entry)
        return
      }
      const id = chip?.dataset.file
      if (!chip || !id) return
      e.preventDefault()
      // A place cited in a document, as digits; a chip without one has none
      // of these, and `Number(undefined)` is not a place.
      const place: ReaderPlaceRequest = {}
      const page = Number(chip.dataset.page)
      const block = Number(chip.dataset.block)
      if (page >= 1) place.page = page
      if (block >= 0) place.block = block
      // A time cited in a recording, in whole seconds as digits.
      const seconds = chip.dataset.seconds
      const atMs =
        seconds !== undefined && /^\d{1,9}$/.test(seconds) ? Number(seconds) * 1000 : null
      void onlinked(id, place, atMs)
    }
    node.addEventListener('click', onclick)
    return { destroy: () => node.removeEventListener('click', onclick) }
  }
</script>

<article class="turn {turn.role}">
  {#if turn.role === 'user'}
    <!-- A dream's opening message is its digest wearing a sentence.
         The words ahead of the marker are drawn as any other turn;
         what follows it is data the person did not write and would
         not otherwise see, so it is folded rather than dropped -- see
         `splitDigest` and docs/plans/dreaming.md. -->
    {@const asked = splitPageAsk(turn.text)}
    {@const { text, digest } = splitDigest(asked ? asked.text : turn.text)}
    {#if turn.files.length}
      <!-- What was handed over, as it is in Files. A picture is a tile
           and anything else a card, and each opens the viewer, with
           the message's other files a key away. A message that
           predates Files, or a vault without it, has its pictures
           below instead. -->
      {@const only = turn.files.length === 1 && entries[turn.files[0]!]?.kind === 'image'}
      <div class="sent" class:single={only}>
        {#each turn.files as id (id)}
          {@const file = entries[id]}
          {#if file?.kind === 'image'}
            <button class="picture" title={file.name} onclick={() => openPicture(turn.files, id)}>
              <img src={tileOf(turn, file)} alt={file.name} loading="lazy" />
            </button>
          {:else if file}
            <FileCard {file} compact onopen={() => onopen(turn.files, id)} />
          {:else if file === null}
            <span class="gone">This file was removed</span>
          {/if}
        {/each}
      </div>
    {:else if turn.pictures.length}
      <div class="pictures" class:single={turn.pictures.length === 1}>
        {#each turn.pictures as picture, i (picture.blob)}
          <a
            class="picture"
            href={mediaUrl(picture.blob)}
            target="_blank"
            rel="noreferrer"
            title={picture.filename}
            onclick={(e) => lookAtSent(e, i)}
          >
            <img
              src={mediaUrl(picture.blob)}
              alt={picture.filename}
              width={picture.width}
              height={picture.height}
              loading="lazy"
            />
          </a>
        {/each}
      </div>
    {/if}
    {#if text}<p class="said">{text}</p>{/if}
    {#if asked}
      <!-- A question asked in the browser about a page: the fence the
           model saw is drawn as one muted line naming the page. -->
      <p class="asked">
        {pageAskLabel(asked)}
        {#if isWebUrl(asked.url)}
          <a
            href={asked.url}
            target="_blank"
            rel="noopener noreferrer"
            aria-label="Open {asked.title || asked.url} in your browser"
            onclick={(e) => {
              e.preventDefault()
              void openExternal(asked.url)
            }}><Icon name="link" size={12} /></a
          >
        {/if}
      </p>
    {/if}
    {#if digest}
      <details class="digest">
        <summary>What Jatayu looked at</summary>
        <!-- Safe by the same construction as the reply below: see the
             note on `renderMarkdown` there. -->
        <!-- eslint-disable-next-line svelte/no-at-html-tags -->
        <div class="reply md">{@html renderMarkdown(digest, { linkHosts: true })}</div>
      </details>
    {/if}
  {:else if turn.role === 'system'}
    <!-- The application speaking, not either party: "Research
         finished: ..." when a job comes back. A quiet line between
         two rules rather than a bubble, so it never reads as
         something the person said. Only its first line is drawn; a
         longer one -- the words the follow-up was given -- is folded
         under it. -->
    {@const [first = '', ...rest] = turn.text.trim().split('\n')}
    {@const detail = rest.join('\n').trim()}
    <!-- What a job calls itself ("Watch: …", "Research finished: …") stands
         over the news rather than running into it. -->
    {@const said = /^((?:Watch|Project|Research)[^:«]{0,20}):\s*(.+)$/.exec(first)}
    <div class="sysline">
      <span class="spark" aria-hidden="true"><Icon name="sparkle" size={14} /></span>
      <div class="news">
        {#if said}<p class="from">{said[1]}</p>{/if}
        <!-- Safe by the same construction as the reply below. -->
        <div class="md" use:chips>
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          {@html renderMarkdown(said?.[2] ?? first, { linkHosts: true })}
        </div>
        {#if detail}
          <details>
            <summary>Details</summary>
            <p class="detail">{detail}</p>
          </details>
        {/if}
      </div>
    </div>
  {:else}
    {@const plan = planOf(turn)}
    {@const choices = choicesOf(turn)}
    {@const steps = turn.cards.filter((c) => !isPlan(c) && !isChoices(c))}
    <!-- A research call that has become its job is drawn as the job,
         below the reply, and is left out of what folds away: the card
         is the one step in a long turn somebody comes back to. -->
    {@const started = steps.filter((c) => startedJobs.has(c.callId))}
    {@const plain = steps.filter((c) => !startedJobs.has(c.callId))}
    {@const status = activity(turn)}
    {@const made = madePictures(turn)}
    {@const infographics = madeInfographics(turn)}
    {@const stills = new Set(infographics.map((g) => g.still))}
    {@const plainMade = made.filter((id) => !stills.has(id))}
    {@const links = shownLinks(turn)}

    {#if turn.thinking}
      <!-- The model's own reasoning, when its provider streams any.
           Folded, because it is how the answer was reached rather
           than the answer, and kept only for as long as the window
           is open -- the vault does not store it. -->
      <details class="reasoning">
        <summary>Show thinking</summary>
        <p>{turn.thinking}</p>
      </details>
    {/if}

    {#if plan}
      <!-- The plan, as one checklist that updates in place rather
           than a card per revision: see `planOf`. -->
      <ol class="plan" aria-label="Plan">
        {#each plan as step, i (i)}
          <li class={step.status}>
            <span class="box" aria-hidden="true">
              {#if step.status === 'done'}
                <Icon name="tick" size={12} weight={2.2} />
              {:else if step.status === 'active'}
                <span class="spin"></span>
              {/if}
            </span>
            <span>{step.text}</span>
          </li>
        {/each}
      </ol>
    {/if}

    {#if plain.length > 0}
      {#if foldable(turn, steps.length)}
        <button class="worked" aria-expanded={unfolded === true} onclick={onfold}>
          <span class="chev" class:open={unfolded}>
            <Icon name="chevron" size={12} weight={2} />
          </span>
          {workSummary(turn)}
        </button>
      {/if}
      {#if !foldable(turn, steps.length) || unfolded}
        <div class="steps">
          {#each plain as card (card.callId)}
            <ToolCardView
              {card}
              onanswer={(answer: 'confirm' | 'decline' | 'later' | 'always') =>
                void agent.confirm(card.callId, answer)}
            />
          {/each}
        </div>
      {/if}
    {/if}

    {#each infographics as graphic (graphic.callId)}
      <!-- An infographic, drawn live: the page the assistant wrote,
           sandboxed, with its picture one press away. -->
      <InfographicFrame
        page={graphic.page}
        title={entries[graphic.page]?.caption || entries[graphic.still]?.caption || 'Infographic'}
        onpicture={() => openPicture(made, graphic.still)}
        stillSrc={entries[graphic.still]
          ? fileUrl(graphic.still, fileVersion(entries[graphic.still]!))
          : ''}
      />
    {/each}

    {#if plainMade.length}
      <!-- What the turn made -- a picture from the image model, a
           drawing from an SVG or a page -- kept in Files and drawn
           here whole, ahead of the words about it: where a reopened
           thread has it too, since there the reply is a turn of its
           own after this one. Each opens the viewer, with the
           turn's others a key away. -->
      <div class="made" class:single={plainMade.length === 1}>
        {#each plainMade as id (id)}
          {@const file = entries[id]}
          {#if file}
            {@const size = fitted(file, plainMade.length === 1)}
            <button
              class="picture"
              title={file.caption || file.name}
              onclick={() => openPicture(made, id)}
            >
              <img
                src={fileUrl(file.id, fileVersion(file))}
                alt={file.caption || file.name}
                width={size?.width}
                height={size?.height}
                style:width={size ? `${size.width}px` : null}
                loading="lazy"
              />
            </button>
          {:else if file === null}
            <span class="gone">This picture was removed</span>
          {/if}
        {/each}
      </div>
    {/if}

    <!-- What it found for them to watch or open, in the same place and for
         the same reason. -->
    {#if links.length}<LinkCards {links} />{/if}

    {#if turn.text}
      <!-- Rendered rather than shown as it arrived. A model answers
           in Markdown whatever it is asked, so `white-space:
           pre-wrap` meant literal asterisks around every bold
           phrase, numbered lists run together and shell commands in
           the same face as the sentence around them. See
           `lib/editor/markdown.ts` -- in particular why the renderer is in
           this repository and what it escapes before it does
           anything else. -->
      <!-- While it streams, drawn a block at a time (`ChatReply`):
           a paragraph already finished keeps its nodes, and any
           selection in it, while the last one grows. Once it is
           over, drawn whole, exactly as a reply opened from the
           history list is. -->
      <!-- The rule below is right in general and this is the case
           it does not cover: `renderMarkdown` HTML-escapes its input
           before a single pattern runs, so every tag in what comes
           back was written by that module. It is checked from five
           directions in `scripts/markdown.test.mjs`, including a raw
           `<script>`, an `onerror` attribute and a `javascript:`
           link. -->
      {#if turn.phase === 'done'}
        <!-- eslint-disable-next-line svelte/no-at-html-tags -->
        <div class="reply md" use:chips>{@html renderMarkdown(turn.text, { linkHosts: true })}</div>
      {:else}
        <div class="reply md" use:chips><ChatReply text={turn.text} /></div>
      {/if}
    {/if}

    {#if choices}
      <!-- Options to pick from: pressing one sends it as their next
           message. Only on the newest turn, and not while one is
           running -- an answer to an older question is not one. -->
      {@const open = turn.id === agent.turns.at(-1)?.id && !agent.busy}
      <div class="choices" role="group" aria-label={choices.question || 'Options'}>
        {#if choices.question}<p class="question">{choices.question}</p>{/if}
        {#each choices.options as option, i (i)}
          <button
            class="choice"
            disabled={!open || voice.active}
            onclick={() => onsend(option.title)}
          >
            <b>{option.title}</b>
            {#if option.detail}<span>{option.detail}</span>{/if}
          </button>
        {/each}
      </div>
    {/if}

    {#each started as card (card.callId)}
      <JobCard job={startedJobs.get(card.callId)!} compact />
    {/each}

    {#if turn.error}
      <p class="failed">
        {turn.error}
        <!-- A refused key, spent credit or a wrong model name is put right
             under Models. -->
        {#if /API key|credit|model|Models/i.test(turn.error)}
          <button class="link" onclick={() => panels.openSettings('models')}>Open Models</button>
        {/if}
      </p>
    {/if}

    {#if status}
      <!-- Always the last thing in a running turn, whatever else it
           has drawn: this is the line that says it is still going. -->
      <div class="status" class:waiting={waitingForAnswer(turn)} role="status" aria-live="polite">
        <WingPulse size={18} />
        <span class="doing">{status}…</span>
        {#if turn.startedAt !== null}
          <span class="clock">{elapsed(now - turn.startedAt)}</span>
        {/if}
      </div>
    {:else if turn.stopped}
      <p class="note">Stopped.</p>
    {/if}

    {#if turn.text && turn.phase === 'done'}
      <!-- Under the reply rather than over it, and quiet until the
           turn is hovered: a copy button is wanted after reading. -->
      <div class="acts">
        <button class="copy" onclick={oncopy}>
          <Icon name={copied ? 'tick' : 'copy'} size={13} weight={1.8} />
          {copied ? 'Copied' : 'Copy'}
        </button>
        {#if app.canShow('practice')}
          <button
            class="copy keep"
            onpointerdown={(e) => (held = selectedInReply(e.currentTarget))}
            onclick={(e) => keepReply(e, turn.text)}
            title="Saves the selected text, or the whole reply, to Practice"
          >
            <Icon name="flashcards" size={13} weight={1.8} />
            Keep in Practice
          </button>
        {/if}
      </div>
    {/if}
  {/if}
</article>

<style>
  .turn {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  /* The person's turn is a bubble and the assistant's is not, which is the
     cheapest way to make a long exchange scannable: your own words are the
     landmarks you scroll to find. */
  .said {
    align-self: flex-end;
    max-width: 88%;
    margin: 0;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius-lg);
    background: var(--bg-hover);
    font-size: var(--text-base);
    line-height: var(--leading-snug);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  :global(.thread:where(.page)) .said {
    max-width: 75%;
    padding: var(--sp-2) var(--sp-4);
  }
  /* Pictures sit over the person's words, on the same side, as a row of
     tiles -- or one larger picture when there is only the one. */
  .pictures,
  .sent {
    align-self: flex-end;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-1);
    max-width: 88%;
  }
  .picture {
    display: block;
    overflow: hidden;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--bg-hover);
  }
  .picture img {
    display: block;
    width: 96px;
    height: 96px;
    object-fit: cover;
  }
  .pictures.single .picture img,
  .sent.single .picture img {
    width: auto;
    height: auto;
    max-width: min(320px, 100%);
    max-height: 240px;
    object-fit: contain;
  }
  /* A picture handed over from Files is a button, not a link. */
  .sent .picture {
    padding: 0;
    cursor: pointer;
  }
  /* What the assistant made sits ahead of its reply, on its side, large
     enough to read: a drawing is no use as a tile. */
  .made {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    max-width: 100%;
  }
  .made .picture {
    max-width: 100%;
    padding: 0;
    cursor: zoom-in;
    background: var(--bg-sunken);
  }
  /* Sized by `fitted`; these only shrink it further in a narrow panel, and
     keep one whose size is not known yet from being a thumbnail's square. */
  .made .picture img {
    max-width: 100%;
    height: auto;
    object-fit: contain;
  }
  .made .picture img:not([width]) {
    width: auto;
    max-height: 240px;
  }
  .gone {
    align-self: center;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-style: italic;
  }
  .reply {
    font-size: var(--text-base);
    line-height: var(--leading-normal);
    color: var(--fg);
    overflow-wrap: anywhere;
  }

  /* The digest a dream was given, folded under its opening message. Aligned
     with the reply below rather than with the person's own bubble, since it
     is the assistant's material even though it arrived on a `user` turn. */
  .digest {
    align-self: flex-start;
    max-width: 100%;
    font-size: var(--text-sm);
  }
  .digest summary,
  .reasoning summary {
    color: var(--fg-subtle);
    cursor: pointer;
    user-select: none;
  }
  .digest summary:hover,
  .reasoning summary:hover {
    color: var(--fg-muted);
  }
  .digest[open] summary {
    margin-bottom: var(--sp-2);
  }
  .asked {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin: var(--sp-1) 0 0;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .asked a {
    display: inline-flex;
    color: var(--fg-muted);
  }
  .digest .reply {
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }

  /* What the application said in the thread -- a job coming back. News to be
     read, so plain words in the column, quieter than a message from either
     side of the conversation. */
  .sysline {
    display: flex;
    gap: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  /* News from a job belongs to the card above it, so it stands close. */
  :global(.turn.assistant) + .turn.system {
    margin-top: calc(-1 * var(--sp-3));
  }
  .spark {
    display: flex;
    flex: none;
    margin-top: 2px;
    color: var(--wing-ink);
  }
  .news {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .news p {
    margin: 0;
  }
  .from {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .sysline summary {
    cursor: pointer;
    user-select: none;
  }
  .sysline summary:hover {
    color: var(--fg);
  }
  .sysline .detail {
    margin: var(--sp-1) 0 0;
    white-space: pre-wrap;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .reasoning {
    font-size: var(--text-sm);
  }
  .reasoning p {
    max-height: 220px;
    overflow-y: auto;
    margin: var(--sp-2) 0 0;
    padding-left: var(--sp-3);
    border-left: 2px solid var(--border);
    color: var(--fg-subtle);
    white-space: pre-wrap;
    line-height: var(--leading-snug);
  }

  /* ── The plan ─────────────────────────────────────────────────────── */

  /* Options the assistant offered: one button each, pressed to answer. */
  .choices {
    display: grid;
    gap: var(--sp-2);
    margin: var(--sp-2) 0;
  }
  .choices .question {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .choice {
    display: grid;
    gap: 2px;
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--fg);
    text-align: left;
  }
  .choice span {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .choice:hover:not(:disabled) {
    background: var(--bg-active);
  }
  .choice:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .plan {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: var(--sp-3);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    list-style: none;
    font-size: var(--text-sm);
  }
  .plan li {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    color: var(--fg-muted);
    line-height: var(--leading-snug);
  }
  .plan li.active {
    color: var(--fg);
    font-weight: 500;
  }
  .plan li.done {
    color: var(--fg-subtle);
  }
  .plan li.done > span:last-child {
    text-decoration: line-through;
    text-decoration-color: color-mix(in oklab, var(--fg-faint) 60%, transparent);
  }
  .box {
    display: grid;
    flex: none;
    place-items: center;
    width: 15px;
    height: 15px;
    margin-top: 1px;
    border: 1.5px solid var(--border-strong);
    border-radius: 4px;
  }
  .plan li.done .box {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .plan li.active .box {
    border-color: var(--accent);
  }
  .spin {
    width: 8px;
    height: 8px;
    border: 1.5px solid color-mix(in oklab, var(--accent) 25%, transparent);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: ky-spin 0.8s linear infinite;
  }

  /* ── Steps, and the line they fold under ──────────────────────────── */

  .steps {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .worked {
    display: flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
    padding: 2px var(--sp-2) 2px 4px;
    margin-left: -4px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .worked:hover {
    background: var(--bg-hover);
    color: var(--fg-muted);
  }
  .chev {
    display: grid;
    place-items: center;
    transition: rotate var(--fast) var(--ease);
  }
  .chev.open {
    rotate: 90deg;
  }

  /* ── Still going ──────────────────────────────────────────────────── */

  .status {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 22px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .doing {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    /* The words breathe, so the line reads as live even in the stretch where
       nothing about it changes. Opacity rather than the sheen it was: a
       moving background behind clipped text is repainted every frame, and
       opacity is the compositor's. */
    animation: breathe 1.6s ease-in-out infinite;
  }
  @keyframes breathe {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.6;
    }
  }
  .clock {
    flex: none;
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* Held on a question only the person can answer, which may wait for
     hours: nothing is happening, so nothing moves. */
  .status.waiting :global(.feather),
  .status.waiting .doing {
    animation: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
      opacity: 0.6;
    }
    .doing {
      animation: none;
    }
  }

  .note {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-style: italic;
  }

  /* Quiet, and only there once the pointer is on the turn: a copy button on
     every reply, permanently, is a column of grey buttons down the rail. */
  .acts {
    display: flex;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .turn:hover .acts,
  .acts:focus-within {
    opacity: 1;
  }
  .copy {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 var(--sp-2);
    margin-left: -6px;
    border-radius: var(--radius-sm);
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .copy:hover {
    background: var(--bg-hover);
    color: var(--fg-muted);
  }
  /* Beside Copy, without its pull into the margin. */
  .keep {
    margin-left: 0;
  }

  /* ── A rendered reply ──────────────────────────────────────────────
     The markup all comes from `lib/editor/markdown.ts`, so this is the complete
     list of what can appear. Sized down from the journal's prose: this is a
     conversation beside the things being talked about, not the page itself. */

  .md :global(> * + *) {
    margin-top: 0.7em;
  }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4),
  .md :global(h5),
  .md :global(h6) {
    font-size: var(--text-base);
    font-weight: 600;
    line-height: var(--leading-snug);
    margin-top: 1.3em;
  }
  .md :global(h1) {
    font-size: var(--text-md);
  }
  .md :global(strong) {
    font-weight: 600;
  }
  .md :global(em) {
    font-style: italic;
  }
  .md :global(del) {
    color: var(--fg-subtle);
  }
  .md :global(a) {
    color: var(--accent);
  }
  /* A file the assistant named, `[name](files:<id>)`: a chip that opens it. */
  .md :global(.file-chip) {
    max-width: 100%;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--accent);
    font: inherit;
    font-size: 0.92em;
    line-height: 1.5;
    overflow-wrap: anywhere;
    text-align: left;
    cursor: pointer;
  }
  .md :global(.file-chip:hover) {
    background: var(--bg-active);
  }
  .md :global(ul),
  .md :global(ol) {
    padding-left: 1.35em;
  }
  .md :global(li + li) {
    margin-top: 0.25em;
  }
  .md :global(li > p) {
    margin: 0;
  }
  .md :global(li > p + p) {
    margin-top: 0.5em;
  }
  .md :global(blockquote) {
    margin-left: 0;
    padding-left: 0.9em;
    border-left: 2px solid var(--border-strong);
    color: var(--fg-muted);
  }
  .md :global(hr) {
    border: none;
    border-top: 1px solid var(--border);
    margin: 1.2em 0;
  }
  .md :global(code) {
    font-family: var(--font-mono);
    font-size: 0.88em;
    padding: 0.1em 0.35em;
    border-radius: var(--radius-xs);
    background: var(--bg-sunken);
  }
  .md :global(pre) {
    padding: var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    /* Scrolled rather than wrapped: a wrapped command is a command that
       cannot be copied and pasted. */
    overflow-x: auto;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .md :global(pre code) {
    padding: 0;
    background: none;
    font-size: inherit;
    white-space: pre;
  }
  .md :global(table) {
    border-collapse: collapse;
    width: 100%;
    font-size: var(--text-sm);
  }
  .md :global(th),
  .md :global(td) {
    padding: 4px var(--sp-2);
    border: 1px solid var(--border);
    text-align: left;
  }
  .md :global(th) {
    font-weight: 600;
  }

  .failed {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--danger);
  }
  /* ── A phone ────────────────────────────────────────────────────────
     What a pointer reveals on hover -- the copy button -- always there. */
  :global([data-phone] .thread:where(.page)) .said {
    max-width: 88%;
    padding: var(--sp-2) var(--sp-3);
  }
  :global([data-phone]) .choice {
    min-height: 48px;
    padding: var(--sp-3) var(--sp-4);
  }
  :global([data-phone]) .acts {
    opacity: 1;
  }
  :global([data-phone]) .copy {
    height: 40px;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .worked {
    min-height: 40px;
    padding: 0 var(--sp-2) 0 4px;
    font-size: var(--text-base);
  }
  :global([data-phone]) .digest summary,
  :global([data-phone]) .reasoning summary,
  :global([data-phone]) .sysline summary {
    display: flex;
    align-items: center;
    min-height: 40px;
  }
  /* A table wider than the screen scrolls in its own box rather than
     taking the thread's whole column sideways with it. */
  :global([data-phone]) .md :global(table) {
    display: block;
    max-width: 100%;
    overflow-x: auto;
  }
</style>
