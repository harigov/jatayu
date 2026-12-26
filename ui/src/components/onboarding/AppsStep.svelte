<script lang="ts">
  // What Jatayu is for, to this person: the apps they want, as tiles. What is
  // not picked is switched off, so a new window holds four things rather than
  // fourteen, and Settings → General turns any of them on later.
  //
  // Nothing is saved until Continue, unlike the switches in Settings: a choice
  // of several is one answer.
  import { APPS, type Section } from '../../lib/apps'
  import { app } from '../../lib/state.svelte'
  import { errorMessage } from '../../lib/errors'
  import { OFFERED } from '../../lib/onboarding/first-run'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { screentime } from '../../lib/screentime/screentime.svelte'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'
  import Stage from './Stage.svelte'

  let { done, onback, at, of }: StepProps = $props()

  const offered = OFFERED.filter((o) => APPS[o.section].supported(app))
  // The first time, what most people start with; again, what they have.
  const again = onboarding.again || onboarding.progress.done.includes('apps')
  let picked = $state<Section[]>(
    offered.filter((o) => (again ? !onboarding.isAppOff(o.section) : o.on)).map((o) => o.section),
  )
  let error = $state<string | null>(null)

  // Whether this is a computer that can record screen time: ticking the app is
  // the yes to it, so the screen says what that keeps.
  if (offered.some((o) => o.section === 'screentime')) void screentime.refreshStatus()
  const records = $derived(!!screentime.status && picked.includes('screentime'))

  function toggle(section: Section) {
    picked = picked.includes(section) ? picked.filter((s) => s !== section) : [...picked, section]
  }

  async function next() {
    error = null
    try {
      const mine = offered.map((o) => o.section as string)
      // Screen time newly among their apps. One they had already is left as
      // this computer has it.
      const adds = picked.includes('screentime') && (!again || onboarding.isAppOff('screentime'))
      await onboarding.save((p) => ({
        appsOff: [
          ...p.appsOff.filter((s) => !mine.includes(s)),
          ...mine.filter((s) => !picked.includes(s as Section)),
        ],
      }))
      if (adds) {
        // A phone or a browser has no answer here, and nothing to turn on.
        await screentime.refreshStatus()
        if (screentime.status) await screentime.setTracking(true)
      }
      await done()
    } catch (e) {
      error = errorMessage(e)
    }
  }
</script>

<Stage
  mark={{ app: 'grid', tint: 'var(--accent)' }}
  title="What would you like in one place?"
  line="Pick what you need today. You can turn on the rest at any time in Settings → General."
  wide
  {onback}
  {at}
  {of}
  {error}
  next={{ label: 'Continue', run: next, busy: onboarding.busy }}
>
  <div class="tiles" role="group" aria-label="Apps">
    {#each offered as { section } (section)}
      {@const a = APPS[section]}
      {@const on = picked.includes(section)}
      <button
        type="button"
        class="tile"
        class:on
        role="checkbox"
        aria-checked={on}
        onclick={() => toggle(section)}
      >
        <span class="symbol" style:color="var(--app-{section})"
          ><Symbol name={a.symbol} size={22} /></span
        >
        <span class="what">
          <b>{a.label}</b>
          <small>{a.about}</small>
        </span>
        <span class="check" aria-hidden="true"
          >{#if on}<Icon name="tick" size={12} />{/if}</span
        >
      </button>
    {/each}
  </div>
  {#snippet under()}
    {#if records}
      Screen time keeps which apps you use on this computer, and their window titles, in your vault.<br
      />
    {/if}
    Home, your journal and the Assistant are always there.
  {/snippet}
</Stage>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(212px, 1fr));
    gap: var(--sp-2);
  }
  .tile {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    text-align: left;
    transition: border-color var(--fast) var(--ease);
  }
  .tile:hover {
    border-color: var(--border-strong);
  }
  .tile.on {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .symbol {
    display: grid;
    flex: none;
    margin-top: 1px;
  }
  .what {
    flex: 1;
    min-width: 0;
  }
  b {
    display: block;
    font-weight: 600;
  }
  small {
    display: block;
    margin-top: 2px;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .check {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-pill);
    color: var(--fg-on-accent);
  }
  .on .check {
    border-color: var(--accent);
    background: var(--accent);
  }
  :global([data-phone]) .tiles {
    grid-template-columns: 1fr;
  }
</style>
