<script lang="ts">
  // One prompt that learns: its switch, what was learned and waits to be told,
  // the lines in force, the person's own, and, folded away, what changed
  // before and what they struck out. See docs/plans/learned-prompts.md.

  import {
    countsLine,
    MAX_LINE_CHARS,
    nothingLearned,
    switchHint,
    whyLine,
  } from '../../lib/assistant/learned'
  import { learned } from '../../lib/assistant/learned.svelte'
  import { dateFormat, relativeTime } from '../../lib/format'
  import type { LearnedView } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP } from '../../lib/ui/menu'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import SwitchRow from '../settings/SwitchRow.svelte'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import LearnedLine from './LearnedLine.svelte'

  let { view }: { view: LearnedView } = $props()

  const prompt = $derived(view.prompt)
  const counted = $derived(countsLine(view.counts))
  const busy = $derived(learned.learning.includes(view.prompt))

  /** "Dec 12", with the year when it is not this one. */
  function day(at: string): string {
    const then = new Date(at)
    const sameYear = then.getFullYear() === new Date().getFullYear()
    return dateFormat({
      month: 'short',
      day: 'numeric',
      year: sameYear ? undefined : 'numeric',
    }).format(then)
  }

  let newLine = $state('')
  let addError = $state<string | null>(null)
  let forgetting = $state(false)

  async function add() {
    const text = newLine.trim()
    if (!text) return
    addError = await learned.addOwn(prompt, text)
    if (addError === null) newLine = ''
  }

  function more(e: MouseEvent) {
    menu.show(e, [
      {
        label: 'Learn now',
        icon: 'refresh',
        disabled: !view.on || busy,
        run: () => void learned.learnNow(prompt),
      },
      SEP,
      {
        label: 'Forget what was learned…',
        icon: 'trash',
        danger: true,
        run: () => (forgetting = true),
      },
    ])
  }
</script>

{#snippet actions()}
  <IconButton icon="more" label="More, for {view.name}" size="small" menu {busy} onclick={more} />
{/snippet}

<SettingsSection title={view.name} note={view.about} aside={actions}>
  <SwitchRow
    label="Learn from what you do"
    hint={switchHint(view)}
    checked={view.on}
    onchange={(on: boolean) => learned.switch(prompt, on)}
  />

  {#if view.waiting}
    <div class="set-rows">
      <p class="set-pad">Learned, not used yet. You’ll hear about it in your next brief.</p>
      {#each view.waiting.changes as change, i (change.line?.id ?? i)}
        <div class="set-row one">
          <div class="set-words"><span class="said">{change.said}</span></div>
          {#if change.line}
            {@const id = change.line.id}
            <IconButton
              icon="close"
              label="Strike out"
              size="small"
              onclick={() => void learned.strike(prompt, id)}
            />
          {/if}
        </div>
      {/each}
    </div>
  {/if}

  {#if view.lines.length > 0}
    <div class="set-rows" class:unused={!view.on}>
      {#each view.lines as line (line.id)}
        <LearnedLine
          text={line.text}
          note={whyLine(line.why, day(line.since))}
          removeLabel="Strike out"
          onsave={(text: string) => learned.change(prompt, line.id, text)}
          onremove={() => void learned.strike(prompt, line.id)}
        />
      {/each}
    </div>
  {:else if !view.waiting}
    <p class="set-pad set-empty">{nothingLearned(prompt)}</p>
  {/if}

  <div class="set-rows">
    <p class="set-group">Your own lines</p>
    {#each view.own as line (line.id)}
      <LearnedLine
        text={line.text}
        removeLabel="Remove"
        onsave={(text: string) => learned.changeOwn(prompt, line.id, text)}
        onremove={() => void learned.removeOwn(prompt, line.id, line.text)}
      />
    {/each}
    <div class="set-pad">
      <form
        class="set-inline"
        onsubmit={(e) => {
          e.preventDefault()
          void add()
        }}
      >
        <input
          class="field"
          aria-label="A line of your own, for {view.name}"
          placeholder="Add a line of your own"
          maxlength={MAX_LINE_CHARS}
          bind:value={newLine}
        />
        <button class="btn btn-outline" disabled={!newLine.trim()}>Add</button>
      </form>
      {#if addError}<p class="set-problem" role="alert">{addError}</p>{/if}
    </div>
  </div>

  {#if view.versions.length > 0}
    <details class="set-advanced">
      <summary>
        <span class="set-turn"><Icon name="chevron" size={13} /></span>Earlier changes
      </summary>
      <div class="set-rows">
        {#each view.versions as version (version.number)}
          <div class="set-rows">
            <div class="set-row one">
              <div class="set-words"><span class="when">{day(version.toldAt)}</span></div>
              {#if version.undoneAt}
                <span class="set-hint">Undone</span>
              {:else}
                <button
                  class="btn btn-sm btn-outline"
                  aria-label="Undo all of {day(version.toldAt)}"
                  onclick={() => void learned.undo(prompt, version.number)}
                >
                  Undo all
                </button>
              {/if}
            </div>
            {#each version.changes as change, i (i)}
              <div class="set-row one">
                <div class="set-words">
                  <span class="said" class:undone={!!change.undoneAt}>{change.said}</span>
                </div>
                {#if change.undoneAt}
                  <span class="set-hint">Undone</span>
                {:else}
                  <button
                    class="btn btn-sm btn-outline"
                    aria-label="Undo: {change.said}"
                    onclick={() => void learned.undo(prompt, version.number, i)}
                  >
                    Undo
                  </button>
                {/if}
              </div>
            {/each}
            {#if version.same > 0}
              <p class="set-pad set-empty">
                {version.same === 1 ? '1 line' : `${version.same} lines`} put in other words.
              </p>
            {/if}
          </div>
        {/each}
      </div>
    </details>
  {/if}

  {#if view.struck.length > 0}
    <details class="set-advanced">
      <summary><span class="set-turn"><Icon name="chevron" size={13} /></span>Struck out</summary>
      <div class="set-rows">
        {#each view.struck as line (line.id)}
          <div class="set-row one">
            <div class="set-words"><span class="said undone">{line.text}</span></div>
            <button
              class="btn btn-sm btn-outline"
              aria-label="Bring back: {line.text}"
              onclick={() => void learned.unstrike(prompt, line.id)}
            >
              Bring back
            </button>
          </div>
        {/each}
      </div>
    </details>
  {/if}

  {#if counted || view.cannot || view.lastPass}
    <p class="set-pad set-empty">
      {#if counted}<span class="foot">{counted}</span>{/if}
      {#if view.cannot}
        <span class="foot">{view.cannot}</span>
      {:else if view.lastPass}
        <span class="foot">Last looked {relativeTime(view.lastPass)}</span>
      {/if}
    </p>
  {/if}
</SettingsSection>

{#if forgetting}
  <ConfirmDialog
    title="Forget what was learned?"
    detail="{view.name}: everything learned is deleted, and you can’t undo this. Your own lines stay."
    confirmLabel="Forget"
    onconfirm={() => {
      forgetting = false
      void learned.forget(prompt)
    }}
    oncancel={() => (forgetting = false)}
  />
{/if}

<style>
  .one {
    flex-wrap: nowrap;
  }
  .said {
    color: var(--fg);
    font-size: var(--text-base);
    overflow-wrap: anywhere;
  }
  .said.undone {
    color: var(--fg-subtle);
    text-decoration: line-through;
    text-decoration-color: var(--fg-faint);
  }
  .when {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg-muted);
  }
  /* Switched off: still there to read and to change, and not used. */
  .unused :global(.words) {
    color: var(--fg-subtle);
  }
  .foot {
    display: block;
  }
  :global([data-phone]) .one .btn {
    min-height: 44px;
  }
  :global([data-phone]) .one :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
</style>
