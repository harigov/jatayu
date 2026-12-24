<script lang="ts">
  // What one kind of non-person caller has done with mail: the assistant, or
  // an MCP client.
  //
  // Both kinds are drawn on Settings → Activity, from the one component --
  // `docs/plans/mail.md`'s risk table asks for what each did through
  // `origin`, and a person reading either should see the same shape: newest
  // first, an account, a subject, a link into Mail. MCP is grouped by client,
  // because more than one can be connected; the assistant is always exactly
  // one, so its own list is left flat.
  //
  // `mail_actions_by_origin` resolves the subject and the account itself --
  // this component only draws what comes back and opens Mail when a row
  // names a thread.
  import { api } from '../../lib/api'
  import { relativeTime } from '../../lib/format'
  import { mail } from '../../lib/mail/mail.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { MailActionByOrigin, MailAgentOriginKind } from '../../lib/types'
  import SettingsSection from '../settings/SettingsSection.svelte'

  let {
    kind,
    onloaded,
  }: {
    kind: MailAgentOriginKind
    /** How many rows were found, for the page to say so when there are none. */
    onloaded?: (count: number) => void
  } = $props()

  let rows = $state<MailActionByOrigin[]>([])
  let loaded = $state(false)

  async function load() {
    try {
      rows = await api.mailActionsByOrigin(kind, 20)
    } catch {
      // Nothing useful to say over a list that is a record and no more: it
      // stays empty and the section does not draw.
      rows = []
    } finally {
      loaded = true
      onloaded?.(rows.length)
    }
  }
  void load()

  /** `OpState::as_str`, in words. */
  const STATE_WORDS: Record<string, string> = {
    pending: 'Waiting',
    in_flight: 'Under way',
    done: 'Done',
    failed: 'Failed',
    cancelled: 'Cancelled',
  }

  interface Group {
    label: string | null
    rows: MailActionByOrigin[]
  }

  const groups = $derived.by((): Group[] => {
    if (kind !== 'mcp') return [{ label: null, rows }]
    const byClient = new Map<string, MailActionByOrigin[]>()
    for (const row of rows) {
      const label = row.client ?? 'An unnamed client'
      const list = byClient.get(label)
      if (list) list.push(row)
      else byClient.set(label, [row])
    }
    return [...byClient.entries()].map(([label, rows]) => ({ label, rows }))
  })

  function open(row: MailActionByOrigin) {
    if (!row.threadId) return
    // Belt and braces: `app.setSection` (which `openFromElsewhere` reaches
    // through `goTo`) already leaves Settings on its own now that Settings is
    // a page rather than a dialog raised over the app -- see
    // `SettingsView.svelte`'s header comment -- but saying it here too
    // costs nothing and keeps this working if that ever changes.
    panels.closeSettings()
    void mail.openFromElsewhere(row.threadId)
  }
</script>

{#if loaded && rows.length > 0}
  <SettingsSection
    title="What {kind === 'mcp' ? 'connected agents' : 'the assistant'} did with mail"
  >
    {#each groups as group (group.label ?? '')}
      {#if group.label}<div class="set-group">{group.label}</div>{/if}
      {#each group.rows as row (row.opId)}
        <button
          type="button"
          class="set-row set-link"
          disabled={!row.threadId}
          onclick={() => open(row)}
        >
          <span class="set-words">
            <span class="set-name">{row.subject ?? '(no subject)'}</span>
            <span class="set-hint" class:failed={row.state === 'failed'}
              >{STATE_WORDS[row.state] ?? row.state} · {row.account}</span
            >
          </span>
          <span class="set-value">{relativeTime(row.at)}</span>
        </button>
      {/each}
    {/each}
  </SettingsSection>
{/if}

<style>
  .set-link:disabled {
    cursor: default;
    opacity: 0.7;
  }
  .set-link:disabled:hover {
    background: none;
  }

  .set-hint.failed {
    color: var(--danger);
  }
</style>
