<script lang="ts">
  // Settings → Notifications → Standing requests: what the person asked for
  // that keeps holding -- "keep me posted on the agents by voice until I'm
  // back at my desk" -- each with a way to end it, and a small form to make
  // one by hand. Most are made by saying so to the assistant; this is where
  // they can be seen and ended without asking.
  //
  // Each add and each end is saved at once, through its own command: a
  // standing request is a thing made or ended, not a choice in a draft.

  import { UNTIL_CHOICES, requestText, sourceName, untilText } from '../../../lib/notices/notices'
  import { notices } from '../../../lib/notices/notices.svelte'
  import type { NoticeChannel, NoticeUntil, StandingRequest } from '../../../lib/types'
  import NoticesChannels from './NoticesChannels.svelte'
  import NoticesTime from './NoticesTime.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  /** The requests that still hold, newest first. */
  const active = $derived(notices.standing)
  /** What a request can be about: every source but feedback on what the
   *  person did themselves, which is never routed anywhere else. */
  const about = $derived([
    { value: '*', label: 'Everything' },
    ...notices.sources
      .filter((s) => !s.ownAction)
      .map((s) => ({ value: s.key, label: sourceName(s.key, notices.sources) })),
  ])

  type UntilKind = NoticeUntil['type']
  /** The ways one can end, in the words it is said back with, and a time. */
  const UNTILS: { value: UntilKind; label: string }[] = [
    ...UNTIL_CHOICES.map((u) => ({ value: u.type, label: capital(untilText(u)) })),
    { value: 'at', label: 'Until a time' },
  ]

  function capital(s: string): string {
    return s.charAt(0).toUpperCase() + s.slice(1)
  }

  let source = $state('*')
  let channel = $state<NoticeChannel | null>(null)
  let until = $state<UntilKind>('endOfDay')
  /** The instant, for `until` at a time. */
  let at = $state<string | null>(null)
  let adding = $state(false)
  /** The request whose End is under way, so a double press does nothing. */
  let ending = $state<string | null>(null)
  /** What the last add came to, said beside its button. */
  let said = $state<string | null>(null)

  const canAdd = $derived(!adding && (until !== 'at' || at !== null))

  /** The `until` the form says, or `null` while a time is wanted and missing. */
  function chosenUntil(): NoticeUntil | null {
    switch (until) {
      case 'at':
        return at ? { type: 'at', at } : null
      case 'stop':
        return { type: 'stop' }
      case 'endOfDay':
        return { type: 'endOfDay' }
      case 'voiceEnds':
        return { type: 'voiceEnds' }
      case 'backAtDesk':
        return { type: 'backAtDesk' }
    }
  }

  async function add(e: Event) {
    e.preventDefault()
    const ends = chosenUntil()
    if (!canAdd || !ends) return
    adding = true
    said = null
    try {
      const made = await notices.addRequest({
        source,
        ...(channel ? { channel } : {}),
        until: ends,
      })
      if (made) {
        said = 'Added.'
        at = null
      }
    } finally {
      adding = false
    }
  }

  async function end(r: StandingRequest) {
    if (ending) return
    ending = r.id
    said = null
    try {
      await notices.endRequest(r.id)
    } finally {
      ending = null
    }
  }
</script>

<SettingsSection
  title="Standing requests"
  note="Ask the assistant, “keep me posted by voice until I’m back”, or add one here."
  info="Something you asked for that keeps holding until the time you gave."
>
  {#snippet aside()}
    {#if active.length > 0}{active.length}{/if}
  {/snippet}
  {#if active.length === 0}
    <p class="set-pad set-empty">No standing requests. Everything reaches you as set above.</p>
  {:else}
    <ul class="set-list" aria-label="Standing requests">
      {#each active as r (r.id)}
        {@const words = requestText(r, notices.sources)}
        <li>
          <span class="set-item">
            {words}
            {#if r.said}<small class="quote">You said “{r.said}”</small>{/if}
          </span>
          <button
            class="btn btn-outline btn-sm"
            disabled={ending !== null}
            aria-label="End: {words}"
            onclick={() => void end(r)}
          >
            End
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <form class="set-rows" onsubmit={add}>
    <div class="set-group">Add one</div>
    <ChoiceRow
      label="About"
      value={source}
      options={about}
      onchange={(v: string) => (source = v)}
    />
    <NoticesChannels
      name="Reach me"
      value={channel}
      label="Where to reach you"
      onchange={(c: NoticeChannel | null) => (channel = c)}
    />
    <ChoiceRow
      label="For how long"
      value={until}
      options={UNTILS}
      onchange={(v: UntilKind) => (until = v)}
    />
    {#if until === 'at'}
      <SettingRow label="Time" child>
        <NoticesTime bind:value={at} label="Until what time" />
      </SettingRow>
    {/if}
    <div class="set-pad set-buttons end">
      {#if said}<span class="said-now" role="status">{said}</span>{/if}
      <button class="btn btn-outline" type="submit" disabled={!canAdd}>
        {adding ? 'Adding…' : 'Add standing request'}
      </button>
    </div>
  </form>
</SettingsSection>

<style>
  .quote {
    display: block;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  form {
    border-top: 1px solid var(--border);
  }
  .said-now {
    flex: 1;
  }
</style>
