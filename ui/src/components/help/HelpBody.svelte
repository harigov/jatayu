<script lang="ts">
  // What help shows, whatever it is drawn in: one page, the list of topics, or
  // what a search found. `HelpPanel.svelte` is the panel around it.

  import { tick, untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { GROUPS, gist, helpHtml, searchHelp, type HelpPage } from '../../lib/help/help'
  import { help } from '../../lib/help/help.svelte'
  import { PAGES, pageFor, pageOf } from '../../lib/help/pages'
  import { VIDEOS, videosFor } from '../../lib/help/videos'
  import { SETTINGS_PAGES } from '../../lib/settings/settings-map'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { SettingsTarget } from '../../lib/settings/settings-map'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import VideoCard from './VideoCard.svelte'

  let {
    onsettings,
    onask,
  }: {
    /** A page of Settings was opened from here. */
    onsettings: () => void
    /** A question was handed to the assistant. */
    onask: (question: string) => void
  } = $props()

  /** The page showing, or none while the topics are. */
  const page = $derived(
    help.chosen === null ? pageFor(help.here) : help.chosen ? pageOf(help.chosen) : undefined,
  )
  const hits = $derived(help.query.trim() ? searchHelp(PAGES, help.query) : null)
  const videos = $derived(page ? videosFor(page.id) : [])
  /** The list of them all, which is a page of its own but not a file. */
  const allVideos = $derived(help.chosen === 'videos')
  const related = $derived((page?.related ?? []).map(pageOf).filter((p) => p !== undefined))
  /** Settings are behind the lock; a link to them from the first run would go
   *  nowhere. */
  const open = $derived(app.screen === 'main')
  const settings = $derived(open ? SETTINGS_PAGES.filter((s) => page?.settings.includes(s.id)) : [])
  const mayAsk = $derived(open && agent.supported && agent.ready)

  let root = $state<HTMLElement>()

  // A new page starts at its top, or at the heading a link named. The heading
  // is used once and is not what this runs on: letting go of it would run this
  // again, and scroll straight back up.
  $effect(() => {
    void page
    void hits
    void help.visits
    const anchor = untrack(() => help.anchor)
    help.anchor = null
    void tick().then(() => {
      const scroller = root?.closest<HTMLElement>('[data-help-scroll]')
      const at = anchor ? root?.querySelector<HTMLElement>(`#help-${CSS.escape(anchor)}`) : null
      if (at) at.scrollIntoView({ block: 'start' })
      else if (scroller) scroller.scrollTop = 0
    })
  })

  function onclick(e: MouseEvent) {
    const link = (e.target as Element).closest?.<HTMLElement>('[data-help]')
    if (!link) return
    e.preventDefault()
    const [kind, to = ''] = link.dataset.help!.split(':')
    if (kind === 'settings') openSettings(to)
    else help.follow(to)
  }

  function openSettings(to: string) {
    if (!open) return
    panels.openSettings(to as SettingsTarget)
    onsettings()
  }
</script>

{#snippet topic(p: HelpPage)}
  <button type="button" class="topic" onclick={() => help.follow(p.id)}>
    <span class="name">{p.title}</span>
    <span class="about">{p.about}</span>
  </button>
{/snippet}

<!-- The links in a page are drawn from its Markdown, so one listener here
     answers for all of them. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="help" bind:this={root} {onclick}>
  {#if hits}
    {#each hits as hit (hit.page.id + hit.section.anchor)}
      <button
        type="button"
        class="topic"
        onclick={() =>
          help.follow(hit.page.id + (hit.section.anchor ? `#${hit.section.anchor}` : ''))}
      >
        <span class="name"
          >{hit.page.title}{#if hit.section.anchor}<span class="under">{hit.section.heading}</span
            >{/if}</span
        >
        <span class="about">{gist(hit.section) || hit.page.about}</span>
      </button>
    {:else}
      <EmptyState lead="Nothing found for “{help.query.trim()}”" centred={false}>
        {#snippet note()}Try one word, like “snooze” or “backup”.{/snippet}
      </EmptyState>
    {/each}
    {#if mayAsk}
      <button type="button" class="ask" onclick={() => onask(help.query.trim())}>
        <Icon name="sparkle" size={15} /> Ask {agent.displayName}: “{help.query.trim()}”
      </button>
    {/if}
  {:else if page}
    <article class="page">
      <h1 tabindex="-1">{page.title}</h1>
      {#if videos.length > 0}
        <div class="videos">
          {#each videos as v (v.id)}<VideoCard of={v} />{/each}
          <p class="note">{videos.length === 1 ? 'Plays' : 'Play'} from our website.</p>
        </div>
      {/if}
      <!-- Our own files, through the same escaping renderer as everything else. -->
      <!-- eslint-disable-next-line svelte/no-at-html-tags -->
      {@html helpHtml(page.body)}
    </article>
    {#if settings.length > 0}
      <h2 class="eyebrow">In Settings</h2>
      {#each settings as s (s.id)}
        <button type="button" class="topic" onclick={() => openSettings(s.id)}>
          <span class="name">{s.label}</span>
          <span class="about">{s.about}</span>
        </button>
      {/each}
    {/if}
    {#if related.length > 0}
      <h2 class="eyebrow">Related</h2>
      {#each related as p (p.id)}{@render topic(p)}{/each}
    {/if}
  {:else if allVideos}
    <div class="page"><h1 tabindex="-1">Videos</h1></div>
    <p class="note">They play from our website, so nothing is sent until you press one.</p>
    {#each [...new Set(VIDEOS.map((v) => v.group))] as group (group)}
      <h2 class="eyebrow">{group}</h2>
      <div class="videos">
        {#each VIDEOS.filter((v) => v.group === group) as v (v.id)}<VideoCard of={v} />{/each}
      </div>
    {/each}
  {:else}
    {#if VIDEOS.length > 0}
      <button type="button" class="topic" onclick={() => help.follow('videos')}>
        <span class="name">Videos</span>
        <span class="about">Each app and what Jatayu does in it, two minutes at a time.</span>
      </button>
    {/if}
    {#each GROUPS as group (group)}
      {@const inGroup = PAGES.filter((p) => p.group === group)}
      {#if inGroup.length > 0}
        <h2 class="eyebrow">{group}</h2>
        {#each inGroup as p (p.id)}{@render topic(p)}{/each}
      {/if}
    {/each}
  {/if}
</div>

<style>
  .help {
    font-size: var(--text-base);
    line-height: var(--leading-snug);
  }
  .eyebrow {
    margin: var(--sp-5) 0 var(--sp-1);
  }
  .eyebrow:first-child {
    margin-top: 0;
  }
  .topic {
    display: block;
    width: calc(100% + 2 * var(--sp-2));
    margin: 0 calc(-1 * var(--sp-2));
    padding: var(--sp-2);
    border-radius: var(--radius-sm);
    text-align: left;
  }
  .topic:hover {
    background: var(--bg-hover);
  }
  .name {
    display: block;
    font-weight: 600;
  }
  .under {
    font-weight: 400;
    color: var(--fg-muted);
  }
  .under::before {
    content: ' · ';
  }
  .about {
    display: -webkit-box;
    overflow: hidden;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .videos {
    display: grid;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-4);
  }
  .note {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .ask {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    color: var(--accent);
    font-size: var(--text-sm);
    text-align: left;
  }

  .page {
    line-height: var(--leading-normal);
    overflow-wrap: anywhere;
  }
  .page h1 {
    margin: 0 0 var(--sp-2);
    font-size: var(--text-lg);
    font-weight: 600;
    line-height: var(--leading-tight);
    outline: none;
  }
  .page :global(h2) {
    margin: var(--sp-5) 0 var(--sp-1);
    font-size: var(--text-base);
    font-weight: 600;
    scroll-margin-top: var(--sp-3);
    outline: none;
  }
  .page :global(h3) {
    margin: var(--sp-4) 0 var(--sp-1);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .page :global(p) {
    margin: 0 0 var(--sp-3);
  }
  .page :global(:is(ul, ol)) {
    margin: 0 0 var(--sp-3);
    padding-left: var(--sp-5);
  }
  .page :global(ul) {
    list-style: disc;
  }
  .page :global(ol) {
    list-style: decimal;
  }
  .page :global(li) {
    margin-bottom: var(--sp-1);
  }
  .page :global(li::marker) {
    color: var(--fg-faint);
  }
  .page :global(a) {
    color: var(--accent);
  }
  .page :global(code) {
    padding: 0 var(--sp-1);
    border-radius: var(--radius-xs);
    background: var(--bg-hover);
    font-size: var(--text-sm);
  }
  .page :global(table) {
    width: 100%;
    margin-bottom: var(--sp-3);
    border-collapse: collapse;
    font-size: var(--text-sm);
  }
  .page :global(:is(th, td)) {
    padding: var(--sp-1) var(--sp-2) var(--sp-1) 0;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }
</style>
