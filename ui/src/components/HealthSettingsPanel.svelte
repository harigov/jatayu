<script lang="ts">
  // Settings → Health, in tabs so each one is short enough to read at once
  // and a setting is found by what it is for rather than by scrolling.
  //
  //   Sources        where the data comes from: the iPhone, this app on a
  //                  phone, an Apple export, a connector's own import. This
  //                  is the tab a person with no source yet is sent to.
  //   You            sex, birth date, height, skin tone and the body's look.
  //   Goals          the person's own targets: activity goals, nutrition
  //                  targets (and the daily values they are read against) and
  //                  training targets. Nobody else's idea of what they should
  //                  reach.
  //   Notices        dose reminders, how long a quiet source may be, and
  //                  glucose notices. Not an alarm: a sensor's own alarms stay
  //                  the safety alarm.
  //   Units & food   how a number is shown, and the key for the USDA's
  //                  FoodData Central.
  //
  // The privacy note stays below the tabs, so it is read whichever is open.
  // Each tab but Sources needs the settings and waits for them itself.
  //
  // Every control saves as it is changed, as Screen time's do. A number is
  // read when the field is left, kept inside what makes sense, and shown back
  // as it was understood.
  //
  // The controls in the tabs share one look, drawn here with `:global` under
  // `.panes` because Svelte scopes a style to the component that wrote it and
  // the markup lives in the tabs.

  import { health } from '../lib/health.svelte'
  import { panels } from '../lib/panels.svelte'
  import HealthImport from './HealthImport.svelte'
  import HealthConnectorImport from './HealthConnectorImport.svelte'
  import HealthSettingsDisplay from './HealthSettingsDisplay.svelte'
  import HealthSettingsGoals from './HealthSettingsGoals.svelte'
  import HealthSettingsNotices from './HealthSettingsNotices.svelte'
  import HealthSettingsYou from './HealthSettingsYou.svelte'
  import HealthSources from './HealthSources.svelte'
  import SubTabs from './SubTabs.svelte'

  // Opened straight from Settings, before the app ever was, nothing here is
  // loaded: ask for it.
  if (!health.loaded) void health.start()

  type Tab = 'sources' | 'you' | 'goals' | 'notices' | 'display'

  const TABS: { id: Tab; label: string }[] = [
    { id: 'sources', label: 'Sources' },
    { id: 'you', label: 'You' },
    { id: 'goals', label: 'Goals' },
    { id: 'notices', label: 'Notices' },
    { id: 'display', label: 'Units & food' },
  ]

  let tab = $state<Tab>('sources')

  // Opened at a tab by name -- a caller that knows which one it wants passes
  // its id as the part.
  $effect(() => {
    const part = panels.settingsPart
    if (part && TABS.some((t: { id: Tab }) => t.id === part)) {
      tab = part as Tab
      panels.settingsPart = null
    }
  })
</script>

<div class="panes">
  <div>
    <SubTabs tabs={TABS} bind:value={tab} label="Health settings sections" />

    {#if tab === 'sources'}
      <div class="stack">
        <HealthSources />
        <HealthImport />
        {#each health.importedConnectors as c (c.id)}
          <HealthConnectorImport info={c} />
        {/each}
      </div>
    {:else if tab === 'you'}
      <HealthSettingsYou />
    {:else if tab === 'goals'}
      <HealthSettingsGoals />
    {:else if tab === 'notices'}
      <HealthSettingsNotices />
    {:else}
      <HealthSettingsDisplay />
    {/if}
  </div>

  <p class="hint">
    Your health data is sealed in the vault with everything else, so it is unreadable while the
    vault is locked. The assistant can read it to answer you, using the models you have set up under
    <button class="link" onclick={() => panels.openSettings('models')}>Models</button>: if one of
    them runs in the cloud, what it reads goes there. A photo of a meal or of your body, or the
    pages of a document, are sent only when you ask for them to be read. The token Health Auto
    Export sends with can only add readings: it cannot read anything, and you can revoke it at any
    time. This is not a medical device. It makes no diagnosis and gives no advice about a dose.
  </p>
</div>

<style>
  .panes {
    display: flex;
    flex-direction: column;
    gap: var(--sp-8);
    min-width: 0;
  }
  .panes :global(.stack) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-8);
    min-width: 0;
  }
  .panes :global(.hs-tab) :global(section) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .hint {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .panes :global(.hs-tab) :global(.hint) {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .panes :global(.hs-tab) :global(.link) {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .panes :global(.hs-tab) :global(.link:hover) {
    text-decoration: underline;
  }
  .panes :global(.hs-tab) :global(.error) {
    margin: 0;
  }

  .panes :global(.hs-tab) :global(.setting) {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .panes :global(.hs-tab) :global(.setting > span) {
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg-muted);
  }
  .panes :global(.hs-tab) :global(.row-setting > span:first-child) {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .panes :global(.hs-tab) :global(b) {
    font-size: var(--text-base);
    font-weight: 600;
  }
  .panes :global(.hs-tab) :global(small) {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  .panes :global(.hs-tab) :global(.row-setting) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    min-width: 0;
  }
  .panes :global(.hs-tab) :global(.with-unit) {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 6.5rem;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .panes :global(.hs-tab) :global(.with-unit input) {
    width: 6rem;
    text-align: right;
  }

  .panes :global(.hs-tab) :global(input:not([type='checkbox'])),
  .panes :global(.hs-tab) :global(select) {
    min-width: 0;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: var(--text-base);
    user-select: text;
  }
  .panes :global(.hs-tab) :global(input:not([type='checkbox']):focus),
  .panes :global(.hs-tab) :global(select:focus) {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--accent) 16%, transparent);
  }
  .panes :global(.hs-tab) :global(.setting input),
  .panes :global(.hs-tab) :global(.setting select) {
    width: 100%;
  }

  .link {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .link:hover {
    text-decoration: underline;
  }
  .panes :global(.hs-tab) :global(.link.danger) {
    color: var(--danger);
  }
  /* A link inside a sentence stays on the sentence's line. */
  .hint .link {
    display: inline;
    font-size: inherit;
  }
</style>
