// One sitting of "Log a meal": what was said and shown, what Jatayu made of it, and
// what the person has put right. Made by the sheet when it opens, and gone with it;
// the rules without state are in `meals.ts`, and how it is opened in `log-meal.ts`.
//
// Rules that shape it:
//
//   1. **Nobody waits for a model.** `save` works at every stage. Before the foods
//      are known it keeps the meal with what was said and shown, and they are filled in
//      behind it, unless somebody has filled them in by then.
//   2. **Nothing said or shown is lost to a failure.** An estimate that fails puts back
//      the words and the photo, with why.
//   3. A photo is put in Files (sealed, as Health's) when it is first needed. One
//      added in this sitting that the meal is not saved with goes to the Files trash,
//      though it was still on its way when the sheet closed; one the meal already had
//      is the vault's to deal with.
//   4. An answer that comes after Cancel, or after another question, is nobody's.

import { providersLabel, staysHere } from '../accounts/accounts'
import { api } from '../api'
import { agent } from '../assistant/agent.svelte'
import { errorMessage } from '../errors'
import { addFiles } from '../files/files'
import { asJpeg } from '../files/heic'
import { models } from '../models/models.svelte'
import { handle, isLocked } from '../state.svelte'
import { latest } from '../store/latest'
import { isoDate } from '../time'
import { VaultError } from '../types'
import type { FileEntry, FileId, Food, Meal, MealEstimate, MealItem, MealSlot } from '../types'
import { notify } from '../ui/notify.svelte'
import { itemFor, slotAt, slotName, sumNutrients } from './health'
import { health } from './health.svelte'
import {
  mealName,
  nextAmount,
  saidAs,
  wallClock,
  whenPhotographed,
  withAmount,
  withUnit,
  wordsOf,
} from './meals'

/** For a computer on the release before, which has no estimate to ask for. */
const OLD_COMPUTER = 'Update Jatayu on your computer to have it estimate meals.'

/** A food on the list, and what else it could be. */
export interface MealLine {
  /** Its own for as long as the sheet is open, so that a list drawn by it keeps
   *  the keyboard where it was. */
  key: number
  item: MealItem
  choices: MealItem[]
}

/** The picture of the meal: just chosen, or in Files already. */
interface Picture {
  /** The same for one choice of picture, whatever becomes of it on the way. */
  key: number
  file: File | null
  /** To draw a chosen one with. */
  url: string
  id: FileId | null
  /** Chosen in this sitting, and its foods are not on the list. */
  unread: boolean
}

export class MealDraft {
  /** The meal this opened on. */
  readonly base: Meal
  /** It is in the vault already, so there is something to delete. */
  readonly stored: boolean

  /** Saying it, waiting for the foods, or putting them right. */
  stage = $state<'ask' | 'looking' | 'check'>('ask')
  /** The box of `ask`, brought back over the list to add another food to it. */
  adding = $state(false)

  /** What was eaten, in their words. */
  words = $state('')
  picture = $state.raw<Picture | null>(null)
  lines = $state<MealLine[]>([])
  /** Which model answered. */
  by = $state('')
  /** No model that was chosen can see, so the last answer is from the words. */
  unseen = $state(false)
  /** What went wrong, said where it happened. */
  problem = $state('')

  /** What they say is wrong with the list, and whether it is being seen to. */
  fix = $state('')
  revising = $state(false)
  saving = $state(false)

  name = $state('')
  note = $state('')
  slot = $state<MealSlot>('snack')
  /** By the clock where it was eaten: `2026-12-25` and `19:40`. */
  date = $state('')
  time = $state('')

  #nextKey = 1
  #pictures = 0
  /** The chosen picture as it will be sent, once it has been made one. */
  #jpeg: Promise<File> | null = null
  /** Foods picked in this sitting, which the store's list may not hold. */
  #picked = $state.raw<Food[]>([])
  /** They have said when it was, so a photo no longer does. */
  #timed = false
  /** They have named it, so an estimate no longer does. */
  #named = false
  /** Files added in this sitting: the only ones it may put in the trash. */
  #added: FileId[] = []
  /** The sheet has gone. */
  #gone = false
  /** They have been told it was deleted elsewhere, and are saving it anyway. */
  #keep = false
  #going: Promise<MealEstimate> | null = null
  #uploading: Promise<FileId | null> | null = null
  #asks = latest()

  constructor(meal: Meal, stored: boolean) {
    this.base = meal
    this.stored = stored
    const at = wallClock(meal)
    this.date = at.slice(0, 10)
    this.time = at.slice(11, 16)
    this.slot = meal.slot
    this.note = meal.note
    this.picture = meal.photo
      ? { key: 0, file: null, url: '', id: meal.photo, unread: false }
      : null
    // A moment that is not now was chosen (a day gone by, a named meal), so a
    // photo doesn't move it.
    if (!stored && Math.abs(Date.parse(meal.at) - Date.now()) > 5 * 60_000) this.#timed = true
    if (meal.items.length > 0) {
      this.name = meal.name
      this.#named = !!meal.name
      this.#timed = true
      this.lines = meal.items.map((item) => this.#line({ ...item }))
      this.stage = 'check'
    } else if (stored) {
      // Its foods are still to come: what was said is where to start from.
      this.words = wordsOf(meal)
      if (this.words === meal.note) this.note = ''
      // A photo with nothing said is named for its slot, which nobody said.
      if (meal.photo && this.words === slotName(meal.slot)) this.words = ''
      this.#timed = true
    }
  }

  // ── what the sheet asks of it ────────────────────────────────────────

  /** There is something for Jatayu to work from. */
  get said(): boolean {
    return !!this.words.trim() || !!this.picture
  }

  /** Whether an estimate can be asked for at all. */
  get canEstimate(): boolean {
    return agent.ready
  }

  /** Where an estimate goes, said beside what asks for one. */
  get sends(): string {
    return staysHere(models.settings)
      ? 'Stays on this computer.'
      : `Jatayu sends this to ${providersLabel(models.settings)}.`
  }

  /** Something to save: foods, or what was said and shown. */
  get savable(): boolean {
    return this.lines.length > 0 || this.said
  }

  get items(): MealItem[] {
    return this.lines.map((l) => l.item)
  }

  get totals() {
    return sumNutrients(this.items.map((i) => i.nutrients))
  }

  /** The name it gets when nobody gives it one. */
  get autoName(): string {
    return mealName(this.items, slotName(this.slot))
  }

  /** The moment it was, or `null` while the fields say none. */
  get when(): Date | null {
    const at = new Date(`${this.date}T${this.time}:00`)
    return this.date && this.time && !Number.isNaN(at.getTime()) ? at : null
  }

  setName(name: string): void {
    this.name = name
    this.#named = !!name.trim()
  }

  setWhen(more: { date?: string; time?: string; slot?: MealSlot }): void {
    this.#timed = true
    if (more.date !== undefined) this.date = more.date
    if (more.time !== undefined) this.time = more.time
    if (more.slot !== undefined) this.slot = more.slot
  }

  // ── the picture ──────────────────────────────────────────────────────

  async show(file: File): Promise<void> {
    // The meal being saved names the picture it has.
    if (this.saving) return
    this.removePicture()
    // An estimate of the words alone would take this photo for one it had seen.
    if (this.stage === 'looking') this.cancel()
    this.problem = ''
    // Put beside a list, a photo changes nothing else, the time included.
    if (this.stage === 'check') this.#timed = true
    const key = ++this.#pictures
    // Some phones' own format is one that no browser here can draw.
    const jpeg = asJpeg(file)
    this.#jpeg = jpeg
    this.picture = { key, file, url: URL.createObjectURL(file), id: null, unread: true }
    const drawn = await jpeg
    const { picture } = this
    if (drawn === file || picture?.key !== key) return
    URL.revokeObjectURL(picture.url)
    this.picture = { ...picture, file: drawn, url: URL.createObjectURL(drawn) }
  }

  /** Take it off the meal. The meal's own is left for the vault to deal with
   *  when it is saved without it. */
  removePicture(): void {
    const { picture } = this
    if (!picture) return
    // What was being asked was asked about this picture: stop waiting for it.
    this.cancel()
    this.picture = null
    this.#uploading = null
    if (picture.url) URL.revokeObjectURL(picture.url)
    if (picture.id && this.#added.includes(picture.id)) {
      const { id } = picture
      this.#added = this.#added.filter((f) => f !== id)
      void health.discardFiles([id])
    }
  }

  /** The picture's id in Files, putting it there first if need be. */
  #pictureId(): Promise<FileId | null> {
    const { picture } = this
    if (!picture) return Promise.resolve(null)
    if (picture.id || !picture.file) return Promise.resolve(picture.id)
    this.#uploading ??= this.#upload(picture.key).catch((e: unknown) => {
      this.#uploading = null
      throw e
    })
    return this.#uploading
  }

  async #upload(key: number): Promise<FileId | null> {
    const file = await this.#jpeg
    if (!file || this.picture?.key !== key) return null
    const [entry] = await addFiles([file], { origin: 'health', encrypted: true })
    if (!entry) throw new Error('Couldn’t add the photo. Check your connection and try again.')
    // A save under way still wants it, though the sheet has gone.
    if (this.picture?.key !== key || (this.#gone && !this.saving)) {
      // Taken off, replaced or left behind while it was on its way.
      void health.discardFiles([entry.id])
      return null
    }
    this.#added.push(entry.id)
    this.picture = { ...this.picture, id: entry.id }
    this.#timeFrom(entry)
    return entry.id
  }

  /** A photo of lunch chosen at nine in the evening is of lunch. */
  #timeFrom(entry: FileEntry): void {
    const taken = whenPhotographed(entry.media.takenAt, new Date())
    if (!taken || this.#timed) return
    this.date = isoDate(taken)
    this.time = taken.toTimeString().slice(0, 5)
    this.slot = slotAt(taken)
  }

  // ── asking ───────────────────────────────────────────────────────────

  #ask(change = ''): Promise<MealEstimate> {
    const words = this.words.trim()
    const items = $state.snapshot(this.items)
    // A correction is of the list. A photo put beside it whose foods are not on
    // it would have them added unasked.
    const photo = change && this.picture?.unread ? Promise.resolve(null) : this.#pictureId()
    return photo.then((id) => api.estimateMeal(words, id, change, items))
  }

  /** Have the foods worked out from what was said and shown. */
  async look(): Promise<void> {
    if (!this.said) return
    const token = this.#asks.next()
    this.problem = ''
    this.stage = 'looking'
    const going = this.#ask()
    this.#going = going
    try {
      const found = await going
      if (!this.#asks.isCurrent(token)) return
      if (found.items.length === 0) {
        this.stage = 'ask'
        this.problem = nothingFound(found, !!this.picture)
        return
      }
      this.lines = found.items.map((g) => this.#line(g.item, g.choices))
      this.#told(found)
      this.#read()
      this.stage = 'check'
    } catch (e) {
      if (!this.#asks.isCurrent(token)) return
      this.stage = 'ask'
      if (isLocked(e)) await handle(e)
      else this.problem = why(e)
    } finally {
      if (this.#going === going) this.#going = null
    }
  }

  /** Stop waiting, with the words and the photo as they were. */
  cancel(): void {
    this.#asks.next()
    this.#going = null
    this.revising = false
    if (this.stage === 'looking') this.stage = 'ask'
  }

  /** Put right what they say is wrong. The list stays as it is until there is
   *  another, and their words until they have been used. */
  async revise(): Promise<void> {
    const change = this.fix.trim()
    if (!change || this.revising) return
    const token = this.#asks.next()
    this.revising = true
    this.problem = ''
    try {
      const found = await this.#ask(change)
      if (!this.#asks.isCurrent(token)) return
      if (found.items.length === 0) {
        this.problem =
          'Jatayu couldn’t tell what to change. Say it another way, or change it below.'
        return
      }
      this.lines = found.items.map((g) => this.#line(g.item, g.choices))
      this.#told(found)
      this.fix = ''
    } catch (e) {
      if (!this.#asks.isCurrent(token)) return
      if (isLocked(e)) await handle(e)
      else this.problem = why(e)
    } finally {
      if (this.#asks.isCurrent(token)) this.revising = false
    }
  }

  /** Add to the list what some more words tell of. */
  async lookAlso(words: string): Promise<boolean> {
    const token = this.#asks.next()
    this.revising = true
    this.problem = ''
    try {
      const found = await api.estimateMeal(words, null, '', [])
      if (!this.#asks.isCurrent(token)) return false
      if (found.items.length === 0) {
        this.problem = nothingFound(found, false)
        return false
      }
      this.lines.push(...found.items.map((g) => this.#line(g.item, g.choices)))
      this.by ||= found.by
      this.unseen = !!found.unseen
      this.adding = false
      return true
    } catch (e) {
      if (!this.#asks.isCurrent(token)) return false
      if (isLocked(e)) await handle(e)
      else this.problem = why(e)
      return false
    } finally {
      if (this.#asks.isCurrent(token)) this.revising = false
    }
  }

  /** Add the foods in a photo put beside a list that was made without it. */
  async lookAtPicture(): Promise<void> {
    if (!this.picture || this.revising) return
    const token = this.#asks.next()
    this.revising = true
    this.problem = ''
    try {
      const photo = await this.#pictureId()
      if (!this.#asks.isCurrent(token)) return
      const found = await api.estimateMeal('', photo, '', [])
      if (!this.#asks.isCurrent(token)) return
      if (found.items.length === 0) {
        this.problem = nothingFound(found, true)
        return
      }
      this.lines.push(...found.items.map((g) => this.#line(g.item, g.choices)))
      this.by ||= found.by
      this.unseen = !!found.unseen
      this.#read()
    } catch (e) {
      if (!this.#asks.isCurrent(token)) return
      if (isLocked(e)) await handle(e)
      else this.problem = why(e)
    } finally {
      if (this.#asks.isCurrent(token)) this.revising = false
    }
  }

  /** The picture's foods are on the list now. */
  #read(): void {
    if (this.picture) this.picture = { ...this.picture, unread: false }
  }

  #told(found: MealEstimate): void {
    this.by = found.by
    this.unseen = !!found.unseen
    if (!this.#named && found.name) this.name = found.name
  }

  // ── the list ─────────────────────────────────────────────────────────

  #line(item: MealItem, choices: MealItem[] = []): MealLine {
    return { key: this.#nextKey++, item, choices }
  }

  #change(key: number, how: (line: MealLine) => MealLine): void {
    this.lines = this.lines.map((l) => (l.key === key ? how(l) : l))
  }

  foodOf(item: MealItem): Food | undefined {
    if (!item.foodId) return undefined
    const same = (f: Food) => f.id === item.foodId
    return health.foods.find(same) ?? this.#picked.find(same)
  }

  /** One of their foods, in the serving it is usually had in. */
  addFood(food: Food): void {
    const serving = food.servings[0]
    const item = itemFor(food, serving ? 1 : 100, serving ? serving.name : 'g')
    if (!item) {
      this.problem = 'Couldn’t add that food. Try another.'
      return
    }
    this.#picked = [...this.#picked.filter((f) => f.id !== food.id), food]
    this.lines.push(this.#line(item))
    this.problem = ''
    this.adding = false
    this.stage = 'check'
  }

  /** The foods of a meal had before, added to the list as copies. */
  addMeal(meal: Meal): void {
    this.lines.push(...$state.snapshot(meal.items).map((item) => this.#line(item)))
    this.problem = ''
    this.adding = false
    this.stage = 'check'
  }

  setAmount(key: number, amount: number): void {
    this.#change(key, (l) => ({ ...l, item: withAmount(l.item, this.foodOf(l.item), amount) }))
  }

  step(key: number, by: 1 | -1): void {
    const line = this.lines.find((l) => l.key === key)
    if (line) this.setAmount(key, nextAmount(line.item.amount, line.item.unit, by))
  }

  setUnit(key: number, unit: string): void {
    this.#change(key, (l) => ({ ...l, item: withUnit(l.item, this.foodOf(l.item), unit) }))
  }

  /** Any other part of an item, put right by hand. */
  patch(key: number, more: Partial<MealItem>): void {
    this.#change(key, (l) => ({ ...l, item: { ...l.item, ...more } }))
  }

  /** It was another of the foods it could have been. What it was taken for is
   *  then one of those, to go back to. */
  swap(key: number, choice: MealItem): void {
    this.#change(key, (l) => ({
      ...l,
      // As much of it as was there: they may have said how much already.
      item: {
        ...(choice.unit === l.item.unit
          ? withAmount(choice, this.foodOf(choice), l.item.amount)
          : choice),
        doubt: '',
      },
      choices: [{ ...l.item, doubt: '' }, ...l.choices.filter((c) => c.name !== choice.name)],
    }))
  }

  /** It is right as it stands: nothing is left to ask about it. */
  settle(key: number): void {
    this.#change(key, (l) => ({
      ...l,
      item: { ...l.item, estimated: false, doubt: '' },
      choices: [],
    }))
  }

  remove(key: number): void {
    this.lines = this.lines.filter((l) => l.key !== key)
  }

  // ── saving, and going ────────────────────────────────────────────────

  /**
   * Keep it. True once it is, and the sheet can close. With no foods yet it is
   * kept with what was said and shown, and they are filled in behind it.
   */
  async save(): Promise<boolean> {
    if (this.saving || !this.savable) return false
    if (!this.when) {
      this.problem = 'Choose a day and a time.'
      return false
    }
    this.saving = true
    this.problem = ''
    try {
      if (this.stored && !this.#keep && (await this.#deleted())) {
        this.#keep = true
        this.problem = 'This meal was deleted on another device. Save again to keep it.'
        return false
      }
      // A list emptied by hand is not one to ask about again.
      const known = this.lines.length > 0 || this.stage === 'check'
      const going = known ? null : (this.#going ?? this.#begin())
      // What keeps the photo from getting there is said below, once.
      going?.catch(() => {})
      // Before the meal, which names it.
      const photo = await this.#pictureId()
      // After it, since a photo can say when the meal was.
      const at = this.when ?? new Date()
      // Saving closes the sheet, which puts what is left of these in the trash.
      const added = this.#added
      this.#added = added.filter((f) => f !== photo)
      const saved = await health.saveMeal(this.#meal(at, photo))
      if (!saved) {
        this.#added = added
        this.problem = 'Couldn’t save the meal. Try again.'
        return false
      }
      if (going) void fillIn(saved, going)
      return true
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else this.problem = errorMessage(e)
      return false
    } finally {
      this.saving = false
      // Closed while it was being saved: what the meal didn't take is nobody's.
      if (this.#gone) this.#discard()
    }
  }

  /** Whether the meal this opened on has since been deleted. Not being able to
   *  look says nothing, and doesn't stop the save. */
  async #deleted(): Promise<boolean> {
    try {
      return !(await storedMeal(this.base))
    } catch {
      return false
    }
  }

  /** Ask for the foods without waiting for them, where there is somebody to ask. */
  #begin(): Promise<MealEstimate> | null {
    return this.canEstimate ? this.#ask() : null
  }

  #meal(at: Date, photo: FileId | null): Meal {
    const now = new Date().toISOString()
    const items = $state.snapshot(this.items)
    const said = saidAs(this.words)
    const named = this.name.trim() || (items.length > 0 ? this.autoName : said.name)
    return {
      ...this.base,
      at: at.toISOString(),
      offsetMin: -at.getTimezoneOffset(),
      slot: this.slot,
      name: named || slotName(this.slot),
      items,
      photo,
      note: this.note.trim() || (items.length > 0 ? '' : said.note),
      updatedAt: now,
    }
  }

  /** Log one of the usual meals as it was, now. One press, with the way back. */
  async logAgain(meal: Meal): Promise<boolean> {
    if (this.saving) return false
    const at = this.when ?? new Date()
    this.saving = true
    try {
      const saved = await health.saveMeal({
        ...this.base,
        at: at.toISOString(),
        offsetMin: -at.getTimezoneOffset(),
        slot: this.slot,
        name: meal.name,
        items: $state.snapshot(meal.items),
        photo: null,
        note: '',
      })
      if (!saved) return false
      const kcal = sumNutrients(saved.items.map((i) => i.nutrients)).kcal
      notify.success(`Logged “${saved.name}”, ${health.display('dietary_energy', kcal)}.`, {
        key: 'meal-logged',
        timeout: 10_000,
        action: { label: 'Undo', run: () => void health.dropMeal(saved.id) },
      })
      return true
    } finally {
      this.saving = false
      if (this.#gone) this.#discard()
    }
  }

  /** The sheet has gone. What was added to Files and is on no meal goes too,
   *  once a save under way has taken what it wants. */
  dispose(): void {
    this.#gone = true
    this.#asks.next()
    if (this.picture?.url) URL.revokeObjectURL(this.picture.url)
    if (!this.saving) this.#discard()
  }

  #discard(): void {
    const stray = this.#added
    this.#added = []
    if (stray.length > 0) void health.discardFiles(stray)
  }
}

/** Why an estimate failed, in words to show. */
function why(e: unknown): string {
  return e instanceof VaultError && e.code === 'unknown_command' ? OLD_COMPUTER : errorMessage(e)
}

/** The meal as the vault has it now, or `undefined` once it has been deleted.
 *  Looked for a month each way, since its day can be changed elsewhere. */
async function storedMeal(meal: Meal): Promise<Meal | undefined> {
  const at = Date.parse(meal.at)
  const month = 31 * 86_400_000
  const meals = await api.listMeals(
    new Date(at - month).toISOString(),
    new Date(at + month).toISOString(),
  )
  return meals.find((m) => m.id === meal.id)
}

/** What to say when there was no food in it. */
function nothingFound({ saw, unseen }: MealEstimate, shown: boolean): string {
  if (shown && unseen) return 'No model you chose can look at photos. Say what you ate.'
  if (!shown) return 'Jatayu found no food in that. Say what you ate.'
  return saw
    ? `That looks like ${saw}, not food. Try another photo, or say what you ate.`
    : 'Jatayu found no food in that photo. Try another, or say what you ate.'
}

/**
 * Put the foods in a meal that was saved without them, once they are known. One
 * that has been deleted, or filled in by hand, by then is left as it is.
 */
export async function fillIn(meal: Meal, going: Promise<MealEstimate>): Promise<void> {
  const later = { body: 'It’s saved. Open it in Nutrition to add them.', key: `meal-${meal.id}` }
  try {
    const found = await going
    if (found.items.length === 0) {
      notify.warn(nothingFound(found, !!meal.photo), later)
      return
    }
    const now = await storedMeal(meal)
    // Open again, it is being seen to by hand.
    if (!now || now.items.length > 0 || health.editingMeal?.id === meal.id) return
    const said = saidAs(wordsOf(now))
    const saved = await health.saveMeal({
      ...now,
      name: found.name || said.name,
      items: found.items.map((g) => g.item),
    })
    if (!saved) return
    const kcal = sumNutrients(saved.items.map((i) => i.nutrients)).kcal
    notify.success(`${saved.name}: ${health.display('dietary_energy', kcal)}.`, {
      key: `meal-${meal.id}`,
      timeout: 10_000,
      action: { label: 'Check', run: () => health.openMeal(saved, true) },
    })
  } catch (e) {
    if (isLocked(e)) await handle(e)
    else {
      const old = e instanceof VaultError && e.code === 'unknown_command'
      notify.warn(old ? OLD_COMPUTER : `Couldn’t fill in the foods of “${meal.name}”`, later)
    }
  }
}
