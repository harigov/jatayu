<script lang="ts">
  // A body check-in: a few photos, the model's reading of them, and Save.
  //
  // The photos are the way in. The dialog opens on them: Front is the big
  // tile, Side and Back are smaller and optional, and the one primary button
  // reads them. Measurements and setting sizes by hand are out of the way
  // until asked for. Once the model has answered, the summary and body fat
  // are shown with Save; the nine sliders sit collapsed under Adjust.
  //
  // Whoever opens it sets `health.checkinOpen`, and this closes it the same
  // way. Photos uploaded for it stay in Files if the read fails (so sizes can
  // be set by hand with them), and go to the Files trash if the dialog is
  // cancelled. A saved check-in owns its photos.

  import { onDestroy } from 'svelte'
  import { health } from '../../lib/health/health.svelte'
  import { SIZE_GROUPS, clampTo, newId, typedNumber } from '../../lib/health/health'
  import { dateFormat } from '../../lib/format'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import Icon from '../ui/Icon.svelte'
  import type {
    BodyCheckin,
    BodyEstimate,
    BodyFatFrom,
    CheckinPhoto,
    CheckinSource,
    ManualReading,
    Metric,
    PhotoView,
    SizeGroup,
  } from '../../lib/types'

  type Step = 'photos' | 'reading' | 'review'
  type MeasureKey =
    'bodyFat' | 'waist' | 'neck' | 'chest' | 'hips' | 'upperArm' | 'forearm' | 'thigh' | 'calf'

  const VIEWS: { value: PhotoView; label: string; optional: boolean }[] = [
    { value: 'front', label: 'Front', optional: false },
    { value: 'side', label: 'Side', optional: true },
    { value: 'back', label: 'Back', optional: true },
  ]

  const MEASUREMENTS: { key: MeasureKey; label: string; metric: Metric }[] = [
    { key: 'bodyFat', label: 'Body fat', metric: 'body_fat' },
    { key: 'waist', label: 'Waist', metric: 'waist_circumference' },
    { key: 'neck', label: 'Neck', metric: 'neck_circumference' },
    { key: 'chest', label: 'Chest', metric: 'chest_circumference' },
    { key: 'hips', label: 'Hips', metric: 'hip_circumference' },
    { key: 'upperArm', label: 'Upper arm', metric: 'upper_arm_circumference' },
    { key: 'forearm', label: 'Forearm', metric: 'forearm_circumference' },
    { key: 'thigh', label: 'Thigh', metric: 'thigh_circumference' },
    { key: 'calf', label: 'Calf', metric: 'calf_circumference' },
  ]

  let step = $state<Step>('photos')
  let mode = $state<CheckinSource>('photos')
  let error = $state<string | null>(null)
  let busy = $state(false)
  let saving = $state(false)
  let readingPrior = $state<BodyCheckin | null>(null)

  let chosen = $state<Record<PhotoView, { file: File; url: string } | null>>({
    front: null,
    side: null,
    back: null,
  })
  let measurements = $state<Record<MeasureKey, string>>({
    bodyFat: '',
    waist: '',
    neck: '',
    chest: '',
    hips: '',
    upperArm: '',
    forearm: '',
    thigh: '',
    calf: '',
  })

  let summary = $state('')
  let problems = $state<string[]>([])
  let bodyFatPct = $state<number | null>(null)
  /** The body fat the review was filled with, and where that came from: what
   *  is saved while the number is left as it is. */
  let filled: { value: number | null; from: BodyFatFrom | null } = { value: null, from: null }
  let sizes = $state<Partial<Record<SizeGroup, number>>>({})
  let adjustOpen = $state(false)

  let fileInput = $state<HTMLInputElement | null>(null)
  let picking = $state<PhotoView>('front')
  const urls: Partial<Record<PhotoView, string>> = {}
  let uploaded: CheckinPhoto[] = []
  let run = 0

  const hasPhotos = $derived(VIEWS.some((view) => chosen[view.value] !== null))
  const lastSizes = $derived(health.latestCheckin?.sizes ?? {})
  const readingText = $derived(
    readingPrior
      ? `Comparing with your check-in from ${dayLabel(readingPrior)}…`
      : 'Reading your photos…',
  )

  /** The day a check-in was taken, where it was taken. */
  function localDayOf(checkin: BodyCheckin): string | null {
    const ms = Date.parse(checkin.at)
    if (!Number.isFinite(ms)) return null
    const offset = Number.isFinite(checkin.offsetMin) ? checkin.offsetMin : 0
    return new Date(ms + offset * 60_000).toISOString().slice(0, 10)
  }

  /** Where `checkin`'s body fat comes from once carried to another. */
  function carriedFrom(checkin: BodyCheckin): BodyFatFrom | null {
    if (checkin.bodyFatPct == null) return null
    if (checkin.bodyFatFrom?.type === 'carried') return checkin.bodyFatFrom
    const day = localDayOf(checkin)
    return day ? { type: 'carried', from: day } : null
  }

  function dayLabel(checkin: BodyCheckin): string {
    const localDay = localDayOf(checkin)
    if (!localDay) return 'your last check-in'
    return dateFormat({ day: 'numeric', month: 'long' }).format(new Date(`${localDay}T12:00:00`))
  }

  function latestWithPhotos(): BodyCheckin | null {
    let best: BodyCheckin | null = null
    let bestAt = -Infinity
    for (const checkin of health.bodyCheckins) {
      if (!(checkin.photos?.length ?? 0)) continue
      const at = Date.parse(checkin.at)
      if (!Number.isFinite(at)) continue
      if (!best || at >= bestAt) {
        best = checkin
        bestAt = at
      }
    }
    return best
  }

  // ── the photos ────────────────────────────────────────────────────────

  function revoke(view: PhotoView) {
    const old = urls[view]
    if (!old) return
    delete urls[view]
    URL.revokeObjectURL(old)
  }

  /** The photos sent for a read that failed no longer match the tiles once
   *  one changes: to the trash, so setting sizes by hand does not keep a
   *  photo taken away. */
  function dropUploaded() {
    if (uploaded.length === 0) return
    uploaded = []
    void health.cancelCheckin()
  }

  function setPhoto(view: PhotoView, file: File) {
    dropUploaded()
    revoke(view)
    const url = URL.createObjectURL(file)
    urls[view] = url
    chosen = { ...chosen, [view]: { file, url } }
  }

  function removePhoto(view: PhotoView) {
    dropUploaded()
    revoke(view)
    chosen = { ...chosen, [view]: null }
  }

  function openPicker(view: PhotoView) {
    picking = view
    fileInput?.click()
  }

  function onPick(e: Event & { currentTarget: EventTarget & HTMLInputElement }) {
    const file = e.currentTarget.files?.[0]
    e.currentTarget.value = ''
    if (file) setPhoto(picking, file)
  }

  function onDrop(e: DragEvent, view: PhotoView) {
    e.preventDefault()
    const file = e.dataTransfer?.files?.[0]
    if (!file) return
    if (file.type && !file.type.startsWith('image/')) return
    setPhoto(view, file)
  }

  // ── measurements and fields ───────────────────────────────────────────

  function buildReadings(): { key: MeasureKey; reading: ManualReading }[] {
    const when = new Date().toISOString()
    const out: { key: MeasureKey; reading: ManualReading }[] = []
    for (const item of MEASUREMENTS) {
      const value = typedNumber(measurements[item.key])
      if (value === null || value <= 0) continue
      out.push({
        key: item.key,
        reading: {
          metric: item.metric,
          at: when,
          value,
          unit: health.displayUnit(item.metric),
          second: null,
          tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
        },
      })
    }
    return out
  }

  function sizeValue(group: SizeGroup): number {
    const value = sizes[group]
    return value != null && Number.isFinite(value) ? clampTo(value, -1, 1) : 0
  }

  function sizeWord(value: number): string {
    if (value <= -0.6) return 'Much smaller'
    if (value < -0.15) return 'Smaller'
    if (value < 0.15) return 'Average'
    if (value < 0.6) return 'Larger'
    return 'Much larger'
  }

  /** Where a size sits along its slider, 0 (left) to 1 (right). */
  function along(value: number): number {
    return (clampTo(value, -1, 1) + 1) / 2
  }

  function tickAlong(group: SizeGroup): number | null {
    const value = lastSizes[group]
    return value == null || !Number.isFinite(value) ? null : along(value)
  }

  function setSize(group: SizeGroup, value: number) {
    if (!Number.isFinite(value)) return
    sizes = { ...sizes, [group]: clampTo(value, -1, 1) }
  }

  // ── reading and reviewing ─────────────────────────────────────────────

  function resetReview() {
    error = null
    summary = ''
    problems = []
    bodyFatPct = null
    filled = { value: null, from: null }
    sizes = {}
    adjustOpen = false
  }

  function applyEstimate(estimate: BodyEstimate) {
    error = null
    mode = 'photos'
    summary = estimate.summary ?? ''
    problems = estimate.problems ?? []
    bodyFatPct = estimate.bodyFatPct ?? null
    filled = { value: bodyFatPct, from: estimate.bodyFatFrom ?? null }
    sizes = { ...(estimate.sizes ?? {}) }
    adjustOpen = false
  }

  async function readPhotos() {
    if (busy || !hasPhotos) return
    const selected = VIEWS.flatMap((view) => {
      const slot = chosen[view.value]
      return slot ? [{ file: slot.file, view: view.value }] : []
    })
    if (selected.length === 0) return
    const token = ++run
    error = null
    busy = true
    try {
      const typed = buildReadings()
      if (typed.length > 0) {
        const { saved, error: failed } = await health.saveCheckinMeasurements(
          typed.map((t) => t.reading),
        )
        // Those saved are readings now: cleared, so reading again does not
        // save them twice; after a refusal the rest are left to put right.
        const cleared = { ...measurements }
        const done = failed ? typed.slice(0, saved).map((t) => t.key) : Object.keys(cleared)
        for (const key of done as MeasureKey[]) cleared[key] = ''
        measurements = cleared
        if (token !== run) return
        if (failed) {
          error = `Couldn’t save the measurements. ${failed}`
          return
        }
      }
      readingPrior = latestWithPhotos()
      step = 'reading'
      const result = await health.estimateCheckin(selected)
      if (token !== run) return
      if (result.cancelled) return
      uploaded = result.photos
      if (result.error || !result.estimate) {
        error =
          result.error ??
          'Jatayu couldn’t read the photos. Set the sizes yourself, or try other photos.'
        step = 'photos'
        return
      }
      applyEstimate(result.estimate)
      step = 'review'
    } finally {
      if (token === run) busy = false
    }
  }

  function backToPhotos() {
    if (saving) return
    run += 1
    busy = false
    void health.cancelCheckin()
    uploaded = []
    if (step === 'reading') resetReview()
    error = null
    step = 'photos'
  }

  function cancelReading() {
    run += 1
    busy = false
    void health.cancelCheckin()
    uploaded = []
    readingPrior = null
    error = null
    step = 'photos'
  }

  function startHand() {
    if (saving) return
    error = null
    mode = 'hand'
    const last = health.latestCheckin
    summary = ''
    problems = []
    bodyFatPct = last?.bodyFatPct ?? null
    filled = { value: bodyFatPct, from: last ? carriedFrom(last) : null }
    sizes = { ...(last?.sizes ?? {}) }
    adjustOpen = true
    step = 'review'
  }

  function close() {
    if (saving) return
    run += 1
    busy = false
    void health.cancelCheckin()
    uploaded = []
    health.checkinOpen = false
  }

  async function save() {
    if (saving) return
    saving = true
    error = null
    let saved: BodyCheckin | null = null
    try {
      const now = new Date()
      const stamp = now.toISOString()
      const sizesOut: Partial<Record<SizeGroup, number>> = {}
      for (const group of SIZE_GROUPS) {
        const value = sizes[group.value]
        if (value != null && Number.isFinite(value)) {
          sizesOut[group.value] = clampTo(value, -1, 1)
        }
      }
      const fat =
        bodyFatPct != null && Number.isFinite(bodyFatPct) ? clampTo(bodyFatPct, 2, 70) : null
      const checkin: BodyCheckin = {
        id: newId(),
        at: stamp,
        offsetMin: -now.getTimezoneOffset(),
        source: mode,
        photos: uploaded.length > 0 ? uploaded.map((p) => ({ ...p })) : [],
        bodyFatPct: fat,
        bodyFatFrom:
          fat === null ? null : bodyFatPct === filled.value ? filled.from : { type: 'typed' },
        sizes: sizesOut,
        summary: mode === 'photos' ? summary.trim() : '',
        note: '',
        createdAt: stamp,
        updatedAt: stamp,
      }
      saved = await health.saveCheckin(checkin)
    } finally {
      saving = false
    }
    if (saved) close()
    else error = 'Couldn’t save the check-in. Try again.'
  }

  onDestroy(() => {
    for (const view of VIEWS) revoke(view.value)
  })
</script>

<Sheet
  title="Body check-in"
  size="medium"
  onclose={close}
  onsubmit={() => {
    if (step === 'photos') void readPhotos()
    else if (step !== 'reading') void save()
  }}
>
  {#if step === 'photos'}
    <p class="tip">
      Same spot, same light, fitted clothes. One front photo is enough. Jatayu sends the photos to
      your AI provider to estimate body fat and sizes.
    </p>

    <div class="tiles">
      {#each VIEWS as view (view.value)}
        <div class="tile" class:front={view.value === 'front'} class:has={chosen[view.value]}>
          <button
            type="button"
            class="pick"
            aria-label={`${chosen[view.value] ? 'Replace' : 'Add'} ${view.label} photo`}
            onclick={() => openPicker(view.value)}
            ondragover={(e) => e.preventDefault()}
            ondrop={(e) => onDrop(e, view.value)}
          >
            {#if chosen[view.value]}
              <img src={chosen[view.value]!.url} alt="" />
              <span class="tile-name">{view.label}</span>
            {:else}
              <Icon name="image" size={view.value === 'front' ? 24 : 18} />
              <span class="tile-name">{view.label}</span>
              <small>{view.optional ? 'Optional' : 'Add a photo'}</small>
            {/if}
          </button>
          {#if chosen[view.value]}
            <IconButton
              icon="close"
              size="small"
              class="remove"
              label={`Remove ${view.label} photo`}
              onclick={() => removePhoto(view.value)}
            />
          {/if}
        </div>
      {/each}
    </div>
    <input
      class="file-input"
      type="file"
      accept="image/*"
      tabindex="-1"
      aria-hidden="true"
      bind:this={fileInput}
      onchange={onPick}
    />

    {#if error}
      <div class="problem">
        <p class="error" role="alert">{error}</p>
        <button type="button" class="btn btn-sm" onclick={startHand}>Enter it myself</button>
      </div>
    {/if}

    <details class="measurements">
      <summary>Add measurements</summary>
      <p class="measure-tip">Add any you know. They improve the estimate.</p>
      <div class="measure-grid">
        {#each MEASUREMENTS as item (item.key)}
          <label class="measure">
            <span>{item.label} ({health.displayUnit(item.metric)})</span>
            <input
              class="field measure-input"
              type="number"
              inputmode="decimal"
              step="any"
              min="0"
              placeholder="Optional"
              value={measurements[item.key]}
              oninput={(e) =>
                (measurements = { ...measurements, [item.key]: e.currentTarget.value })}
            />
          </label>
        {/each}
      </div>
    </details>

    <div class="alt">
      <button type="button" class="link" onclick={startHand}>Enter it myself</button>
    </div>
  {:else if step === 'reading'}
    <div class="reading" role="status" aria-live="polite">
      <span class="spinner" aria-hidden="true"></span>
      <p>{readingText}</p>
    </div>
  {:else}
    {#if summary}
      <p class="summary">{summary}</p>
    {/if}
    {#if problems.length > 0}
      <ul class="problems" aria-label="Notes about the photos">
        {#each problems as problem (problem)}
          <li>{problem}</li>
        {/each}
      </ul>
    {/if}

    <div class="fat">
      <div class="fat-head">
        <label class="field-label" for="hc-fat">Body fat</label>
        {#if mode === 'photos'}<span class="estimated">Estimated</span>{/if}
      </div>
      <div class="with-unit">
        <input
          id="hc-fat"
          class="field"
          type="number"
          inputmode="decimal"
          step="0.1"
          min="2"
          max="70"
          bind:value={bodyFatPct}
        />
        <span class="unit">%</span>
      </div>
    </div>

    <details class="adjust" bind:open={adjustOpen}>
      <summary>Adjust sizes</summary>
      <div class="sizes">
        {#each SIZE_GROUPS as group (group.value)}
          {@const value = sizeValue(group.value)}
          {@const tick = tickAlong(group.value)}
          <div class="size-row">
            <div class="size-head">
              <label for={`hc-size-${group.value}`}>{group.label}</label>
              <span class="word">{sizeWord(value)}</span>
            </div>
            <div class="slider-wrap" style="--at: {along(value)}">
              <span class="centre" aria-hidden="true"></span>
              {#if tick !== null}
                <span class="was" style="--was: {tick}" title="Last check-in"></span>
              {/if}
              <input
                id={`hc-size-${group.value}`}
                class="size-range"
                type="range"
                min="-1"
                max="1"
                step="0.05"
                {value}
                aria-valuetext={sizeWord(value)}
                oninput={(e) => setSize(group.value, e.currentTarget.valueAsNumber)}
              />
            </div>
          </div>
        {/each}
      </div>
    </details>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
  {/if}

  {#snippet footer()}
    {#if step === 'photos'}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={close}>Cancel</button>
      <button
        type="button"
        class="btn btn-primary"
        disabled={!hasPhotos || busy}
        onclick={() => void readPhotos()}
      >
        Read my photos
      </button>
    {:else if step === 'reading'}
      <span class="spacer"></span>
      <button type="button" class="btn" onclick={cancelReading}>Cancel</button>
    {:else}
      <button type="button" class="btn" onclick={backToPhotos}>Back</button>
      <span class="spacer"></span>
      <button type="button" class="btn btn-primary" disabled={saving} onclick={() => void save()}>
        {saving ? 'Saving…' : 'Save'}
      </button>
    {/if}
  {/snippet}
</Sheet>

<style>
  .tip {
    margin: 0 0 var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
    margin-bottom: var(--sp-3);
  }
  .tile {
    position: relative;
    min-width: 0;
    height: 104px;
  }
  .tile.front {
    grid-column: 1 / -1;
    height: 184px;
  }
  .pick {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-1);
    width: 100%;
    height: 100%;
    padding: var(--sp-2);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg-sunken);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    overflow: hidden;
  }
  .pick:hover,
  .pick:focus-visible {
    border-color: var(--accent);
    color: var(--fg);
  }
  .pick img {
    width: 100%;
    flex: 1;
    min-height: 0;
    object-fit: contain;
    background: var(--bg-sunken);
    border-radius: calc(var(--radius) - 2px);
    display: block;
  }
  .tile.has .pick {
    padding: 0;
    border-style: solid;
    gap: 0;
  }
  .tile-name {
    font-size: var(--text-xs);
  }
  .tile.has .tile-name {
    width: 100%;
    padding: 3px var(--sp-2);
    text-align: left;
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .pick small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  /* Over the photo, so it has a ground of its own to be seen against. */
  .tile :global(.icon-button.remove) {
    position: absolute;
    top: 6px;
    right: 6px;
    background: var(--float);
  }
  .file-input {
    display: none;
  }

  .problem {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-bottom: var(--sp-3);
  }
  .problem .error {
    flex: 1;
    min-width: 0;
    margin: 0;
  }
  .error {
    margin: 0 0 var(--sp-3);
  }

  details {
    margin-bottom: var(--sp-3);
  }
  summary {
    cursor: pointer;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    padding: 4px 0;
  }
  .measure-tip {
    margin: var(--sp-1) 0 var(--sp-2);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
  .measure-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2) var(--sp-3);
    margin-top: var(--sp-2);
  }
  .measure {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .measure-input {
    height: 34px;
    font-size: var(--text-sm);
  }
  .alt {
    margin-bottom: var(--sp-1);
  }
  .link {
    padding: 0;
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .link:hover {
    text-decoration: underline;
  }

  .reading {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-4) 0;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .reading p {
    margin: 0;
  }

  .summary {
    margin: 0 0 var(--sp-3);
    font-size: var(--text-base);
    line-height: var(--leading-normal);
  }
  .problems {
    margin: 0 0 var(--sp-3);
    padding: 0 0 0 1.1em;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  .fat {
    margin-bottom: var(--sp-3);
  }
  .fat-head {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    margin-bottom: var(--sp-1);
  }
  .fat-head .field-label {
    margin: 0;
  }
  .estimated {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .with-unit {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .unit {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  .adjust {
    margin-bottom: var(--sp-3);
  }
  .sizes {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-top: var(--sp-2);
  }
  .size-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .size-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  .size-head label {
    color: var(--fg-muted);
    font-weight: 500;
  }
  .word {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  /* A size runs from -1 to 1 about Average in the middle, so the fill grows
     from the centre to the thumb, and the last check-in is a hollow ring. */
  .slider-wrap {
    --thumb: 16px;
    position: relative;
    display: flex;
    align-items: center;
    height: 24px;
  }
  .centre,
  .was {
    position: absolute;
    top: 50%;
    pointer-events: none;
    transform: translate(-50%, -50%);
  }
  .centre {
    left: 50%;
    width: 2px;
    height: 12px;
    border-radius: 1px;
    background: var(--border-strong);
  }
  .was {
    left: calc(var(--thumb) / 2 + (100% - var(--thumb)) * var(--was));
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--fg-muted);
    z-index: 3;
  }
  .size-range {
    --from: calc(var(--thumb) / 2 + (100% - var(--thumb)) * min(var(--at), 0.5));
    --to: calc(var(--thumb) / 2 + (100% - var(--thumb)) * max(var(--at), 0.5));
    position: relative;
    z-index: 2;
    width: 100%;
    height: 24px;
    margin: 0;
    padding: 0;
    border: none;
    background: transparent;
    appearance: none;
    cursor: pointer;
  }
  .size-range:focus {
    box-shadow: none;
  }
  .size-range:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: var(--radius-sm, 4px);
  }
  .size-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background:
      linear-gradient(
        to right,
        transparent var(--from),
        var(--accent) var(--from) var(--to),
        transparent var(--to)
      ),
      var(--border);
  }
  .size-range::-moz-range-track {
    height: 4px;
    border-radius: 2px;
    background:
      linear-gradient(
        to right,
        transparent var(--from),
        var(--accent) var(--from) var(--to),
        transparent var(--to)
      ),
      var(--border);
  }
  .size-range::-webkit-slider-thumb {
    appearance: none;
    width: var(--thumb);
    height: var(--thumb);
    margin-top: calc((4px - var(--thumb)) / 2);
    border-radius: 50%;
    border: 2px solid var(--card);
    background: var(--accent);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
  }
  .size-range::-moz-range-thumb {
    width: var(--thumb);
    height: var(--thumb);
    border-radius: 50%;
    border: 2px solid var(--card);
    background: var(--accent);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
  }
</style>
