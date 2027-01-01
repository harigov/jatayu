<script lang="ts">
  // The links and videos the assistant showed: what `show_links` found out
  // about each, drawn with the reply. A video plays where it is; a page is a
  // line with its picture, and opens in the browser. The pictures are the
  // vault's own, so drawing this asks nobody for anything.

  import { mediaUrl } from '../../lib/api'
  import { linkFacts, sortLinks } from '../../lib/assistant/links'
  import { openExternal } from '../../lib/shell/open-external'
  import type { LinkCard } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import VideoCard from '../video/VideoCard.svelte'

  let { links }: { links: LinkCard[] } = $props()

  const sorted = $derived(sortLinks(links))
</script>

{#if sorted.videos.length}
  <div class="videos">
    {#each sorted.videos as link (link.url)}
      <VideoCard {link} alone={sorted.videos.length === 1} />
    {/each}
  </div>
{/if}

{#if sorted.pages.length}
  <div class="pages">
    {#each sorted.pages as link (link.url)}
      <a
        class="page"
        href={link.url}
        target="_blank"
        rel="noopener noreferrer"
        onclick={(e) => {
          e.preventDefault()
          void openExternal(link.url)
        }}
      >
        <span class="picture">
          {#if link.picture}
            <img src={mediaUrl(link.picture, 200)} alt="" loading="lazy" />
          {:else}
            <Icon name="globe" size={20} />
          {/if}
        </span>
        <span class="words">
          <span class="title">{link.title}</span>
          {#if link.note}<span class="note">{link.note}</span>{/if}
          <span class="facts">{linkFacts(link)}</span>
        </span>
      </a>
    {/each}
  </div>
{/if}

<style>
  .videos {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 220px), 1fr));
    align-items: start;
    gap: var(--sp-3);
    max-width: 720px;
  }
  /* One card holding every page, a line between each: six cards in a column
     are six edges to look past. */
  .pages {
    max-width: 560px;
    overflow: hidden;
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .page {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-2);
    color: inherit;
    text-decoration: none;
  }
  .page + .page {
    border-top: 1px solid var(--border);
  }
  .page:hover {
    background: var(--bg-hover);
  }
  .picture {
    display: grid;
    flex: none;
    width: 72px;
    height: 72px;
    overflow: hidden;
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
    color: var(--fg-subtle);
    place-items: center;
  }
  .picture img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .words {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-weight: 500;
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  .note {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .facts {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
