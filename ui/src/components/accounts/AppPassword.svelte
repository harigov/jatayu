<script lang="ts">
  // How to get an app password from whoever runs the mailbox, one step at a
  // time, ending in the field it is pasted into.
  import type { Mailbox } from '../../lib/accounts/mailbox.svelte'
  import { focusOnMount } from '../../lib/ui/focus'

  let { box }: { box: Mailbox } = $props()

  const guide = $derived(box.guide)
</script>

{#if guide}
  <ol class="steps">
    <li>
      <span>
        <a
          class="btn btn-outline btn-sm"
          href={guide.page}
          target="_blank"
          rel="noreferrer noopener">{guide.open}</a
        >
        <small>
          {guide.first}
          {#if guide.firstPage}<a href={guide.firstPage} target="_blank" rel="noreferrer noopener"
              >How to turn it on</a
            >{/if}
        </small>
      </span>
    </li>
    {#each guide.steps as step, i (i)}<li><span>{step}</span></li>{/each}
    <li>
      <span class="paste">
        <label for="app-password">Paste it here.</label>
        <input
          id="app-password"
          class="field"
          data-first
          spellcheck="false"
          autocomplete="off"
          autocapitalize="none"
          placeholder={guide.looks}
          bind:value={box.password}
          use:focusOnMount
        />
      </span>
    </li>
  </ol>
{/if}

<style>
  .steps {
    display: grid;
    gap: var(--sp-4);
    margin: 0;
    padding: 0;
    counter-reset: step;
    list-style: none;
  }
  li {
    display: flex;
    gap: var(--sp-3);
    line-height: var(--leading-snug);
    counter-increment: step;
  }
  li::before {
    content: counter(step);
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: 22px;
    text-align: center;
  }
  li > span {
    flex: 1;
    min-width: 0;
    padding-top: 1px;
  }
  .paste {
    display: grid;
    gap: var(--sp-2);
  }
  small {
    display: block;
    margin-top: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
</style>
