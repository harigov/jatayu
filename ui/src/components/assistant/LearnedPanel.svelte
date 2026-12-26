<script lang="ts">
  // Memory's second tab, What Jatayu has learned: each prompt that learns from
  // what the person does, with what it learned. Settings → Memory and the
  // Assistant app both draw it.

  import { onMount } from 'svelte'
  import { learned } from '../../lib/assistant/learned.svelte'
  import Loading from '../ui/Loading.svelte'
  import LearnedPrompt from './LearnedPrompt.svelte'

  onMount(() => {
    void learned.start()
  })
</script>

{#if learned.error && !learned.loaded}
  <p class="set-problem" role="alert">Can’t load what was learned. {learned.error}</p>
  <button class="btn btn-sm btn-outline" onclick={() => void learned.refresh()}>Try again</button>
{:else if !learned.loaded}
  <Loading />
{:else}
  <div>
    {#each learned.views as view (view.prompt)}
      <LearnedPrompt {view} />
    {/each}
  </div>
{/if}
