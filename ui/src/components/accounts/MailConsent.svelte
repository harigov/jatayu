<script lang="ts">
  // What saying yes to "Let Jatayu work with this mail?" means: what it does,
  // what is sent, and to whom. Asked in the first run and in Settings, in the
  // same words.
  let {
    sentTo,
    stays = false,
  }: {
    /** Who the messages go to. */
    sentTo: string
    /** The models run where the mail is kept, so nothing is sent. */
    stays?: boolean
  } = $props()
</script>

<div class="ask">
  <ul>
    <li>Sorts your inbox, so what matters comes first</li>
    <li>Includes your mail in your brief and in its answers</li>
    <li>Drafts replies for you to check. Only you can send them</li>
    <li>Archives, files and deletes when you ask it to</li>
  </ul>
  <p>
    {#if stays}
      Your mail is read on your own computer and isn’t sent anywhere.
    {:else}
      To do this, Jatayu sends mail to {sentTo}: the start of each message to sort it, and the whole
      conversation when it drafts or answers. Sorting begins with the last 30 days.
    {/if}
    You can change this in Settings → Accounts.
  </p>
</div>

<style>
  .ask {
    padding: var(--sp-4) var(--sp-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    line-height: var(--leading-snug);
  }
  ul {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding-left: 1.2em;
  }
  p {
    margin: var(--sp-4) 0 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
</style>
