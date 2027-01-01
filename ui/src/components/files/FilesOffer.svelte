<script lang="ts">
  // A question about the files folder with two answers, said once, at the top
  // of the list it is about.

  let {
    title,
    text,
    yes,
    onyes,
    onno,
  }: {
    title: string
    /** What saying yes does, and where anything goes. */
    text: string
    /** The word on the button that says yes. */
    yes: string
    onyes: () => unknown
    onno: () => unknown
  } = $props()
</script>

<section class="offer" aria-label={title}>
  <p>
    <strong>{title}</strong>
    <span>{text}</span>
  </p>
  <div class="ways">
    <button type="button" class="btn btn-sm" onclick={() => void onno()}>Not now</button>
    <button type="button" class="btn btn-outline btn-sm" onclick={() => void onyes()}>{yes}</button>
  </div>
</section>

<style>
  .offer {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2) var(--sp-3);
    margin: var(--sp-2) var(--sp-3);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--card-line);
    border-top-color: var(--card-edge);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  p {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  strong {
    color: var(--fg);
    font-weight: 500;
  }
  .ways {
    display: flex;
    gap: var(--sp-1);
    margin-left: auto;
  }
</style>
