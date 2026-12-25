// What the outside world is asked for: web and picture search, and the
// weather, with the profile that says where.

import type {
  AirQualityCurrent,
  AirQualityDay,
  AirQualityReport,
  AqiScale,
  SearchEngine,
  SearchRequest,
  ImageResult,
  LinkCard,
  Profile,
  WeatherCurrent,
  WeatherDay,
  WeatherReport,
  WebSearchInfo,
} from '../types'
import { VaultError } from '../types'
import { addDays, isoDate } from '../time'
import { videoAt, watchUrl } from '../video/youtube'
import { str, fakeResults, sleep } from './mock-db'
import { mockVideos } from './mock-links'
import { mockFreshVault } from './mock-setup'

/** Which engine the web is searched with, and the keys, for this visit. */
let searchEngine: SearchEngine = 'duckduckgo'
let searchKeys = { brave: '', exa: '' }

/** What `args` would leave the two above as: `WebSearchSetup::changed`. */
function searchWith(args: Record<string, unknown>) {
  const keys = { ...searchKeys }
  if (args.braveKey != null) keys.brave = str(args.braveKey).trim()
  if (args.exaKey != null) keys.exa = str(args.exaKey).trim()
  let engine = (args.engine ?? searchEngine) as SearchEngine
  if (engine !== 'duckduckgo' && !keys[engine]) {
    if (args.engine != null) throw new VaultError('invalid', 'That engine needs a key first')
    engine = 'duckduckgo'
  }
  return { engine, keys }
}

function webSearchInfo(): WebSearchInfo {
  const hint = (key: string) => (key.length > 8 ? key.slice(-4) : '')
  return {
    engine: searchEngine,
    braveKeySet: searchKeys.brave !== '',
    braveKeyHint: hint(searchKeys.brave),
    exaKeySet: searchKeys.exa !== '',
    exaKeyHint: hint(searchKeys.exa),
  }
}

/**
 * What `image_search` finds in the mock: addresses on hosts that do not
 * exist, which is fine, because nothing here fetches them -- `image_preview`
 * draws a tile for any address, and `fetch_image` answers with a seeded
 * jacket. The fourth's preview is refused on purpose; see `image_preview`.
 */
function fakeImages(query: string, limit: number): ImageResult[] {
  const q = query.trim()
  if (!q) return []
  const slug = encodeURIComponent(q.toLowerCase().replace(/\s+/g, '-'))
  const sites = [
    'openlibrary.org',
    'penguin.co.uk',
    'commons.wikimedia.org',
    'goodreads.com',
    'bookshop.org',
    'commons.wikimedia.org',
    'waterstones.com',
    'example.org',
  ]
  return sites.slice(0, Math.max(0, Math.min(limit, sites.length))).map((site, i) => {
    const commons = site === 'commons.wikimedia.org'
    return {
      title: commons ? `${q} (${2010 + i})` : `${q} \u2014 ${site}`,
      imageUrl: `https://${site}/images/${slug}/${i}.jpg`,
      thumbnailUrl: commons
        ? `https://thumb.wikimedia.org/${slug}/330px-${i}.jpg`
        : `https://th.bing.example/${i === 3 ? 'refused/' : ''}${slug}/${i}`,
      pageUrl: `https://${site}/${slug}`,
      width: 600 + i * 40,
      height: 900 + i * 20,
      site,
      source: commons ? 'commons' : 'bing',
    }
  })
}

/** A small number from a string, for picking a colour that stays put. */
function hashOf(text: string): number {
  let h = 0
  for (let i = 0; i < text.length; i++) h = (h * 31 + text.charCodeAt(i)) >>> 0
  return h
}

/** A preview tile for any address: a gradient whose colour follows it. */
function previewTile(url: string): string {
  const hue = hashOf(url) % 360
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="200" height="300">
    <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="hsl(${hue} 55% 62%)"/>
      <stop offset="100%" stop-color="hsl(${(hue + 40) % 360} 50% 32%)"/>
    </linearGradient></defs>
    <rect width="200" height="300" fill="url(#g)"/>
  </svg>`
  return `data:image/svg+xml;base64,${btoa(unescape(encodeURIComponent(svg)))}`
}

/**
 * A plausible three-day forecast for `place`, with wind and air quality
 * filled in -- not just a temperature, so the Overview's Weather widget has
 * every field to lay out rather than only the one a bare mock would
 * exercise. No network, like everything else in this file; the numbers are
 * fixed rather than random so a screenshot of the widget does not change
 * between runs.
 */
function fakeWeather(place: string): WeatherReport {
  const today = isoDate(new Date())
  const conditions = ['partly cloudy', 'light rain', 'clear sky']
  const days: WeatherDay[] = conditions.map((condition, i) => ({
    date: addDays(today, i),
    condition,
    high: [21, 18, 23][i]!,
    low: [14, 13, 15][i]!,
    precipitationChance: [10, 70, 5][i]!,
    precipitation: [0, 4.2, 0][i]!,
    windMax: [18, 32, 14][i]!,
    windGustsMax: [28, 46, 20][i]!,
    windDirectionDominant: [280, 240, 10][i]!,
    windDirectionDominantCompass: ['W', 'WSW', 'N'][i]!,
    sunrise: `${addDays(today, i)}T07:12`,
    sunset: `${addDays(today, i)}T19:48`,
  }))

  const current: WeatherCurrent = {
    time: new Date().toISOString().slice(0, 16),
    temperature: 19.4,
    feelsLike: 18.1,
    humidity: 64,
    precipitation: 0,
    windSpeed: 16,
    windDirection: 275,
    windDirectionCompass: 'W',
    windGusts: 27,
    condition: 'partly cloudy',
  }

  const airQuality: AirQualityReport = {
    current: {
      time: current.time,
      usAqi: 42,
      europeanAqi: 28,
      scale: 'european' satisfies AqiScale,
      aqi: 28,
      category: 'Fair',
      pm25: 9.4,
      pm10: 14.1,
      ozone: 58,
      nitrogenDioxide: 12,
    } satisfies AirQualityCurrent,
    daily: days.map((d) => ({ date: d.date, maxAqi: 30 }) satisfies AirQualityDay),
  }

  return {
    place,
    latitude: 38.7223,
    longitude: -9.1393,
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
    units: { temperature: '°C', wind: 'km/h', precipitation: 'mm' },
    current,
    days,
    airQuality,
  }
}

/**
 * Who the demo vault belongs to.
 *
 * Filled in, unlike a real new vault, so the assistant tab and the prompt it
 * describes can be seen doing something on `make ui`. Empty with `?fresh`.
 */
let profile: Profile = mockFreshVault()
  ? {
      firstName: '',
      lastName: '',
      born: null,
      gender: '',
      location: '',
      about: '',
      updatedAt: null,
    }
  : {
      firstName: 'Sam',
      lastName: 'Weatherby',
      born: '1988-06-02',
      gender: 'they/them',
      location: 'Lisbon',
      about:
        'Freelance illustration, one daughter, learning to sail. Trying to swim three times a week.',
      updatedAt: null,
    }

export const MOCK_WEB_COMMANDS: ReadonlySet<string> = new Set([
  'profile',
  'save_profile',
  'web_search',
  'web_search_info',
  'save_web_search',
  'check_web_search',
  'image_search',
  'image_preview',
  'video_card',
  'weather',
])

/** Answers the commands above, as the service would. */
export async function mockWeb(cmd: string, args: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case 'profile':
      return profile

    case 'save_profile': {
      profile = { ...(args.profile as Profile), updatedAt: new Date().toISOString() }
      return profile
    }

    // ── Web search ───────────────────────────────────────────────────

    case 'web_search': {
      const request = (args.request ?? {}) as SearchRequest
      return fakeResults(request.query, request.limit || 8)
    }

    case 'web_search_info':
      return webSearchInfo()

    case 'save_web_search':
      ;({ engine: searchEngine, keys: searchKeys } = searchWith(args))
      return webSearchInfo()

    // A key with "bad" in it is one the engine refuses, so that the pane's
    // two endings can both be seen.
    case 'check_web_search': {
      const { engine, keys } = searchWith(args)
      if (engine !== 'duckduckgo' && keys[engine].includes('bad')) {
        throw new VaultError(
          'network',
          `${engine === 'brave' ? 'Brave Search' : 'Exa'} refused the key. Check it in ` +
            'Settings → Web search.',
        )
      }
      return 3
    }

    case 'image_search': {
      await sleep(300)
      return fakeImages(str(args.query), (args.limit as number | null) ?? 12)
    }

    // One of three it knows, any other under a made-up name, and one that is
    // not there: its id is eleven As.
    case 'video_card': {
      await sleep(250)
      const at = videoAt(str(args.url))
      if (!at || at.id === 'AAAAAAAAAAA') {
        throw new VaultError('not_found', 'YouTube has no such video.')
      }
      const known = mockVideos.find((v) => v.video?.id === at.id)
      return {
        ...(known ?? mockVideos[1]!),
        ...(known ? {} : { title: `Video ${at.id}` }),
        url: watchUrl(at),
        video: { ...known?.video, provider: 'youtube', id: at.id, start: at.start },
      } satisfies LinkCard
    }

    case 'image_preview': {
      const url = str(args.url)
      // Staggered, as previews from a dozen strangers' servers arrive.
      await sleep(120 + (hashOf(url) % 5) * 90)
      // And one that never does, so the grid's placeholder tile has
      // something to be drawn for.
      if (url.includes('/refused/')) {
        throw new VaultError('network', 'the picture could not be fetched (403 Forbidden).')
      }
      return previewTile(url)
    }

    // ── Weather ──────────────────────────────────────────────────────

    case 'weather': {
      const place = str(args.place).trim() || profile.location.trim()
      if (!place) {
        throw new VaultError('no_location', 'no place was given and the profile has no location')
      }
      return fakeWeather(place)
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
