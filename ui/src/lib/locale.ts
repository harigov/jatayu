// What the computer's language, region and time zone already say, so that
// nobody is asked for it. Every answer is a starting value the person can
// change. Pure: each takes the locale and zone to read, which the tests give,
// and is checked by `scripts/locale.test.mjs`.

import type { Weekday } from './types'

export function systemLocale(): string {
  return typeof navigator === 'undefined' ? '' : (navigator.language ?? '')
}

export function systemZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone ?? ''
}

function parsed(locale: string): Intl.Locale | null {
  try {
    return new Intl.Locale(locale)
  } catch {
    return null
  }
}

/** The zones people in the regions below are most often in, under the old
 *  names too, which some engines still give. */
const ZONES: Record<string, string> = {
  US: 'America/New_York America/Chicago America/Denver America/Phoenix America/Los_Angeles America/Anchorage America/Detroit Pacific/Honolulu',
  CA: 'America/Toronto America/Vancouver America/Edmonton America/Winnipeg America/Halifax America/Montreal America/St_Johns America/Regina',
  MX: 'America/Mexico_City America/Monterrey America/Tijuana',
  BR: 'America/Sao_Paulo America/Fortaleza America/Manaus',
  AR: 'America/Argentina/Buenos_Aires America/Buenos_Aires',
  CL: 'America/Santiago',
  CO: 'America/Bogota',
  PE: 'America/Lima',
  GB: 'Europe/London',
  IE: 'Europe/Dublin',
  FR: 'Europe/Paris',
  DE: 'Europe/Berlin',
  ES: 'Europe/Madrid',
  IT: 'Europe/Rome',
  NL: 'Europe/Amsterdam',
  BE: 'Europe/Brussels',
  AT: 'Europe/Vienna',
  PT: 'Europe/Lisbon',
  FI: 'Europe/Helsinki',
  GR: 'Europe/Athens',
  CH: 'Europe/Zurich',
  SE: 'Europe/Stockholm',
  NO: 'Europe/Oslo',
  DK: 'Europe/Copenhagen',
  PL: 'Europe/Warsaw',
  CZ: 'Europe/Prague',
  HU: 'Europe/Budapest',
  RO: 'Europe/Bucharest',
  TR: 'Europe/Istanbul',
  IL: 'Asia/Jerusalem Asia/Tel_Aviv',
  AE: 'Asia/Dubai',
  SA: 'Asia/Riyadh',
  EG: 'Africa/Cairo',
  ZA: 'Africa/Johannesburg',
  NG: 'Africa/Lagos',
  KE: 'Africa/Nairobi',
  IN: 'Asia/Kolkata Asia/Calcutta',
  PK: 'Asia/Karachi',
  BD: 'Asia/Dhaka',
  CN: 'Asia/Shanghai',
  HK: 'Asia/Hong_Kong',
  TW: 'Asia/Taipei',
  JP: 'Asia/Tokyo',
  KR: 'Asia/Seoul',
  SG: 'Asia/Singapore',
  MY: 'Asia/Kuala_Lumpur',
  TH: 'Asia/Bangkok',
  ID: 'Asia/Jakarta',
  PH: 'Asia/Manila',
  VN: 'Asia/Ho_Chi_Minh Asia/Saigon',
  AU: 'Australia/Sydney Australia/Melbourne Australia/Brisbane Australia/Perth Australia/Adelaide Australia/Hobart Australia/Darwin Australia/Canberra',
  NZ: 'Pacific/Auckland',
}

const CURRENCIES: Record<string, string> = {
  US: 'USD',
  CA: 'CAD',
  MX: 'MXN',
  BR: 'BRL',
  AR: 'ARS',
  CL: 'CLP',
  CO: 'COP',
  PE: 'PEN',
  GB: 'GBP',
  CH: 'CHF',
  SE: 'SEK',
  NO: 'NOK',
  DK: 'DKK',
  PL: 'PLN',
  CZ: 'CZK',
  HU: 'HUF',
  RO: 'RON',
  TR: 'TRY',
  IL: 'ILS',
  AE: 'AED',
  SA: 'SAR',
  EG: 'EGP',
  ZA: 'ZAR',
  NG: 'NGN',
  KE: 'KES',
  IN: 'INR',
  PK: 'PKR',
  BD: 'BDT',
  CN: 'CNY',
  HK: 'HKD',
  TW: 'TWD',
  JP: 'JPY',
  KR: 'KRW',
  SG: 'SGD',
  MY: 'MYR',
  TH: 'THB',
  ID: 'IDR',
  PH: 'PHP',
  VN: 'VND',
  AU: 'AUD',
  NZ: 'NZD',
  IE: 'EUR',
  FR: 'EUR',
  DE: 'EUR',
  ES: 'EUR',
  IT: 'EUR',
  NL: 'EUR',
  BE: 'EUR',
  AT: 'EUR',
  PT: 'EUR',
  FI: 'EUR',
  GR: 'EUR',
}

/** The locale's region, or where it names none, the time zone's. Empty when
 *  neither says. A likely region is not guessed from the language alone:
 *  "en" is spoken in too many places. */
export function region(locale = systemLocale(), zone = systemZone()): string {
  const named = parsed(locale)?.region
  if (named) return named
  return Object.keys(ZONES).find((r) => ZONES[r]!.split(' ').includes(zone)) ?? ''
}

/** The currency used there, USD where that is not known. */
export function localCurrency(locale = systemLocale(), zone = systemZone()): string {
  return CURRENCIES[region(locale, zone)] ?? 'USD'
}

/** The locale's language, named in English: "French". Empty for English,
 *  which is how Jatayu answers unasked, and for a language with no name. */
export function languageName(locale = systemLocale()): string {
  const language = parsed(locale)?.language
  if (!language || language === 'en' || language === 'und') return ''
  return new Intl.DisplayNames(['en'], { type: 'language', fallback: 'none' }).of(language) ?? ''
}

/** Monday first, as `Intl` numbers them. */
const DAYS: Weekday[] = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun']

/** The week's information, under either of the names engines give it. */
type WithWeek = {
  getWeekInfo?: () => { weekend?: number[] }
  weekInfo?: { weekend?: number[] }
}

/** The days that are not the locale's weekend, Monday to Friday where the
 *  engine does not say. */
export function workingDays(locale = systemLocale()): Weekday[] {
  const known = parsed(locale) as (Intl.Locale & WithWeek) | null
  const weekend = (known?.getWeekInfo?.() ?? known?.weekInfo)?.weekend ?? [6, 7]
  return DAYS.filter((_, i) => !weekend.includes(i + 1))
}
