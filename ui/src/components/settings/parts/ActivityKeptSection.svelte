<script lang="ts">
  // Settings → Security, Activity: how long the record of what happened is
  // kept, and clearing it. Neither can be undone, so a shorter time and a
  // clearing both ask first. The record itself is behind the bell; see
  // `docs/plans/activity.md`.

  import { onMount } from 'svelte'
  import { activity } from '../../../lib/activity/activity.svelte'
  import { api } from '../../../lib/api'
  import { app, handle } from '../../../lib/state.svelte'
  import { VaultError } from '../../../lib/types'
  import { notify } from '../../../lib/ui/notify.svelte'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  const CHOICES = [
    { label: 'Forever', value: 0 },
    { label: '1 year', value: 365 },
    { label: '90 days', value: 90 },
    { label: '30 days', value: 30 },
  ]

  /** Days, 0 for good; `null` until read, and for good where the computer
   *  with the vault is too old to keep a record. */
  let days = $state<number | null>(null)
  /** What is being asked about: a shorter time, or clearing. */
  let asking = $state<{ shorten: number } | 'clear' | null>(null)

  const shorter = $derived(asking === null || asking === 'clear' ? null : asking.shorten)
  const writable = $derived(app.status?.writable !== false)

  onMount(() => void read())

  async function read() {
    if (app.screen !== 'main') return
    try {
      days = (await api.activityKept()).days ?? 0
    } catch (e) {
      const older =
        e instanceof VaultError && (e.code === 'unknown_command' || e.code === 'unsupported')
      if (!older) await handle(e)
    }
  }

  function choose(value: number) {
    if (value === days) return
    const less = value !== 0 && (days === 0 || value < (days ?? 0))
    if (less) asking = { shorten: value }
    else void keep(value)
  }

  async function keep(value: number) {
    asking = null
    try {
      days = (await api.keepActivity(value || null)).days ?? 0
      // What was read may be gone.
      activity.reset()
    } catch (e) {
      await handle(e)
    }
  }

  async function clear() {
    asking = null
    try {
      await api.clearActivity()
      activity.reset()
      notify.info('Activity cleared.')
    } catch (e) {
      await handle(e)
    }
  }
</script>

{#if days !== null}
  <SettingsSection title="Activity">
    <ChoiceRow
      label="Keep activity"
      hint="The record of what happened. Anything older is forgotten."
      value={days}
      options={CHOICES}
      disabled={!writable}
      onchange={choose}
    />
    <ActionRow
      label="Clear activity"
      hint="Forgets the record, but not unlocks, passwords and other security events."
      button="Clear…"
      danger
      disabled={!writable}
      onclick={() => (asking = 'clear')}
    />
  </SettingsSection>
{/if}

{#if asking === 'clear'}
  <ConfirmDialog
    title="Clear activity?"
    detail="This removes the record of what happened and when Jatayu was used. Unlocks, passwords and other security events stay. You can’t undo it."
    confirmLabel="Clear activity"
    onconfirm={() => void clear()}
    oncancel={() => (asking = null)}
  />
{:else if shorter !== null}
  <ConfirmDialog
    title="Keep less activity?"
    detail={`Anything older than ${shorter === 365 ? '1 year' : `${shorter} days`} is removed, security events too. You can’t undo it.`}
    confirmLabel="Remove older"
    onconfirm={() => void keep(shorter)}
    oncancel={() => (asking = null)}
  />
{/if}
