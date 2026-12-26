// "Log a meal", from anywhere: Home, the command bar, a card, Nutrition's day.
// `MealHost`, mounted once in `App.svelte`, draws the sheet over whatever is open.

import type { MealSlot } from '../types'
import { newMeal } from './health'
import { health } from './health.svelte'
import { mealMoment } from './meals'

/** Open the sheet on a new meal: now, or at a day or a meal that was named. */
export function logMeal(at: { day?: string; slot?: MealSlot } = {}): void {
  const { at: moment, slot } = mealMoment(new Date(), at.day, at.slot)
  health.openMeal({ ...newMeal(moment), slot })
}
