<script lang="ts">
  // The Undo at the foot of the window: the countdown after Send, and what an
  // archive, a trash, a snooze or a block can still be taken back with
  // (`undo.svelte.ts`). Mounted once in App.svelte, not in the Mail app: a
  // message goes on and sends whether or not Mail is on screen, so leaving
  // Mail mid-countdown used to take away the only way to take it back. Status
  // regions, so what happened is announced -- and the seconds are not, or
  // every one of them would be.
  import { mail } from '../../lib/mail/mail.svelte'
  import { relativeTime } from '../../lib/format'
  import { undo } from '../../lib/ui/undo.svelte'

  const pending = $derived(mail.sendingUndo)
  const done = $derived(undo.latest)
</script>

<div class="undo-pills">
  <div role="status" aria-live="polite">
    {#if done}
      {#key done.id}
        <div class="undo-pill">
          <span class="what">{done.text}</span>
          <span class="left" aria-hidden="true">{undo.secondsLeft}s</span>
          <button class="link" onclick={() => void undo.take()}>Undo</button>
        </div>
      {/key}
    {/if}
  </div>
  <div role="status" aria-live="polite">
    {#if pending}
      <div class="undo-pill">
        <span class="what">
          {#if pending.scheduled}
            <!-- A "send later" window can be hours out -- a countdown in
                 seconds would read as an absurd number. `relativeTime` gives
                 the same "in 3 hours" shape the rest of the app uses. -->
            Scheduled to send {relativeTime(new Date(pending.at).toISOString())}
          {:else}
            Sending <span aria-hidden="true">in {pending.secondsLeft}s</span>…
          {/if}
        </span>
        <button class="link" onclick={() => void mail.undoSend()}>Undo</button>
      </div>
    {/if}
  </div>
</div>

<style>
  /* Centred at the foot, where it always was. The toasts stack at the right
     corner, so the two sit side by side rather than on top of each other;
     above them, and above any dialog, in stacking order so Undo is never
     covered: Quick cleanup is a dialog, and undone from inside it. */
  .undo-pills {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--sp-8);
    z-index: 95;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-2);
    pointer-events: none;
  }
  .undo-pill {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-2) var(--sp-4);
    border-radius: var(--radius-pill);
    background: var(--float);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-lg);
    font-size: var(--text-sm);
    max-width: calc(100vw - var(--sp-4) * 2);
  }
  .what {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* As wide at 9 as at 10, so Undo stays under the pointer. */
  .left {
    flex: none;
    min-width: 3ch;
    text-align: right;
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .link {
    flex: none;
    color: var(--accent);
    font-weight: 500;
  }

  /* Above the bar of apps, not behind it. */
  :global([data-phone]) .undo-pills {
    bottom: calc(var(--bottombar-h) + var(--safe-bottom) + var(--strip, 0px) + var(--sp-4));
  }
  /* What went to Trash is at the end of the sentence, so it takes a second
     line before any of it is cut. */
  :global([data-phone]) .undo-pill {
    border-radius: var(--radius-lg);
  }
  :global([data-phone]) .what {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    white-space: normal;
  }
  :global([data-phone]) .link {
    min-height: 44px;
    padding: 0 var(--sp-2);
  }
</style>
