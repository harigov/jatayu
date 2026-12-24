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

  import { health } from '../../../lib/health/health.svelte'
  import { panels } from '../../../lib/ui/panels.svelte'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { shownTab } from '../../../lib/ui/subtabs'
  import HealthImport from '../../health/HealthImport.svelte'
  import HealthConnectorImport from '../../health/HealthConnectorImport.svelte'
  import HealthSettingsDisplay from '../parts/HealthSettingsDisplay.svelte'
  import HealthSettingsGoals from '../parts/HealthSettingsGoals.svelte'
  import HealthSettingsNotices from '../parts/HealthSettingsNotices.svelte'
  import HealthSettingsYou from '../parts/HealthSettingsYou.svelte'
  import HealthSources from '../../health/HealthSources.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import InfoTip from '../InfoTip.svelte'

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
  <HealthSources />
  <HealthImport />
  {#each health.importedConnectors as c (c.id)}
    <HealthConnectorImport info={c} />
  {/each}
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
  Sealed in your vault. With a cloud model, what the assistant reads goes to it, as do meal, body
  and document pictures you ask to have read. You choose in
  <button class="set-textlink" onclick={() => panels.openSettings('models')}>Models</button>. Not a
  medical device.
  <InfoTip
    label="Health data"
    text="Unreadable while the vault is locked. Health Auto Export’s token can only add readings, and you can revoke it. No diagnosis, no dose advice."
  />
</p>

<style>
  .privacy {
    margin: var(--sp-8) 0 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
</style>
