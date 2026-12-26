<script lang="ts">
  // "What AI may do": the six-permission, two-column grid that sits in
  // both the add-account sheet and an account's detail, so it can be set
  // before the first save and changed just as easily afterwards -- the plan
  // asks for both.
  //
  // Assistant and MCP get their own column because they can disagree about
  // the same account: a work inbox can stay fully open to MCP -- the person
  // chose to connect that client -- while the assistant, which nobody
  // explicitly invited into this account's mail, waits for the "I
  // understand" below before it is offered any of these tools at all.
  //
  // Controlled, like every other editor in this codebase: the caller owns
  // the account (or the account-to-be), this only draws it and reports what
  // changed.

  import {
    PERMISSIONS,
    TOOL_SENDING,
    toolSending,
    withToolSending,
    type AccessSwitch,
  } from '../../lib/accounts/accounts'
  import type { AgentCallerKind, AgentMailAccess } from '../../lib/types'
  import InfoTip from '../ui/InfoTip.svelte'

  let {
    assistantAccess,
    mcpAccess,
    providerName,
    acknowledged,
    disabled = false,
    ackUnavailable = null,
    onchange,
    onacknowledge,
  }: {
    assistantAccess: AgentMailAccess
    mcpAccess: AgentMailAccess
    /** What to call the assistant's model provider -- see `providerLabel`. */
    providerName: string
    /** Has this account's `assistantProviderAcknowledged` been set? */
    acknowledged: boolean
    disabled?: boolean
    /**
     * Why there is nothing to agree to yet -- the models have not been read
     * -- or `null`. A tick then would store no endpoints at all while the
     * box looked ticked, so it is refused rather than taken.
     */
    ackUnavailable?: string | null
    onchange: (caller: AgentCallerKind, access: AgentMailAccess) => void
    onacknowledge: (ack: boolean) => void
  } = $props()

  const uid = $props.id()

  function toggle(caller: AgentCallerKind, key: AccessSwitch, checked: boolean) {
    const current = caller === 'assistant' ? assistantAccess : mcpAccess
    onchange(caller, { ...current, [key]: checked })
  }
</script>

<div class="grid" role="table" aria-label="What AI may do with this mail">
  <div class="row head" role="row">
    <span role="columnheader"></span>
    <span role="columnheader">Assistant</span>
    <span role="columnheader"
      >Other tools <InfoTip
        label="Other tools"
        text="Other AI tools you’ve let into Jatayu, over MCP."
      /></span
    >
  </div>

  <p class="provider-line">
    When you ask Jatayu about your mail, it’s sent to <strong>{providerName}</strong>.
  </p>

  {#each PERMISSIONS as p (p.key)}
    <div class="row" class:send={p.key === 'send'} role="row">
      <span class="label" role="rowheader">{p.label}</span>
      <input
        type="checkbox"
        aria-label="Let Jatayu {p.label.toLowerCase()}"
        checked={assistantAccess[p.key]}
        {disabled}
        onchange={(e) => toggle('assistant', p.key, e.currentTarget.checked)}
      />
      {#if p.key === 'send'}
        <!-- A choice of three, below: a box cannot say whether to ask. -->
        <span></span>
      {:else}
        <input
          type="checkbox"
          aria-label="Let other tools {p.label.toLowerCase()}"
          checked={mcpAccess[p.key]}
          {disabled}
          onchange={(e) => toggle('mcp', p.key, e.currentTarget.checked)}
        />
      {/if}
    </div>
  {/each}

  <div class="sending" role="radiogroup" aria-labelledby="{uid}-sending">
    <span class="label" id="{uid}-sending">Send, for other tools</span>
    {#each TOOL_SENDING as choice (choice.value)}
      <label class="check-row" class:disabled>
        <input
          type="radio"
          name="{uid}-sending"
          value={choice.value}
          checked={toolSending(mcpAccess) === choice.value}
          {disabled}
          onchange={() => onchange('mcp', withToolSending(mcpAccess, choice.value))}
        />
        <span>
          {choice.label}
          {#if choice.note}<small>{choice.note}</small>{/if}
        </span>
      </label>
    {/each}
  </div>

  <p class="hint">Jatayu itself always asks before it sends.</p>

  <label class="ack">
    <input
      type="checkbox"
      checked={acknowledged}
      disabled={disabled || (ackUnavailable != null && !acknowledged)}
      onchange={(e) => onacknowledge(e.currentTarget.checked)}
    />
    <span> I understand. Jatayu can’t use this account’s mail until this is checked. </span>
  </label>
  {#if ackUnavailable}
    <p class="hint">{ackUnavailable}</p>
  {/if}
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: var(--sp-2) var(--sp-3);
    align-items: center;
  }

  .row {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    align-items: center;
    padding: 3px 0;
  }
  .row.head {
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--fg-subtle);
  }
  .row.head span:not(:first-child) {
    justify-self: center;
  }
  /* Send is visually distinct -- it is the one action that reaches somebody
     who is not the user, and the plan asks for it to read that way. */
  .row.send {
    border-top: 1px solid var(--border);
  }
  .row.send .label {
    font-weight: 600;
  }

  .label {
    font-size: var(--text-sm);
    color: var(--fg);
  }

  input[type='checkbox'] {
    justify-self: center;
    accent-color: var(--accent);
  }

  .provider-line {
    grid-column: 1 / -1;
    margin: 0 0 var(--sp-1);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }

  .hint {
    grid-column: 1 / -1;
    margin: var(--sp-1) 0 0;
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }

  .sending {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  .sending .label {
    font-weight: 600;
  }
  .sending .check-row > input {
    margin-top: 0;
  }
  :global(:root[data-phone]) .sending {
    gap: 0;
  }
  :global(:root[data-phone]) .sending .check-row {
    min-height: 44px;
    padding-block: 10px;
  }

  .ack {
    grid-column: 1 / -1;
    display: flex;
    gap: var(--sp-2);
    align-items: flex-start;
    margin-top: var(--sp-2);
    cursor: pointer;
  }
  .ack input {
    flex: none;
    margin-top: 2px;
  }
  .ack span {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    line-height: var(--leading-normal);
  }
</style>
