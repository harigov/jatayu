<script lang="ts">
  // Compare the front photos of two body check-ins, side by side. The arrows
  // step each side through the check-ins that have a front photo, oldest to
  // newest, so a person can walk back through their progress.

  import { untrack } from 'svelte'
  import { fileUrl } from '../lib/api'
  import { dateFormat } from '../lib/format'
  import Sheet from './Sheet.svelte'
  import Icon from './Icon.svelte'
  import type { BodyCheckin, CheckinPhoto } from '../lib/types'

  interface Props {
    checkins: BodyCheckin[]
    thenId?: string | null
    nowId?: string | null
    onclose: () => void
  }
  let { checkins, thenId = null, nowId = null, onclose }: Props = $props()

  type SideKey = 'then' | 'now'

  interface Side {
    key: SideKey
    label: string
    checkin: BodyCheckin | null
    photo: CheckinPhoto | null
    at: number
  }

  function frontPhoto(checkin: BodyCheckin): CheckinPhoto | null {
    return checkin.photos?.find((photo) => photo.view === 'front') ?? null
  }

  const list = $derived(
    checkins
      .filter((checkin) => frontPhoto(checkin) !== null)
      .slice()
      .sort((a, b) => Date.parse(a.at) - Date.parse(b.at)),
  )

  let thenChoice = $state<string | null>(untrack(() => thenId))
  let nowChoice = $state<string | null>(untrack(() => nowId))

  const thenCheckin = $derived(list.find((c) => c.id === thenChoice) ?? list[0] ?? null)
  const nowCheckin = $derived(list.find((c) => c.id === nowChoice) ?? list[list.length - 1] ?? null)

  const sides = $derived.by((): Side[] => {
    const thenAt = thenCheckin ? list.findIndex((c) => c.id === thenCheckin.id) : -1
    const nowAt = nowCheckin ? list.findIndex((c) => c.id === nowCheckin.id) : -1
    return [
      {
        key: 'then',
        label: 'Then',
        checkin: thenCheckin,
        photo: thenCheckin ? frontPhoto(thenCheckin) : null,
        at: thenAt,
      },
      {
        key: 'now',
        label: 'Now',
        checkin: nowCheckin,
        photo: nowCheckin ? frontPhoto(nowCheckin) : null,
        at: nowAt,
      },
    ]
  })

  function dayOf(checkin: BodyCheckin): string {
    const ms = Date.parse(checkin.at)
    if (!Number.isFinite(ms)) return ''
    const offset = Number.isFinite(checkin.offsetMin) ? checkin.offsetMin : 0
    return new Date(ms + offset * 60_000).toISOString().slice(0, 10)
  }

  function dateLabel(checkin: BodyCheckin): string {
    const day = dayOf(checkin)
    if (!day) return 'Unknown date'
    return dateFormat({ day: 'numeric', month: 'short', year: 'numeric' }).format(
      new Date(`${day}T12:00:00`),
    )
  }

  function step(side: SideKey, delta: number) {
    const current = side === 'then' ? thenCheckin : nowCheckin
    if (!current) return
    const at = list.findIndex((c) => c.id === current.id)
    if (at < 0) return
    const next = list[at + delta]
    if (!next) return
    if (side === 'then') thenChoice = next.id
    else nowChoice = next.id
  }
</script>

<Sheet label="Compare photos" sheetClass="compare-sheet" {onclose}>
  <div class="sheet-scroll">
    <h2>Compare photos</h2>
    {#if list.length === 0}
      <p class="note">No check-in front photos yet.</p>
    {:else}
      <div class="pair">
        {#each sides as side (side.key)}
          <div class="side">
            <div class="side-head">
              <button
                type="button"
                class="arrow prev"
                aria-label={`Previous ${side.label.toLowerCase()} photo`}
                title="Previous"
                disabled={side.at <= 0}
                onclick={() => step(side.key, -1)}
              >
                <Icon name="chevron" size={14} />
              </button>
              <span class="side-label">{side.label}</span>
              <button
                type="button"
                class="arrow"
                aria-label={`Next ${side.label.toLowerCase()} photo`}
                title="Next"
                disabled={side.at < 0 || side.at >= list.length - 1}
                onclick={() => step(side.key, 1)}
              >
                <Icon name="chevron" size={14} />
              </button>
            </div>
            <div class="photo">
              {#if side.photo && side.checkin}
                <img
                  src={fileUrl(side.photo.file)}
                  alt={`${side.label} front photo from ${dateLabel(side.checkin)}`}
                />
              {:else}
                <span class="no-photo">No front photo</span>
              {/if}
            </div>
            <span class="date">{side.checkin ? dateLabel(side.checkin) : '—'}</span>
          </div>
        {/each}
      </div>
    {/if}
    <div class="sheet-row">
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={onclose}>Close</button>
    </div>
  </div>
</Sheet>

<style>
  :global(.sheet.compare-sheet) {
    width: min(640px, calc(100vw - var(--sp-8)));
  }

  h2 {
    font-size: var(--text-md);
    font-weight: 620;
    letter-spacing: -0.008em;
    margin-bottom: var(--sp-3);
  }
  .note {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-3);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  .side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .side-label {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .arrow {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex: none;
    border-radius: 50%;
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .arrow:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .arrow:disabled {
    opacity: 0.35;
    pointer-events: none;
  }
  .arrow.prev :global(.icon) {
    transform: rotate(180deg);
  }
  .photo {
    display: grid;
    place-items: center;
    aspect-ratio: 3 / 4;
    max-height: 50vh;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    overflow: hidden;
  }
  .photo img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .no-photo {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .date {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    text-align: center;
  }
</style>
