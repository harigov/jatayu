<script lang="ts">
  // "On this phone", once, after a phone is paired with a vault elsewhere:
  // somebody who joins that way never sees setup, so what the phone itself has
  // to add is offered here -- its contacts, an iPhone's calendars and its
  // health data. It does not come up where none of the three is there.

  import { untrack } from 'svelte'
  import { mobileShell } from '../../lib/api'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { PhoneCalendarPicker } from '../../lib/phone/phone-calendars.svelte'
  import { phoneContacts } from '../../lib/phone/phone-contacts.svelte'
  import { phoneSync } from '../../lib/phone/phonesync.svelte'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import PhoneCalendarsRow from '../calendar/PhoneCalendarsRow.svelte'
  import PhoneContactsRow from '../library/PhoneContactsRow.svelte'
  import Sheet from '../ui/Sheet.svelte'

  const due = $derived(
    mobileShell &&
      app.screen === 'main' &&
      app.pairedNow !== null &&
      app.remote?.id === app.pairedNow,
  )
  const calendars = new PhoneCalendarPicker()
  let looked = $state(false)
  let asked = false

  const contactsHere = $derived(phoneContacts.available && app.supportsLibrary)
  const calendarsHere = $derived(calendars.available && app.supportsCalendar)
  const healthHere = $derived(app.canShow('health') && phoneSync.status?.health.available === true)
  const open = $derived(due && looked && (contactsHere || calendarsHere || healthHere))

  $effect(() => {
    if (!due || asked) return
    asked = true
    untrack(() => void look())
  })

  async function look() {
    await calendar.start()
    await Promise.all([phoneContacts.load(), calendars.load(), phoneSync.load()])
    looked = true
    // Nothing to offer, and the phone did answer: not asked about again.
    if (phoneContacts.status && !contactsHere && !calendarsHere && !healthHere) app.welcomed()
  }

  function openHealth() {
    app.welcomed()
    panels.openSettings('health', 'sources')
  }
</script>

{#if open}
  <Sheet title="On this phone" scrimCloses={false} onclose={() => app.welcomed()}>
    <div class="offers">
      {#if contactsHere}<PhoneContactsRow />{/if}
      {#if calendarsHere}<PhoneCalendarsRow picker={calendars} />{/if}
      {#if healthHere}
        <div class="health">
          <p class="title">Health data on this phone</p>
          <p>
            {phoneSync.status?.health.enabled
              ? 'Sent to Health from this phone.'
              : 'Steps, sleep and workouts, shown in Health.'}
          </p>
          <button type="button" class="btn btn-outline" onclick={openHealth}>
            {phoneSync.status?.health.enabled ? 'Open Health settings' : 'Set up'}
          </button>
        </div>
      {/if}
    </div>
    {#snippet footer()}
      <span class="spacer"></span>
      <button type="button" class="btn btn-primary" onclick={() => app.welcomed()}>Done</button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .offers {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }
  .health {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
    padding: var(--sp-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }
  p {
    margin: 0;
  }
  .title {
    font-weight: 600;
  }
  .health .btn {
    min-height: 44px;
  }
</style>
