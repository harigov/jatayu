<script lang="ts">
  // The end, which is a beginning: three things worth doing first, each a
  // press away, or just the door. Over them, the video that walks through a
  // first day, for anybody who would rather be shown; it plays over this
  // screen, and never by itself.
  import { agent } from '../../lib/assistant/agent.svelte'
  import { sayNotSent } from '../../lib/goals/plan-actions'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import type { Section } from '../../lib/apps'
  import type { SymbolName } from '../../lib/symbols'
  import { app } from '../../lib/state.svelte'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { FIRST_DAY, videoOf } from '../../lib/help/videos'
  import VideoCard from '../help/VideoCard.svelte'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'
  import Stage from './Stage.svelte'

  let { onback, at, of }: StepProps = $props()

  const firstDay = videoOf(FIRST_DAY)
  const name = $derived(onboarding.answers.callMe)

  interface Start {
    label: string
    symbol: SymbolName
    tint: string
    run: () => unknown
  }
  const go = (section: Section) => () => app.goTo(section)

  async function plan() {
    if (!agent.open) await agent.toggle()
    await agent.ensureLoaded()
    if (!(await agent.openRegular())) return sayNotSent()
    await agent.send('Help me plan today.', null)
  }

  const starts = $derived.by<Start[]>(() => {
    const out: Start[] = []
    if (agent.ready)
      out.push({
        label: 'Plan today with Jatayu',
        symbol: 'sparkle',
        tint: 'var(--app-assistant)',
        run: plan,
      })
    if (onboarding.wantsMail && accounts.list.some((a) => a.services.mail))
      out.push({
        label: 'See what’s in your inbox',
        symbol: 'mail',
        tint: 'var(--app-mail)',
        run: go('mail'),
      })
    if (app.canShow('todo'))
      out.push({
        label: 'Add your first task',
        symbol: 'check',
        tint: 'var(--app-todo)',
        run: go('todo'),
      })
    if (app.canShow('feed'))
      out.push({
        label: 'Follow something to read',
        symbol: 'rss',
        tint: 'var(--app-feed)',
        run: go('feed'),
      })
    out.push({
      label: 'Write today’s page in your journal',
      symbol: 'book',
      tint: 'var(--app-journal)',
      run: go('journal'),
    })
    return out.slice(0, 3)
  })
</script>

<Stage
  mark="bird"
  title={name ? `You’re ready, ${name}` : 'You’re ready'}
  line={agent.ready
    ? 'Ask Jatayu anything, or start with one of these.'
    : 'Start with one of these, or have a look around.'}
  {onback}
  {at}
  {of}
  error={onboarding.error}
  next={{ label: 'Open Jatayu', run: () => onboarding.finish(), busy: onboarding.busy }}
>
  {#if firstDay}
    <div class="watch">
      <VideoCard of={firstDay} />
      <p>Plays from our website.</p>
    </div>
  {/if}
  <ul>
    {#each starts as s (s.label)}
      <li>
        <button type="button" disabled={onboarding.busy} onclick={() => onboarding.finish(s.run)}>
          <span class="symbol" style:color={s.tint}><Symbol name={s.symbol} size={20} /></span>
          <span class="label">{s.label}</span>
          <span class="chevron"><Icon name="chevron" size={14} /></span>
        </button>
      </li>
    {/each}
  </ul>
  {#snippet under()}
    {#if phone.on}
      Help is in More, whenever something isn’t clear.
    {:else}
      The <b>?</b> at the top right explains whatever you’re looking at.
    {/if}
  {/snippet}
</Stage>

<style>
  .watch {
    margin-bottom: var(--sp-3);
  }
  .watch p {
    margin: var(--sp-1) 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  ul {
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    list-style: none;
    overflow: hidden;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-height: 48px;
    padding: var(--sp-2) var(--sp-4);
    text-align: left;
  }
  button:hover {
    background: var(--bg-hover);
  }
  .symbol {
    display: grid;
  }
  .label {
    flex: 1;
  }
  .chevron {
    display: grid;
    color: var(--fg-faint);
  }
</style>
