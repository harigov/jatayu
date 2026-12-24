<!--
  "Get notifications on this iPhone": the one question that offers the
  phone's notifications, put once the app is signed in and its first screen
  is up (`phone-notify.svelte.ts`). Turn on asks the system; Not now is
  remembered on this phone and the card never comes back -- Settings →
  Notifications → Your phone can always turn them on.

  Styled like the meeting offer above the panes: a question with two
  answers, which a toast that goes away on its own would not be.
-->
<script lang="ts">
  import { phoneNotify } from '../../lib/phone/phone-notify.svelte'
  import { isIOS } from '../../lib/platform'
  import { offerLine } from '../../lib/phone/phone-notify-text'
  import { push } from '../../lib/phone/push.svelte'

  const phone = isIOS() ? 'iPhone' : 'phone'
</script>

{#if phoneNotify.offering}
  <div class="notice" role="region" aria-label="Notifications">
    <div class="text">
      <b>Get notifications on this {phone}</b>
      <span
        >{offerLine(
          phoneNotify.status?.push ?? false,
          push.appleKey === null && !phoneNotify.status?.relayed,
        )}</span
      >
      {#if phoneNotify.error}<span class="error" role="alert">{phoneNotify.error}</span>{/if}
    </div>
    <div class="actions">
      <button
        class="btn btn-sm btn-primary"
        disabled={phoneNotify.busy}
        onclick={() => void phoneNotify.accept()}>Turn on</button
      >
      <button
        class="btn btn-sm btn-outline"
        disabled={phoneNotify.busy}
        onclick={() => phoneNotify.decline()}>Not now</button
      >
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-3) var(--sp-4);
    align-items: center;
    justify-content: space-between;
    padding: var(--sp-3) var(--sp-4);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-sm);
    background: color-mix(in oklab, var(--accent) 10%, var(--bg-raised));
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .text span {
    color: var(--fg-muted);
  }
  .text .error {
    color: var(--danger);
    font-size: var(--text-xs);
  }
  .actions {
    display: flex;
    gap: var(--sp-2);
    flex-shrink: 0;
  }
</style>
