<script lang="ts">
  // The warning for mail that is not going out. A message the server will
  // not take sits in the Outbox, and a person who never opens it would
  // believe it was sent -- the worst thing mail can do quietly. So it is
  // said at the top of the Mail list, and on the Overview, for as long as
  // anything is stuck, with the newest reason and one button to the list.
  //
  // Drawn only while something is in the Outbox, and not over the Outbox
  // list itself (`inOutbox`), which says the same thing in more detail.

  import { mail } from '../../lib/mail/mail.svelte'
  import { app } from '../../lib/state.svelte'
  import Icon from '../ui/Icon.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let { inOutbox = false }: { inOutbox?: boolean } = $props()

  const count = $derived(mail.outbox.length)
  // Newest first, as `outbox` lists them: the reason that is freshest news.
  const newest = $derived(mail.outbox[0])
  const reason = $derived(
    newest?.draft.sendError ?? (newest?.waiting ? 'It hasn’t been sent yet.' : ''),
  )

  async function open() {
    if (handedOver('mail', 'outbox:')) return
    if (!(await app.goTo('mail'))) return
    await mail.start()
    mail.selectOutbox(null)
  }
</script>

{#if count > 0 && !inOutbox && app.canShow('mail')}
  <div class="alert" role="alert">
    <span class="mark"><Icon name="alert" size={18} /></span>
    <div class="text">
      <strong>
        {count === 1 ? 'A message is' : `${count} messages are`} stuck in the Outbox
      </strong>
      {#if reason}
        <span class="reason" title={reason}>{reason}</span>
      {/if}
    </div>
    <button class="btn btn-outline btn-sm open" onclick={() => void open()}> Open Outbox </button>
  </div>
{/if}

<style>
  .alert {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    margin: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    color: var(--fg);
    flex: none;
  }

  .mark {
    display: grid;
    flex: none;
    color: var(--danger);
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
    gap: 2px;
    font-size: var(--text-sm);
  }

  strong {
    color: var(--danger);
    font-weight: 600;
  }

  .reason {
    overflow: hidden;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .open {
    flex: none;
  }

  :global([data-phone]) .open {
    min-height: 40px;
  }
</style>
