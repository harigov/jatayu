<script lang="ts">
  // One story in a phone's list, as the apps people read on a phone draw it:
  // a quiet line of where it is from and how old it is, the title as the loud
  // thing, one line of what it says, and one more of numbers. The Feed's list
  // and Recommended share it, so a story looks the same wherever it is found.
  //
  // Only for a phone. The desktop draws its own rows (`StoryList.svelte`,
  // `RecommendedView.svelte`), which have room for the source's mark and a
  // pointer's buttons.
  //
  // Swiping the row is the quick way to what the menu has: to the right,
  // read or unread and then Up Next; to the left, save and then delete. An
  // episode's play control is beside the row's button and not in it -- a
  // button holding a button is not two buttons to a screen reader -- so the
  // row is wrapped, and the wrapper is what the context menu belongs to.
  //
  // Nothing here reads the network: what is drawn is what the stores hold.

  import { feed } from '../../lib/feed/feed.svelte'
  import { distinctAuthor, hostOf, inProgressLine, pointsLine, shortAge } from '../../lib/feed/feed'
  import { menu } from '../../lib/ui/menu.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import { downloadLine, episodeProgress, formatSpan, workLine } from '../../lib/player/podcast'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import type { ContentRef, InProgress, NewsSource, Story } from '../../lib/types'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import EpisodeActions from './EpisodeActions.svelte'
  import Icon from '../ui/Icon.svelte'
  import SourceIcon from './SourceIcon.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'

  let {
    story,
    source,
    name,
    scoped = false,
    read,
    selected = false,
    why = '',
    entry,
    when,
    canDelete = true,
    open,
    menuItems,
  }: {
    story: Story
    /** Whose small mark to draw; none for a story whose source has gone. */
    source?: NewsSource
    /** The source's name. */
    name: string
    /** The list is one source's: the name is already the heading, so the
     *  line says who wrote the story instead. */
    scoped?: boolean
    read: boolean
    selected?: boolean
    /** Why it is here, for a list that picks: one quiet line. */
    why?: string
    /** Under the In progress chip: how far along it is, with a hairline under the row's lines. */
    entry?: InProgress
    /** The row's date, when a heading over it has already named the day: the time or a short date. */
    when?: string
    /** Swiping to delete, for a list the store's delete takes the row out of. */
    canDelete?: boolean
    open: () => void
    /** What a right-click or a long press offers. */
    menuItems: () => MenuItem[]
  } = $props()

  const ref = $derived<ContentRef>({ type: 'story', id: story.id })
  const queued = $derived(upnext.isQueued(ref))
  const title = $derived(story.title.trim() || hostOf(story.url) || 'Untitled')
  const points = $derived(pointsLine(story))
  const age = $derived(when ?? shortAge(story.publishedAt))
  const lead = $derived(scoped ? distinctAuthor(story, name) : name)

  // Read here and not passed in: a row asks the stores for what is true of
  // it as it is drawn, once, as the list's own rows do.
  const download = $derived(story.media ? upnext.downloadOf(story.id) : undefined)
  const work = $derived(story.media ? upnext.workFor({ story: story.id }) : undefined)
  const progress = $derived(
    story.media ? episodeProgress(upnext.progressOf(ref), story.media.durationMs) : null,
  )

  /** An article's or a document's place, for the In progress chip; an episode shows its own. */
  const along = $derived(entry && !story.media ? inProgressLine(entry) : null)

  /** "8 min · Downloaded", "12 min left", "Downloading 70%": one line, and nothing for what is not so. */
  const facts = $derived.by(() => {
    if (!story.media) return along ? [{ text: along.label }] : []
    const length = story.media.durationMs
    const parts: { text: string; bad?: boolean }[] = []
    if (progress) parts.push({ text: progress.label })
    else if (length) parts.push({ text: formatSpan(length) })
    if (download) {
      parts.push({ text: downloadLine(download), bad: download.state === 'failed' })
    } else if (story.files?.media) {
      parts.push({ text: 'Downloaded' })
    }
    if (work) parts.push({ text: workLine(work), bad: work.state === 'failed' })
    return parts
  })

  /** What the swipes do, asked as one begins. The same things are in the menu. */
  const toRight = (): SwipeAction[] => [
    {
      label: story.read ? 'Unread' : 'Read',
      icon: 'tick',
      color: 'var(--info)',
      run: () => feed.toggleRead(story.id),
    },
    {
      label: queued ? 'Take out' : 'Up Next',
      icon: 'queue-add',
      color: 'var(--accent)',
      run: () => (queued ? upnext.removeFor(ref) : upnext.add(ref)),
    },
  ]
  const toLeft = (): SwipeAction[] => [
    {
      label: story.saved ? 'Unsave' : 'Save',
      icon: 'star',
      color: 'var(--warning)',
      run: () => feed.toggleSaved(story.id),
    },
    ...(canDelete
      ? [
          {
            label: 'Delete',
            icon: 'trash' as const,
            color: 'var(--danger)',
            goes: true,
            run: () => feed.deleteStories([story.id], { advance: false }),
          },
        ]
      : []),
  ]
</script>

<SwipeRow {toRight} {toLeft}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="cell" oncontextmenu={(e) => menu.show(e, menuItems())}>
    <button
      class="row list-row"
      class:sel={selected}
      class:unread={!read}
      class:episode={!!story.media}
      onclick={open}
    >
      <span class="dot" class:on={!read} aria-hidden="true"></span>
      <span class="line quiet">
        {#if source && !scoped}<SourceIcon {source} size={16} />{/if}
        <span class="lead">{lead}</span>
        {#if story.saved}
          <span class="mark saved" role="img" aria-label="Saved"
            ><Icon name="star" size={12} filled /></span
          >
        {/if}
        {#if story.files?.audio}
          <span class="mark" role="img" aria-label="Saved as audio"
            ><Icon name="volume" size={12} /></span
          >
        {/if}
        {#if queued}
          <span class="mark up" role="img" aria-label="In Up Next">
            <Icon name="queue-add" size={13} />
          </span>
        {/if}
        <span class="age">{age}</span>
      </span>
      <span class="title">{title}</span>
      {#if story.summary && !points && !story.media}
        <span class="summary">{story.summary}</span>
      {/if}
      {#if facts.length > 0 || points || why}
        <span class="line last quiet">
          {#if points}
            <span class="text">{points}</span>
          {:else if why}
            <span class="text">{why}</span>
          {:else}
            <span class="text">
              {#each facts as fact, i (i)}<span class="fact" class:bad={fact.bad}>{fact.text}</span
                >{/each}
            </span>
          {/if}
        </span>
      {/if}
      {#if along && along.fraction > 0 && along.fraction < 1}
        <span class="bar" aria-hidden="true"
          ><span style:width="{along.fraction * 100}%"></span></span
        >
      {:else if progress && !progress.finished && entry}
        <span class="bar" aria-hidden="true"
          ><span style:width="{progress.fraction * 100}%"></span></span
        >
      {/if}
    </button>
    {#if story.media}
      <span class="end"><EpisodeActions {story} compact /></span>
    {/if}
  </div>
</SwipeRow>

<style>
  .cell {
    position: relative;
  }

  /* The row is a column of lines on one left edge, --sp-4 from the side, and
     a hairline under it from that edge to the other. */
  .row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    margin: 0;
    padding: 14px var(--sp-4);
    border-radius: 0;
    background: transparent;
  }
  .row.episode {
    /* Room for the play control, so a long title does not run under it. */
    padding-right: calc(34px + var(--sp-4) * 2);
  }
  .row::after {
    content: '';
    position: absolute;
    left: var(--sp-4);
    right: 0;
    bottom: 0;
    height: 1px;
    background: var(--border);
  }
  .row:hover,
  .row.sel {
    background: transparent;
  }
  .row:active {
    background: var(--bg-hover);
  }

  /* The one mark for unread, in the gutter at the height of the first line. */
  .dot {
    position: absolute;
    left: 5px;
    top: 20px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: transparent;
  }
  .dot.on {
    background: var(--accent);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--text-xs);
    line-height: 18px;
    color: var(--fg-subtle);
  }
  .lead {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .age {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
  }
  .mark.saved {
    color: var(--warning);
  }
  .mark.up {
    color: var(--accent);
  }

  .title {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--text-base);
    font-weight: 600;
    line-height: 1.3;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .row:not(.unread) .title {
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .summary {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    line-height: 1.4;
    color: var(--fg-subtle);
  }

  /* Numbers, or what an episode is up to, or why it is here: regular weight,
     one line. */
  .last {
    justify-content: space-between;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .last .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fact + .fact::before {
    content: ' · ';
    color: var(--fg-subtle);
    white-space: pre;
  }
  .bad {
    color: var(--danger);
  }

  /* How far along, under the In progress chip's rows. */
  .bar {
    display: block;
    height: 3px;
    margin-top: 3px;
    border-radius: 2px;
    background: var(--border);
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .end {
    position: absolute;
    top: 50%;
    right: var(--sp-4);
    translate: 0 -50%;
    display: flex;
  }
</style>
