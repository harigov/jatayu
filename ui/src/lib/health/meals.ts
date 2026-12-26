// Logging a meal, the rules of it: which foods and meals are the usual ones,
// how an amount steps, what a meal is called, and when it was. No state and no
// calls: `meal-draft.svelte.ts` is the sheet's.

import { addDays, isoDate } from '../time'
import type { Food, Meal, MealItem, MealSlot, Nutrients } from '../types'
import { gramsOf, itemFor, slotAt } from './health'

/** What a name can hold before the rest goes in the note. */
const NAME_CHARS = 90
/** How old a photo can be and still say when the meal was. */
const PHOTO_DAYS = 7

// ── what is usual ────────────────────────────────────────────────────────

const plainName = (name: string) => name.trim().toLowerCase()

/** What makes two meals the same one: their name and what is in them. */
function signature(meal: Meal): string {
  const foods = meal.items.map((i) => plainName(i.name)).sort()
  return `${plainName(meal.name)}|${foods.join('|')}`
}

/**
 * The meals to offer before anything is typed: those had at this time of day
 * first, the ones had most often before the ones had once, and the latest of
 * two alike. Meals with no foods yet have nothing to log again.
 */
export function usualMeals(meals: readonly Meal[], slot: MealSlot, most = 5): Meal[] {
  const seen = new Map<string, { meal: Meal; here: number; times: number }>()
  for (const meal of meals) {
    if (meal.items.length === 0) continue
    const key = signature(meal)
    const held = seen.get(key) ?? { meal, here: 0, times: 0 }
    if (Date.parse(meal.at) > Date.parse(held.meal.at)) held.meal = meal
    held.times++
    if (meal.slot === slot) held.here++
    seen.set(key, held)
  }
  return [...seen.values()]
    .sort(
      (a, b) =>
        Number(b.here > 0) - Number(a.here > 0) ||
        b.here - a.here ||
        b.times - a.times ||
        Date.parse(b.meal.at) - Date.parse(a.meal.at),
    )
    .slice(0, most)
    .map((u) => u.meal)
}

/** The foods to offer before anything is typed: starred, then the latest. */
export function usualFoods(foods: readonly Food[], most = 8): Food[] {
  return foods
    .filter((f) => f.favorite || f.lastUsed)
    .sort(
      (a, b) =>
        Number(b.favorite) - Number(a.favorite) ||
        Date.parse(b.lastUsed ?? '') - Date.parse(a.lastUsed ?? '') ||
        a.name.localeCompare(b.name),
    )
    .slice(0, most)
}

/** Foods and meals of their own that hold every word typed, those that start
 *  with it first. These cost no model, and are found with no signal. */
export function ownMatches<T extends { name: string; brand?: string }>(
  own: readonly T[],
  typed: string,
  most = 4,
): T[] {
  const words = plainName(typed).split(/\s+/).filter(Boolean)
  if (words.length === 0) return []
  const starts = (t: T) => plainName(t.name).startsWith(plainName(typed))
  return own
    .filter((t) => {
      const text = plainName(`${t.name} ${t.brand ?? ''}`)
      return words.every((w) => text.includes(w))
    })
    .sort((a, b) => Number(starts(b)) - Number(starts(a)))
    .slice(0, most)
}

// ── amounts ──────────────────────────────────────────────────────────────

const weighed = (unit: string) => /^(g|ml)$/i.test(unit.trim())

/** The next amount up or down: whole ones of what is counted, and halves under
 *  one; tens of grams, fives under fifty and single ones under five. Down never
 *  goes up, nor to nothing: that is Remove. */
export function nextAmount(amount: number, unit: string, by: 1 | -1): number {
  if (weighed(unit)) {
    const from = by < 0 ? amount - 1 : amount
    const step = from < 5 ? 1 : from < 50 ? 5 : 10
    if (by > 0) return (Math.floor(amount / step) + 1) * step
    return Math.min(amount, Math.max(step, (Math.ceil(amount / step) - 1) * step))
  }
  if (by > 0) return amount < 1 ? Math.min(1, amount + 0.5) : Math.floor(amount) + 1
  // Under a half already, down stays where it is rather than going up to one.
  if (amount <= 1) return amount > 0 ? Math.min(amount, 0.5) : 0.5
  return Math.max(1, Math.ceil(amount) - 1)
}

/** `n` with every number in it multiplied by `f`. */
export function scaled(n: Nutrients, f: number): Nutrients {
  const out: Nutrients = {
    kcal: n.kcal * f,
    proteinG: n.proteinG * f,
    carbsG: n.carbsG * f,
    fatG: n.fatG * f,
    extra: Object.fromEntries(Object.entries(n.extra).map(([k, v]) => [k, v * f])),
  }
  if (n.fiberG != null) out.fiberG = n.fiberG * f
  if (n.sugarG != null) out.sugarG = n.sugarG * f
  if (n.satFatG != null) out.satFatG = n.satFatG * f
  if (n.sodiumMg != null) out.sodiumMg = n.sodiumMg * f
  return out
}

/** `item` with another amount of it: from its food's own numbers where there
 *  is one, and otherwise in the proportions it had. */
export function withAmount(item: MealItem, food: Food | undefined, amount: number): MealItem {
  // None of it is not an amount: that is Remove, and a food with no label behind
  // it could not be scaled back up from nothing.
  if (!Number.isFinite(amount) || amount <= 0) return item
  const next = food ? itemFor(food, amount, item.unit) : null
  if (next) return { ...next, estimated: item.estimated, doubt: item.doubt }
  const f = item.amount > 0 ? amount / item.amount : 1
  return {
    ...item,
    amount,
    grams: item.grams != null ? item.grams * f : item.grams,
    nutrients: item.amount > 0 ? scaled(item.nutrients, f) : item.nutrients,
  }
}

/** `item` counted in another unit, at the same weight where that is known, so
 *  "1 slice" to "g" reads as the grams in a slice and not as one gram. */
export function withUnit(item: MealItem, food: Food | undefined, unit: string): MealItem {
  if (unit === item.unit) return item
  if (!food) {
    return weighed(unit) && item.grams != null
      ? { ...item, unit, amount: Math.round(item.grams) }
      : { ...item, unit }
  }
  const grams = item.grams ?? gramsOf(food, item.amount, item.unit)
  const per = gramsOf(food, 1, unit)
  const amount = grams != null && per ? Math.round((grams / per) * 100) / 100 : item.amount
  const next = itemFor(food, amount, unit)
  return next ? { ...next, estimated: item.estimated, doubt: item.doubt } : { ...item, unit }
}

/** What an item can be counted in. */
export function unitsFor(item: MealItem, food: Food | undefined): string[] {
  const own = food?.servings.map((s) => s.name) ?? []
  return [...new Set([item.unit, ...own, 'g', 'ml'].filter(Boolean))]
}

/** Units written short, which are never made plural. */
const SHORT = new Set([
  'oz',
  'fl oz',
  'lb',
  'kg',
  'mg',
  'cl',
  'dl',
  'tbsp',
  'tsp',
  'pc',
  'pt',
  'qt',
])

/** "2 slices", "1.5 cups", "180 g", "2 × 1 cup (240 g)". */
export function amountText(amount: number, unit: string): string {
  const n = String(Math.round(amount * 100) / 100)
  // A food's own serving often starts with its number: "1 cup" is a cup, and two
  // of "2 cookies" can't be run together.
  const u = unit.trim().replace(/^1 (?=[a-z]+$)/, '')
  if (!u) return n
  if (/^\d/.test(u)) return amount === 1 ? u : `${n} × ${u}`
  // Only a plain word is made plural: a serving's name is as its label has it.
  const many = amount > 1 && !weighed(u) && !SHORT.has(u) && /^[a-z]+[^s]$/.test(u)
  return `${n} ${many ? plural(u) : u}`
}

function plural(word: string): string {
  if (/(ch|sh|x|z)$/.test(word)) return `${word}es`
  if (/[^aeiou]y$/.test(word)) return `${word.slice(0, -1)}ies`
  if (/(loaf|half)$/.test(word)) return `${word.slice(0, -1)}ves`
  return `${word}s`
}

// ── the meal itself ──────────────────────────────────────────────────────

/** Its name when nobody gives it one: what is in it. */
export function mealName(items: readonly MealItem[], slot: string): string {
  const names = items.map((i) => i.name).filter(Boolean)
  if (names.length === 0) return slot
  return names.length <= 2
    ? names.join(', ')
    : `${names.slice(0, 2).join(', ')} and ${names.length - 2} more`
}

/** What was said about a meal with no foods yet, kept as its name; all of it is
 *  in the note where the name can't hold it. */
export function saidAs(words: string): { name: string; note: string } {
  const said = words.trim().replace(/\s+/g, ' ')
  if (said.length <= NAME_CHARS) return { name: said, note: '' }
  const cut = said.slice(0, NAME_CHARS)
  return { name: `${cut.slice(0, Math.max(cut.lastIndexOf(' '), 40))}…`, note: said }
}

/** What `saidAs` was told, from the meal. */
export function wordsOf(meal: Pick<Meal, 'name' | 'note'>): string {
  const start = meal.name.replace(/…$/, '')
  return meal.name.endsWith('…') && meal.note.startsWith(start) ? meal.note : meal.name
}

/** Waiting for its foods, and so counted as nothing. */
export const unfilled = (meal: Pick<Meal, 'items'>): boolean => meal.items.length === 0

/** The day a meal was on, by the clock where it was eaten. */
export function mealDay(meal: Pick<Meal, 'at' | 'offsetMin'>): string {
  return wallClock(meal).slice(0, 10)
}

/** `2026-12-25T19:40` by the clock where it was eaten. */
export function wallClock(meal: Pick<Meal, 'at' | 'offsetMin'>): string {
  return new Date(Date.parse(meal.at) + meal.offsetMin * 60_000).toISOString().slice(0, 16)
}

/** When the photo says the meal was, or `null` when it is too old to be of
 *  this one, or from a clock that is wrong. */
export function whenPhotographed(takenAt: string | null | undefined, now: Date): Date | null {
  const taken = takenAt ? new Date(takenAt) : null
  if (!taken || Number.isNaN(taken.getTime()) || taken > now) return null
  return isoDate(taken) >= addDays(isoDate(now), -PHOTO_DAYS) ? taken : null
}

/** The hour a meal of a day gone by usually was. */
const HOURS: Record<MealSlot, [number, number]> = {
  breakfast: [8, 0],
  lunch: [12, 30],
  dinner: [19, 0],
  snack: [15, 30],
}

/** When a meal being logged was, as far as can be told: now; on a day gone by,
 *  or for a meal somebody named, that meal's usual hour. */
export function mealMoment(now: Date, day?: string, slot?: MealSlot): { at: Date; slot: MealSlot } {
  const today = isoDate(now)
  const at = day && day !== today ? new Date(`${day}T12:00:00`) : new Date(now)
  const named = slot ?? (day && day !== today ? 'lunch' : null)
  if (named && !(at.getTime() === now.getTime() && slotAt(now) === named))
    at.setHours(...HOURS[named], 0, 0)
  return { at, slot: named ?? slotAt(at) }
}
