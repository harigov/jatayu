<script lang="ts">
  // Saying what was eaten: one box, for words, a photo or both.
  //
  // Before anything is typed it offers what is usual at this time of day; while
  // typing, their own meals and foods come first, then asking Jatayu, then the
  // food tables. Enter takes the lit row, and rows that arrive late go at the
  // end, so none moves from under an Enter. With a photo, Enter estimates it
  // unless a row was chosen with the arrows. Brought back over the list
  // (`draft.adding`), it adds to the list instead.

  import { agent } from '../../lib/assistant/agent.svelte'
  import { health } from '../../lib/health/health.svelte'
  import { sumNutrients } from '../../lib/health/health'
  import type { MealDraft } from '../../lib/health/meal-draft.svelte'
  import { ownMatches, usualFoods, usualMeals } from '../../lib/health/meals'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import type { Food, FoodHit, Meal } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import { panels } from '../../lib/ui/panels.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Loading from '../ui/Loading.svelte'
  import MealBarcode from './MealBarcode.svelte'
  import MealMakeFood from './MealMakeFood.svelte'
  import MealPicture from './MealPicture.svelte'

  interface Props {
    draft: MealDraft
    onsave: () => void
    /** A usual meal was logged: there is nothing left to do here. */
    onlogged: () => void
  }

  const { draft, onsave, onlogged }: Props = $props()

  const uid = $props.id()
  const ORIGINS: Record<string, string> = {
    mine: 'Yours',
    usda: 'USDA',
    openFoodFacts: 'Open Food Facts',
  }

  /** What is typed to add to a list, apart from what the meal was said to be. */
  let extra = $state('')
  const text = $derived(draft.adding ? extra : draft.words)
  const typed = $derived(text.trim())
  const looking = $derived(draft.stage === 'looking')
  /** A picture is enough to estimate from. Foods are still found beside it, for
   *  somebody with nobody to ask. */
  const pictured = $derived(!draft.adding && !!draft.picture)
  /** Enter estimates the photo, so no row is lit until the arrows choose one. */
  const estimates = $derived(pictured && draft.canEstimate)

  // ── what is offered ──────────────────────────────────────────────────

  // Logging one again writes a new meal over this one, so only a new one with no
  // photo to lose is offered that. Added to a list, any but this one will do.
  const meals = $derived(
    draft.adding || (!draft.stored && !pictured)
      ? usualMeals(
          health.recentMeals.filter((m) => m.id !== draft.base.id),
          draft.slot,
          Infinity,
        )
      : [],
  )
  const usual = $derived(meals.slice(0, 5))
  const foods = $derived(usualFoods(health.foods))

  type Row =
    | { kind: 'meal'; key: string; meal: Meal }
    | { kind: 'food'; key: string; food: Food }
    | { kind: 'say'; key: string }
    | { kind: 'hit'; key: string; hit: FoodHit }

  let hits = $state.raw<FoodHit[]>([])
  let searching = $state(false)
  let ticket = 0

  const rows = $derived.by((): Row[] => {
    if (!typed || looking) return []
    const mine = ownMatches(meals, typed, 3)
    const own = ownMatches(health.foods, typed)
    const shown = new Set(own.map((f) => f.id))
    const out: Row[] = [
      ...mine.map((meal): Row => ({ kind: 'meal', key: `m${meal.id}`, meal })),
      ...own.map((food): Row => ({ kind: 'food', key: `f${food.id}`, food })),
    ]
    // Without AI there is nothing to add the words to a list with, and beside a
    // photo "Estimate the foods" is this row.
    if (!pictured && (draft.canEstimate || !draft.adding)) out.push({ kind: 'say', key: 'say' })
    hits.forEach((hit, i) => {
      if (!shown.has(hit.food.id)) out.push({ kind: 'hit', key: `h${i}${hit.food.id}`, hit })
    })
    return out
  })

  /** The row the arrows chose, if they have. */
  let chosen = $state<number | null>(null)
  /** The row Enter takes, or -1 where it estimates instead. */
  const at = $derived(chosen ?? (estimates ? -1 : 0))

  // Debounced: a search goes out when the person pauses, and only the last
  // one to be asked is allowed to land.
  $effect(() => {
    const q = looking ? '' : typed
    hits = []
    searching = q.length >= 2
    if (q.length < 2) return
    const mine = ++ticket
    const timer = setTimeout(() => {
      void health.searchFoods(q).then((found) => {
        if (mine !== ticket) return
        hits = found
        searching = false
      })
    }, 350)
    return () => {
      clearTimeout(timer)
      ticket++
    }
  })

  function write(value: string) {
    chosen = null
    draft.problem = ''
    if (draft.adding) extra = value
    else draft.words = value
  }

  // ── taking one ───────────────────────────────────────────────────────

  let picking = $state(false)

  /** Put a food on the list, keeping it first if it came from outside. */
  async function pick(food: Food) {
    if (picking) return
    let kept: Food | null = health.foods.find((f) => f.id === food.id) ?? null
    if (!kept) {
      picking = true
      try {
        kept = await health.saveFood($state.snapshot(food))
      } finally {
        picking = false
      }
    }
    if (!kept) {
      draft.problem = 'Couldn’t add that food. Try again.'
      return
    }
    add(kept)
  }

  function add(food: Food) {
    // What was typed to find it is not what the meal was.
    if (!draft.adding && !draft.stored) draft.words = ''
    form = null
    extra = ''
    draft.addFood(food)
  }

  /** A meal had before: logged as it was, or its foods added to the list. */
  async function again(meal: Meal) {
    if (draft.adding) {
      form = null
      extra = ''
      draft.addMeal(meal)
    } else if (await draft.logAgain(meal)) onlogged()
  }

  function say() {
    if (!draft.canEstimate) onsave()
    else if (!draft.adding) void draft.look()
    else {
      const words = typed
      void draft.lookAlso(words).then((added) => {
        if (added) extra = ''
      })
    }
  }

  function take(row: Row) {
    if (row.kind === 'meal') void again(row.meal)
    else if (row.kind === 'food') void pick(row.food)
    else if (row.kind === 'hit') void pick(row.hit.food)
    else say()
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || looking || draft.revising) return
    if (e.key === 'Enter' && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault()
      const row = rows[at] ?? (estimates ? undefined : rows[0])
      if (row) take(row)
      else if (estimates) void draft.look()
      else if (pictured) onsave()
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && rows.length > 0) {
      e.preventDefault()
      const by = e.key === 'ArrowDown' ? 1 : -1
      const from = at < 0 && by < 0 ? 0 : at
      chosen = (from + by + rows.length) % rows.length
      document.getElementById(`${uid}-${chosen}`)?.scrollIntoView({ block: 'nearest' })
    }
  }

  // ── a photo, a barcode, a food of one's own ──────────────────────────

  // Typed by what is called on it: `ReturnType<typeof Component>` reads as
  // `any` to the linter.
  let photos = $state<{ pick: (from: 'camera' | 'library') => void }>()

  let form = $state<'barcode' | 'make' | null>(null)

  closesOnBack(
    () => phone.on && form !== null,
    () => (form = null),
  )

  // ── where it goes ────────────────────────────────────────────────────

  const unset = $derived(agent.supported && !!agent.settings && !draft.canEstimate)

  function setUp() {
    onlogged()
    panels.openSettings('models')
  }

  const energy = (meal: Meal) =>
    health.display('dietary_energy', sumNutrients(meal.items.map((i) => i.nutrients)).kcal)

  /** "1 slice, 250 kcal", or what 100 g holds where it has no serving. */
  function portion(food: Food): string {
    const serving = food.servings[0]
    const grams = serving?.grams ?? 100
    const kcal = health.display('dietary_energy', (food.per100g.kcal * grams) / 100)
    return `${serving?.name ?? '100 g'}, ${kcal}`
  }

  function star(food: Food) {
    void health.saveFood({ ...$state.snapshot(food), favorite: !food.favorite })
  }
</script>

<div class="ask">
  {#if !draft.adding && phone.on && !looking}
    <div class="photos">
      <button type="button" class="btn btn-outline" onclick={() => photos?.pick('camera')}>
        <Icon name="scan" size={15} /> Take a photo
      </button>
      <button type="button" class="btn btn-outline" onclick={() => photos?.pick('library')}>
        <Icon name="image" size={15} /> Choose a photo
      </button>
    </div>
  {/if}

  <label class="field-label" for="{uid}-box">
    {draft.adding ? 'What else did you eat?' : 'What did you eat?'}
  </label>
  <textarea
    id="{uid}-box"
    class="field"
    rows="1"
    value={text}
    readonly={looking}
    aria-controls={rows.length > 0 ? `${uid}-rows` : undefined}
    aria-activedescendant={rows.length > 0 && at >= 0 ? `${uid}-${at}` : undefined}
    autocomplete="off"
    oninput={(e) => write(e.currentTarget.value)}
    {onkeydown}
    use:focusOnMount={!phone.on}
  ></textarea>

  {#if draft.problem}<p class="error" role="alert">{draft.problem}</p>{/if}

  {#if !draft.adding}
    <MealPicture bind:this={photos} {draft} fixed={looking} />
    {#if !phone.on && !looking}
      <div class="attach">
        <button
          type="button"
          class="btn btn-outline btn-sm"
          onclick={() => photos?.pick('library')}
        >
          <Icon name="image" size={14} />
          {pictured ? 'Choose another photo' : 'Add a photo'}
        </button>
        <span class="quiet">You can also paste or drop a picture.</span>
      </div>
    {/if}
  {/if}

  {#if looking}
    <Loading label={draft.picture ? 'Looking at your meal…' : 'Estimating…'} />
  {:else if draft.revising}
    <Loading label="Estimating…" />
  {:else}
    {#if estimates}
      <button type="button" class="btn btn-primary estimate" onclick={() => void draft.look()}>
        Estimate the foods
      </button>
    {/if}
    {#if typed}
      <div id="{uid}-rows" class="rows" role="listbox" aria-label="What to add">
        {#each rows as row, i (row.key)}
          <button
            type="button"
            id="{uid}-{i}"
            class={['row', { on: i === at }]}
            role="option"
            aria-selected={i === at}
            tabindex="-1"
            disabled={picking || draft.saving}
            onmousedown={(e) => e.preventDefault()}
            onclick={() => take(row)}
          >
            {#if row.kind === 'meal'}
              <span class="name">{row.meal.name}</span>
              <span class="sub">
                {draft.adding ? 'Add its foods' : 'Log again'}, {energy(row.meal)}
              </span>
            {:else if row.kind === 'food'}
              <span class="name">{row.food.name}</span>
              <span class="sub">{portion(row.food)}</span>
            {:else if row.kind === 'hit'}
              <span class="name">
                {row.hit.food.name}{row.hit.food.brand ? ` (${row.hit.food.brand})` : ''}
              </span>
              <span class="sub">
                {ORIGINS[row.hit.origin] ?? row.hit.origin} · Per 100 g: {health.display(
                  'dietary_energy',
                  row.hit.food.per100g.kcal,
                )}
              </span>
            {:else if draft.canEstimate}
              <span class="name">Add “{typed}”</span>
              <span class="sub">Jatayu estimates the foods and calories</span>
            {:else}
              <span class="name">Save “{typed}”</span>
              <span class="sub">Add the foods and calories later</span>
            {/if}
          </button>
        {/each}
      </div>
      {#if searching}<Loading label="Searching foods…" />{/if}
    {:else if !pictured}
      {#if usual.length > 0 || foods.length > 0}
        <h3 class="eyebrow">Usual and recent</h3>
        <ul class="rows">
          {#each usual as meal (meal.id)}
            <li>
              <button
                type="button"
                class="row"
                aria-label={draft.adding
                  ? `Add the foods of ${meal.name}`
                  : `Log ${meal.name} again`}
                disabled={draft.saving}
                onclick={() => void again(meal)}
              >
                <span class="name">{meal.name}</span>
                <span class="sub">
                  {energy(meal)} · {meal.items.map((i) => i.name).join(', ')}
                </span>
              </button>
            </li>
          {/each}
          {#each foods as food (food.id)}
            <li class="food">
              <button type="button" class="row" disabled={picking} onclick={() => void pick(food)}>
                <span class="name">{food.name}</span>
                <span class="sub">{portion(food)}</span>
              </button>
              <IconButton
                icon="star"
                size="small"
                filled={food.favorite}
                on={food.favorite}
                label={food.favorite ? `Unstar ${food.name}` : `Star ${food.name}`}
                onclick={() => star(food)}
              />
            </li>
          {/each}
        </ul>
      {:else}
        <p class="quiet">Meals and foods you have often will appear here.</p>
      {/if}
    {/if}
  {/if}

  {#if !looking}
    <div class="where">
      {#if unset}
        <p class="quiet">Set up AI in Settings and Jatayu can estimate this for you.</p>
        <!-- Not once something is said: leaving would lose it. -->
        {#if !draft.said && draft.lines.length === 0}
          <button type="button" class="btn btn-outline btn-sm" onclick={setUp}>Open Settings</button
          >
        {/if}
      {/if}
      <p class="quiet">
        {draft.canEstimate ? draft.sends : ''} Food searches go to USDA and Open Food Facts.
      </p>
    </div>

    {#if form === 'barcode'}
      <MealBarcode onpick={(food: Food) => void pick(food)} onclose={() => (form = null)} />
    {:else if form === 'make'}
      <MealMakeFood onpick={add} onclose={() => (form = null)} />
    {:else}
      <div class="attach">
        <button type="button" class="btn btn-sm" onclick={() => (form = 'barcode')}>
          <Icon name="scan" size={14} /> Look up a barcode
        </button>
        <button type="button" class="btn btn-sm" onclick={() => (form = 'make')}>
          <Icon name="plus" size={14} /> Make a food
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .ask {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .field-label {
    margin: 0 0 calc(-1 * var(--sp-2));
  }
  textarea {
    flex: none;
    max-height: 30dvh;
  }
  .error,
  .quiet {
    margin: 0;
  }
  .quiet {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
    color: var(--fg-subtle);
  }
  .photos {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .attach {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .estimate {
    align-self: flex-start;
  }
  h3 {
    margin: 0 0 calc(-1 * var(--sp-2));
  }
  .rows {
    display: flex;
    flex-direction: column;
    margin: 0 calc(-1 * var(--sp-2));
    padding: 0;
    list-style: none;
  }
  .food {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .row {
    flex: 1;
    width: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--sp-2);
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.on {
    background: var(--bg-selected);
  }
  .name {
    max-width: 100%;
    overflow-wrap: anywhere;
    font-weight: 500;
  }
  .sub {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .where {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
  }
  :global([data-phone]) .row,
  :global([data-phone]) .ask .btn {
    min-height: 44px;
  }
</style>
