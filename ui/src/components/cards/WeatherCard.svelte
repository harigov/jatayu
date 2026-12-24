<script lang="ts">
  // The weather where you live: what it is now, the next days, and the air.

  import { overview } from '../../lib/overview/overview.svelte'
  import { startOfDay } from '../../lib/time'
  import { aqiTier, weatherIcon } from '../../lib/boards/dashboard'
  import type { Widget } from '../../lib/boards/dashboard'
  import { panels } from '../../lib/ui/panels.svelte'
  import type { WeatherDay, WeatherReport } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  const { widget }: { widget: Widget } = $props()

  const degrees = (t: number | null | undefined) => (t != null ? `${Math.round(t)}°` : '—')

  /** What the big figure does not say, each with its name. The gusts and the
   *  scale's own word are the second line. */
  function factsOf(w: WeatherReport) {
    const cur = w.current
    const air = w.airQuality?.current
    const facts: { name: string; value: string; note?: string; dot?: string }[] = []
    if (cur?.feelsLike != null) facts.push({ name: 'Feels like', value: degrees(cur.feelsLike) })
    if (cur?.humidity != null) facts.push({ name: 'Humidity', value: `${cur.humidity}%` })
    if (cur?.windSpeed != null) {
      const from = cur.windDirectionCompass ? ` ${cur.windDirectionCompass}` : ''
      facts.push({
        name: 'Wind',
        value: `${Math.round(cur.windSpeed)} ${w.units.wind}${from}`,
        ...(cur.windGusts != null && { note: `gusts ${Math.round(cur.windGusts)}` }),
      })
    }
    if (air?.aqi != null) {
      const tier = aqiTier(air.scale, air.category)
      facts.push({
        name: 'Air quality',
        value: `${air.aqi}`,
        note: air.category ?? 'Unknown',
        dot: tier ? `var(--aqi-${tier})` : 'var(--fg-faint)',
      })
    }
    return facts
  }

  /**
   * Each day's low to high as a stretch of the scale all of them share, so a
   * warm day stands to the right of a cold one. `at` and `size` are shares of
   * that scale; `tint` puts the same colour at the same temperature in every
   * row, by laying one gradient under the whole scale.
   */
  function spans(days: WeatherDay[]) {
    const known = days.filter((d) => d.low != null && d.high != null)
    const from = Math.min(...known.map((d) => d.low!))
    const to = Math.max(...known.map((d) => d.high!))
    const scale = Math.max(1, to - from)
    return days.map((day) => {
      if (day.low == null || day.high == null) return { day, style: null }
      const size = Math.max(0.06, (day.high - day.low) / scale)
      const at = Math.min(1 - size, (day.low - from) / scale)
      const shift = size < 1 ? at / (1 - size) : 0
      return {
        day,
        style: `left: ${at * 100}%; width: ${size * 100}%; background-size: ${100 / size}% 100%; background-position: ${shift * 100}% 0`,
      }
    })
  }

  /** The services send it in lower case, to sit in a sentence. */
  const sentence = (words: string) => words.charAt(0).toLocaleUpperCase() + words.slice(1)

  /** "Today", which the forecast starts at, then the weekday. */
  const dayName = (day: WeatherDay, i: number) =>
    i === 0 ? 'Today' : startOfDay(day.date).toLocaleDateString(undefined, { weekday: 'short' })

  function dayTitle(day: WeatherDay, i: number): string {
    let line = `${dayName(day, i)}: ${day.condition}, high ${degrees(day.high)}, low ${degrees(day.low)}`
    if (day.precipitationChance != null) line += `, ${day.precipitationChance}% chance of rain`
    return line
  }
</script>

<!-- ── Weather ──────────────────────────────────────────────────── -->
{#if overview.weatherNoLocation}
  <p class="dim">Add where you live in Settings to see the weather here.</p>
  <button class="btn btn-outline btn-sm action" onclick={() => panels.openSettings('profile')}>
    Set your location
  </button>
{:else if overview.weather}
  {@const w = overview.weather}
  {@const cur = w.current}
  {@const today = w.days[0] ?? null}
  {@const unit = w.units.temperature.replace('°', '')}
  <div class="weather {widget.size}">
    <div class="now">
      <div class="lead">
        <p class="place">{w.place}</p>
        <p class="viz-hero temp">
          {degrees(cur?.temperature)}{#if cur?.temperature != null}<span class="unit">{unit}</span
            >{/if}
        </p>
        <p class="condition">{sentence(cur?.condition || 'Unknown')}</p>
        {#if widget.size === 'small' && today}
          <p class="dim">High {degrees(today.high)}, low {degrees(today.low)}</p>
        {/if}
      </div>
      <span class="picture" aria-hidden="true">
        <Icon name={cur ? weatherIcon(cur.condition) : 'cloud'} size={52} weight={1.3} />
      </span>
    </div>

    {#if widget.size !== 'small'}
      {#if w.days.length > 0}
        <ul class="days" aria-label="The next days">
          {#each spans(w.days) as { day, style }, i (day.date)}
            <li title={dayTitle(day, i)}>
              <span class="name">{dayName(day, i)}</span>
              <span class="sky" aria-hidden="true">
                <Icon name={weatherIcon(day.condition)} size={18} />
              </span>
              <span class="rain">
                {#if (day.precipitationChance ?? 0) >= 20}{day.precipitationChance}% rain{/if}
              </span>
              <span class="low">{degrees(day.low)}</span>
              <span class="viz-track range" aria-hidden="true">
                {#if style}<span class="viz-warmth" {style}></span>{/if}
              </span>
              <span class="high">{degrees(day.high)}</span>
            </li>
          {/each}
        </ul>
      {/if}

      <dl class="facts">
        {#each factsOf(w) as fact (fact.name)}
          <div>
            <dt>{fact.name}</dt>
            <dd>{fact.value}</dd>
            {#if fact.note}
              <dd class="note">
                {#if fact.dot}<span class="dot" style="background: {fact.dot}"></span>{/if}
                {fact.note}
              </dd>
            {/if}
          </div>
        {/each}
      </dl>
    {/if}
  </div>
{:else if overview.weatherError}
  <p class="dim">Could not load the weather. {overview.weatherError}</p>
{:else}
  <Loading label="Loading the weather…" />
{/if}

<style>
  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .weather {
    display: grid;
    gap: var(--sp-5);
  }
  /* The whole width of the page: now on the left, the days beside it, and
     the facts under both. */
  .weather.large {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 19rem), 1fr));
    column-gap: var(--sp-10);
    align-items: center;
  }
  .large .facts {
    grid-column: 1 / -1;
  }

  .now {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  .lead {
    min-width: 0;
  }
  .lead p {
    margin: 0;
  }
  .place {
    overflow: hidden;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .temp {
    display: flex;
    align-items: flex-start;
    padding: var(--sp-1) 0;
  }
  .unit {
    margin-top: 0.2em;
    color: var(--fg-subtle);
    font-size: var(--text-lg);
    letter-spacing: 0;
  }
  .condition {
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 500;
  }
  .picture {
    flex: none;
    color: var(--fg);
  }

  .days {
    display: grid;
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .days li {
    display: grid;
    grid-template-columns: 3rem 18px 4.2rem 2rem minmax(2.5rem, 1fr) 2rem;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .name {
    color: var(--fg);
    font-weight: 500;
  }
  .sky {
    display: flex;
    color: var(--fg-muted);
  }
  .rain {
    color: var(--fg-subtle);
    white-space: nowrap;
  }
  .low {
    color: var(--fg-subtle);
    text-align: right;
  }
  .high {
    color: var(--fg);
    font-weight: 500;
  }
  .range {
    position: relative;
    height: 6px;
    border-radius: 3px;
  }
  .range span {
    position: absolute;
    inset-block: 0;
    border-radius: 3px;
  }

  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(6.5rem, 1fr));
    gap: var(--sp-3) var(--sp-4);
    margin: 0;
    padding-top: var(--sp-4);
    border-top: 1px solid var(--border);
  }
  .facts dt {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .facts dd {
    margin: 2px 0 0;
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .facts dd.note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 400;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
</style>
