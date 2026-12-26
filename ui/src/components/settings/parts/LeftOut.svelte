<script lang="ts">
  // The files a restore could not put back as the copy had them, by name.

  import { plural } from '../../../lib/format'
  import { sentence } from '../../../lib/settings/backup'
  import type { RenamedFile, RestoredProblem } from '../../../lib/types'

  let {
    skipped = [],
    renamed = [],
  }: { skipped?: RestoredProblem[]; renamed?: RenamedFile[] } = $props()
</script>

{#if skipped.length > 0}
  <p>{plural(skipped.length, 'file')} couldn’t be restored:</p>
  <ul>
    {#each skipped as file, i (i)}
      <li>{file.path}<small>{sentence(file.why)}</small></li>
    {/each}
  </ul>
{/if}
{#if renamed.length > 0}
  <p>{plural(renamed.length, 'file')} got a new name that works on this computer:</p>
  <ul>
    {#each renamed as file, i (i)}
      <li>{file.to}<small>Was {file.from}</small></li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    margin: var(--sp-2) 0 var(--sp-4);
    padding-left: var(--sp-5);
    overflow-wrap: anywhere;
  }
  li + li {
    margin-top: var(--sp-2);
  }
  small {
    display: block;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
</style>
