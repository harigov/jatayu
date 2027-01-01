<script lang="ts">
  // "Get more from Jatayu", at the top of Home for as long as it is useful:
  // the screens of the first run that were passed over, then the few things
  // worth doing in the first week. A row goes when it is done, and the whole
  // list can be put away.
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { mobileShell } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { briefs } from '../../lib/brief/brief.svelte'
  import { MORE, moreFor } from '../../lib/onboarding/more'
  import { FIRST_RUN, onboarding } from '../../lib/onboarding/onboarding.svelte'
  import { servesNothing } from '../../lib/settings/settings-shown'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import AddCalendar from '../calendar/AddCalendar.svelte'
  import InterviewSheet from '../interview/InterviewSheet.svelte'
  import Icon from '../ui/Icon.svelte'

  const show = $derived(app.setup != null && app.setup.finished && !app.setup.dismissed)
  let talking = $state(false)
  let addingCalendar = $state(false)

  $effect(() => {
    if (!show) return
    void accounts.load()
    if (app.canShow('calendar')) void calendar.start()
  })

  const passed = $derived(
    show
      ? onboarding.pending
          .map((id) => onboarding.shown.find((s) => s.id === id)!)
          .map((s) => ({
            id: s.id,
            label: s.todo,
            about: s.about,
            minutes: s.minutes,
            run: () => onboarding.rerun(s.id),
          }))
      : [],
  )
  const more = $derived(
    show
      ? moreFor({
          firstRun: onboarding.progress.done.includes(FIRST_RUN),
          done: onboarding.progress.done,
          ai: agent.ready,
          phone: mobileShell,
          canShare: !servesNothing() && !app.onSharedServer,
          local: app.vaultHere,
          feed: app.canShow('feed'),
          calendar: app.canShow('calendar'),
          briefWritten: briefs.latest !== null,
          mail: accounts.list.some((a) => a.services.mail && a.lastSyncedAt != null),
          googleCalendar: calendar.calendars.some((c) => c.provider === 'google'),
          outlook: accounts.list.some((a) => a.provider === 'microsoft'),
          googleByPassword: accounts.list.some(
            (a) => a.provider === 'google' && a.auth.type === 'password',
          ),
        }).map((id) => ({ id, ...MORE[id], run: () => start(id) }))
      : [],
  )
  const rows = $derived([...passed, ...more])

  async function start(id: keyof typeof MORE) {
    switch (id) {
      case 'more:brief':
        void briefs.makeNow('morning')
        break
      case 'more:interview':
        talking = true
        return
      case 'more:phone':
        panels.openSettings('devices')
        break
      // These two go by themselves, once there is one.
      case 'more:outlook':
        panels.openSettings('accounts')
        return
      case 'more:google-calendar':
        addingCalendar = true
        return
      case 'more:look':
        panels.openSettings('appearance')
        break
      case 'more:backup':
        panels.openSettings('backup')
        break
      case 'more:feed':
        await app.goTo('feed')
        break
    }
    await onboarding.tookUp(id)
  }
</script>

{#if rows.length > 0}
  <section class="more" aria-label="Get more from Jatayu">
    <header>
      <h2>Get more from Jatayu</h2>
      <button
        type="button"
        class="btn btn-sm"
        disabled={onboarding.busy}
        onclick={() => onboarding.dismiss()}>Hide</button
      >
    </header>
    <ul>
      {#each rows as r (r.id)}
        <li>
          <button type="button" disabled={onboarding.busy} onclick={() => void r.run()}>
            <span class="what">
              <span class="label">{r.label}</span>
              {#if r.about}<small>{r.about}</small>{/if}
            </span>
            <span class="time">{r.minutes} min</span>
            <span class="chevron"><Icon name="chevron" size={13} /></span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if addingCalendar}
  <AddCalendar onclose={() => (addingCalendar = false)} />
{/if}

{#if talking}
  <InterviewSheet
    mode="wizard"
    onclose={() => (talking = false)}
    onapplied={() => void onboarding.tookUp('more:interview')}
  />
{/if}

<style>
  .more {
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-3) var(--sp-3) var(--sp-2) var(--sp-5);
  }
  h2 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
  }
  ul {
    margin: 0;
    padding: 0 0 var(--sp-2);
    list-style: none;
  }
  li button {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-height: 44px;
    padding: var(--sp-2) var(--sp-5);
    text-align: left;
  }
  li button:hover {
    background: var(--bg-hover);
  }
  .what {
    flex: 1;
    min-width: 0;
  }
  .label {
    display: block;
  }
  small {
    display: block;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .time {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  .chevron {
    display: grid;
    color: var(--fg-faint);
  }
</style>
