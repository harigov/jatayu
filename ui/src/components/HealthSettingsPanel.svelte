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
  //   Reminders      dose reminders, how long a quiet source may be, and
  //                  glucose notices. Not an alarm: a sensor's own alarms stay
  //                  the safety alarm.
  //   Units & food   how a number is shown, and the key for the USDA's
  //                  FoodData Central.
  //
  // The privacy note stays below the tabs, so it is read whichever is open.
  // Each tab but Sources needs the settings and waits for them itself.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as it was understood.

  import { health } from '../lib/health.svelte'
  import { panels } from '../lib/panels.svelte'
  import { settingsParts } from '../lib/settings-map'
  import { takesPart } from '../lib/settings-part.svelte'
  import { shownTab } from '../lib/subtabs'
  import HealthImport from './HealthImport.svelte'
  import HealthConnectorImport from './HealthConnectorImport.svelte'
  import HealthSettingsDisplay from './HealthSettingsDisplay.svelte'
  import HealthSettingsGoals from './HealthSettingsGoals.svelte'
  import HealthSettingsNotices from './HealthSettingsNotices.svelte'
  import HealthSettingsYou from './HealthSettingsYou.svelte'
  import HealthSources from './HealthSources.svelte'
  import SubTabs from './SubTabs.svelte'
  import InfoTip from './settings/InfoTip.svelte'

  // Opened straight from Settings, before the app ever was, nothing here is
  // loaded: ask for it.
  if (!health.loaded) void health.start()

  const tabs = settingsParts('health')
  let picked = $state('sources')
  takesPart(
    tabs.map((t) => t.id),
    (id) => (picked = id),
  )
  const sub = $derived(shownTab(tabs, picked))
</script>

<SubTabs
  {tabs}
  bind:value={() => sub, (v: string) => (picked = v)}
  label="Health settings sections"
/>

{#if sub === 'sources'}
  <div class="sources">
    <HealthSources />
    <HealthImport />
    {#each health.importedConnectors as c (c.id)}
      <HealthConnectorImport info={c} />
    {/each}
  </div>
{:else if sub === 'you'}
  <HealthSettingsYou />
{:else if sub === 'goals'}
  <HealthSettingsGoals />
{:else if sub === 'notices'}
  <HealthSettingsNotices />
{:else}
  <HealthSettingsDisplay />
{/if}

<p class="privacy">
  Sealed in your vault. If a model you use runs in the cloud, what the assistant reads goes there.
  Not a medical device.
  <InfoTip
    label="Health data"
    text="Unreadable while the vault is locked. Meal, body and document pictures are sent only when you ask for them to be read. Health Auto Export’s token can only add readings, and you can revoke it. No diagnosis, no dose advice."
  />
  <button class="set-textlink" onclick={() => panels.openSettings('models')}>Models</button>
</p>

<style>
  .sources > :global(* + *) {
    margin-top: var(--sp-8);
  }
  /* The sources and the Apple import head themselves with a small capital
     line; here they are sections like the rest of the page. */
  .sources :global(.source-list .head > .eyebrow),
  .sources :global(.import > .eyebrow) {
    font-size: var(--text-md);
    font-weight: 650;
    letter-spacing: normal;
    text-transform: none;
    color: var(--fg);
  }
  .privacy {
    margin: var(--sp-8) 0 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
</style>
