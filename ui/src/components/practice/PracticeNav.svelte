<script lang="ts">
  // Practice's half of the sidebar: the first page, then the topics, each with
  // how many cards are to be asked in it today, and Recently deleted at the
  // foot.

  import { SEP, type MenuItem } from '../../lib/ui/menu'
  import { menu } from '../../lib/ui/menu.svelte'
  import { practice } from '../../lib/practice/practice.svelte'
  import { listedTopics, topicMenu } from '../../lib/practice/topics'
  import { KINDS_BY_APP } from '../../lib/shell/trash.svelte'
  import RecentlyDeleted from '../shell/RecentlyDeleted.svelte'
  import Icon from '../ui/Icon.svelte'
  import SideHead from '../ui/sidebar/SideHead.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'

  const topics = $derived(listedTopics())
  let showDeleted = $state(false)

  function newTopic() {
    practice.sheet = { kind: 'topic', topic: null }
  }

  function inTopic(id: string | null): boolean {
    return practice.place.at === 'topic' && practice.place.id === id
  }

  function navMenu(): MenuItem[] {
    return [
      { label: 'New topic', icon: 'plus', run: newTopic },
      SEP,
      { label: 'Recently deleted', icon: 'trash', run: () => (showDeleted = true) },
    ]
  }
</script>

<nav
  class="scroll side-nav"
  aria-label="Practice"
  oncontextmenu={(e: MouseEvent) => menu.show(e, navMenu())}
>
  <SideRow
    label="Overview"
    icon="flashcards"
    selected={practice.place.at === 'home'}
    current={practice.place.at === 'home'}
    onclick={() => practice.goHome()}
  />

  <SideHead label="Topics" add={{ label: 'New topic', run: newTopic }} />

  {#each topics as summary (summary.topic.id)}
    {@const { topic, today } = summary}
    <SideRow
      label={topic.name}
      also={{ paused: topic.paused }}
      selected={inTopic(topic.id)}
      current={inTopic(topic.id)}
      count={!topic.paused && today.left > 0 ? today.left : null}
      countTitle="{today.left} to practice today"
      title={topic.paused ? `${topic.name} (paused)` : topic.name}
      onclick={() => practice.openTopic(topic.id)}
      oncontextmenu={(e: MouseEvent) => menu.show(e, topicMenu(summary))}
    >
      {#snippet leading()}
        <span class="side-icon"><Icon name={topic.paused ? 'pause' : 'folder'} size={16} /></span>
      {/snippet}
    </SideRow>
  {/each}

  {#if practice.home?.unsortedAny}
    <SideRow
      label="No topic"
      icon="inbox"
      selected={inTopic(null)}
      current={inTopic(null)}
      onclick={() => practice.openTopic(null)}
    />
  {/if}

  <SideRow label="Recently deleted" class="quiet" onclick={() => (showDeleted = true)}>
    {#snippet leading()}
      <span class="side-icon"><Icon name="trash" size={14} /></span>
    {/snippet}
  </SideRow>
</nav>

{#if showDeleted}
  <RecentlyDeleted sheet kinds={KINDS_BY_APP.practice} onclose={() => (showDeleted = false)} />
{/if}

<style>
  /* The rows are the shared sidebar's: see "Sidebars" in app.css. */
  .side-nav :global(.side-row.paused .side-text) {
    color: var(--fg-subtle);
  }
  .side-nav :global(.side-row.quiet) {
    margin-top: var(--sp-5);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>
