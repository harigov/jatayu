import type { ItemId, NoteId } from './ids'
import type { SearchSource } from './library'

// ── Clipping from the browser ────────────────────────────────────────────
// Mirrors `jatayu_service::domains::clip`. See docs/plans/browser-extension.md.

/** What `clip_link` answers. */
export interface ClippedLink {
  itemId: ItemId
  /** The address was already on the Articles shelf; nothing was added. */
  existed: boolean
}

/** What `clip_page` answers. */
export interface ClippedPage {
  noteId: NoteId
  title: string
}

/** The web page a question in the browser's side panel is about. Mirrors
 *  `jatayu_service::agent::PageContext`. */
export interface PageContext {
  url: string
  title: string
  text: string
  selection: string
}

// ── A page read in the person's own browser ──────────────────────────────
// Mirrors `jatayu_service::browser::own`. See docs/plans/pages-that-refuse.md.

/** What `wanted_page` answers: a page the browser is asked to read. */
export interface WantedPage {
  /** What the answer is given under. */
  id: string
  url: string
}

/** The page as the browser read it, for `answer_page`. */
export interface OwnBrowserPage {
  url: string
  title: string
  page: string
  truncated: boolean
}

// ── Web search ───────────────────────────────────────────────────────────
//
// A facility rather than a feature of the library: `lib/library/websearch.ts` is the
// class any component can reach for. Mirrors `jatayu-core`'s `websearch`.

export interface SearchRequest {
  query: string
  source: SearchSource
  /** The `Kind.slug` this is for, when there is one. */
  hint: string
  limit: number
}

/** One answer, from any source, in one shape. Everything is optional. */
export interface SearchResult {
  title: string
  subtitle: string
  creator: string
  summary: string
  year?: number | null
  url: string
  imageUrl: string
  /** Their score, normalised to 0–100. */
  rating?: number | null
  ratingCount?: number | null
  /**
   * Whose score that is, when it is not the source that answered.
   *
   * Steam quotes Metacritic's number, and a score without the name of
   * whoever gave it is a score credited to the wrong people. Absent means
   * the obvious thing: the source that answered is the source of the score.
   */
  ratingSource?: string
  /** Where they published it, when that is not `url`. */
  ratingUrl?: string
  /** Already keyed to match the field keys the seeded shelves use. */
  facts: Record<string, string>
  source: string
}

/** A source, for the picker. */
export interface SourceInfo {
  id: SearchSource
  label: string
  hasImages: boolean
}

/**
 * One picture an image search found. Mirrors
 * `jatayu_core::websearch::images::ImageResult`.
 *
 * Addresses only: nothing here is fetched until it is shown through
 * `api.imagePreview` or chosen through `api.fetchImage`.
 */
export interface ImageResult {
  title: string
  /** The picture itself, full size -- what a cover is made from. */
  imageUrl: string
  /** A small copy for a grid, hosted by the search rather than the page. */
  thumbnailUrl: string
  /** The page the picture is on. */
  pageUrl: string
  width?: number | null
  height?: number | null
  /** The page's site, without its `www.`. */
  site: string
  /** Which search found it: `bing` or `commons`. */
  source: string
}

// ── Weather ──────────────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::weather` and `jatayu_core::air_quality`. Read by
// both the `weather` command (the Overview's Weather widget) and, loosely --
// it is never typed on that side -- the assistant's own `get_weather` tool,
// which answers with the same JSON.

export interface WeatherUnitLabels {
  temperature: string
  wind: string
  precipitation: string
}

/** Conditions right now. Every number is `null` rather than missing when a
 *  station has stopped reporting it -- see `weather::Current`'s own doc. */
export interface WeatherCurrent {
  /** Local time, `2026-10-04T10:15`. */
  time: string
  temperature: number | null
  feelsLike: number | null
  /** Percent. */
  humidity: number | null
  precipitation: number | null
  windSpeed: number | null
  /** Degrees, 0 to 360: the direction the wind is blowing *from*. */
  windDirection: number | null
  windDirectionCompass: string | null
  windGusts: number | null
  condition: string
}

/** One day of the forecast. */
export interface WeatherDay {
  /** `2026-10-04`. */
  date: string
  condition: string
  high: number | null
  low: number | null
  /** Percent: the day's highest hourly chance. */
  precipitationChance: number | null
  /** The day's total. */
  precipitation: number | null
  windMax: number | null
  windGustsMax: number | null
  windDirectionDominant: number | null
  windDirectionDominantCompass: string | null
  sunrise: string | null
  sunset: string | null
}

export type AqiScale = 'us' | 'european'

/** Air quality right now. Best-effort throughout -- see
 *  `AirQualityReport`'s own doc on why a whole report can be absent. */
export interface AirQualityCurrent {
  time: string
  usAqi: number | null
  europeanAqi: number | null
  /** Which of the two numbers above `aqi` repeats, and `category` is in
   *  words for -- see `AqiScale::customary_in`. */
  scale: AqiScale
  aqi: number | null
  /** "Good", "Moderate", "Unhealthy for sensitive groups", … */
  category: string | null
  pm25: number | null
  pm10: number | null
  ozone: number | null
  nitrogenDioxide: number | null
}

/** One day's worst hourly reading, in `AirQualityCurrent.scale`'s units. */
export interface AirQualityDay {
  date: string
  maxAqi: number | null
}

/**
 * What's in the air beside the weather -- `WeatherReport.airQuality` is
 * `null` when this second, smaller request failed on its own; the rest of
 * the forecast is still returned. See `jatayu_core::air_quality`'s "A
 * third request, allowed to fail on its own".
 */
export interface AirQualityReport {
  current: AirQualityCurrent | null
  /** Today first, aligned by date with `WeatherReport.days`. Can be shorter
   *  than that list, or empty. */
  daily: AirQualityDay[]
}

/** What the `weather` command, and the assistant's `get_weather` tool,
 *  answer with. */
export interface WeatherReport {
  /** "Lisbon, Portugal". */
  place: string
  latitude: number
  longitude: number
  /** The place's own zone, which every time above is in. */
  timezone: string
  units: WeatherUnitLabels
  /** `null` only if the forecast came back without it. */
  current: WeatherCurrent | null
  /** Today first. */
  days: WeatherDay[]
  airQuality: AirQualityReport | null
}
