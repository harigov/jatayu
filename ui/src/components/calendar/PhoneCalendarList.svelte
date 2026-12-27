<script lang="ts">
  // The calendars on this phone, each with a checkbox, under the account the
  // phone has it from; or, when the phone was told not to share them, the way
  // to its settings.
  import { api } from '../../lib/api'
  import { byAccount, type PhoneCalendarPicker } from '../../lib/phone/phone-calendars.svelte'
  import { handheld } from '../../lib/platform'

  let { picker }: { picker: PhoneCalendarPicker } = $props()

  const groups = $derived(byAccount(picker.status?.calendars ?? []))

  const device = handheld()

  /** Back from the phone's settings, where access may have been allowed. */
  function returned() {
    if (document.visibilityState === 'visible' && picker.status?.access === 'denied')
      void picker.load()
  }
</script>

<svelte:document onvisibilitychange={returned} />

{#if picker.status?.access === 'denied'}
  <p class="hint">
    {#if device === 'phone'}
      This phone isn’t sharing its calendars with Jatayu. To change that, open the phone’s settings,
      then Permissions, then Calendar, and choose Allow.
    {:else}
      This {device} isn’t sharing its calendars with Jatayu. To change that, open Jatayu’s page in the
      {device}’s settings, tap Calendars and choose Full Access.
    {/if}
  </p>
  <button type="button" class="btn btn-outline" onclick={() => void api.openAppSettings()}>
    Open {device} settings
  </button>
{:else if picker.status?.access === 'granted'}
  {#each groups as group (group.account)}
    {#if group.account}<span class="eyebrow">{group.account}</span>{/if}
    <ul>
      {#each group.calendars as c (c.id)}
        <li>
          <label>
            <input
              type="checkbox"
              checked={picker.checked.includes(c.id)}
              disabled={picker.busy}
              onchange={() => picker.toggle(c.id)}
            />
            <span class="dot" style:--c={c.color || 'var(--fg-subtle)'} aria-hidden="true"></span>
            <span class="name">{c.name}</span>
          </label>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="hint">There are no calendars on this {device}.</p>
  {/each}
{/if}

<style>
  .eyebrow {
    display: block;
    margin: var(--sp-4) 0 var(--sp-1);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 44px;
    padding: var(--sp-2) var(--sp-4);
    cursor: pointer;
  }
  .dot {
    width: 10px;
    height: 10px;
    flex: none;
    border-radius: 50%;
    background: var(--c);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
