// An app's own icon on this computer, "Jatayu Tasks": which apps may have one,
// and the words for adding and removing it. The store is
// `app-icons.svelte.ts`; see docs/plans/separate-apps.md.

import type { Section } from '../apps'
import type { AppIcons } from '../types'

/** Where this computer keeps what it starts from. */
export type IconPlace = NonNullable<AppIcons['place']>

/** Every app but Home, which is Jatayu, and the Assistant, whose mark is
 *  Jatayu's own. */
export function canHaveIcon(section: Section): boolean {
  return section !== 'overview' && section !== 'assistant'
}

/** Whether to offer an icon for `section` here. `place` is `null` on a system
 *  with no such thing, and `shown` is whether the app can be shown at all. */
export function iconOffered(place: IconPlace | null, section: Section, shown: boolean): boolean {
  return place !== null && canHaveIcon(section) && shown
}

/** What the icon and its window are called. */
export function iconName(label: string): string {
  return `Jatayu ${label}`
}

export function addIconLabel(place: IconPlace): string {
  return place === 'startMenu' ? 'Add to the Start menu' : 'Add to your applications'
}

export function removeIconLabel(place: IconPlace): string {
  return place === 'startMenu' ? 'Remove from the Start menu' : 'Remove from your applications'
}

const placeName = (place: IconPlace) =>
  place === 'startMenu' ? 'your Start menu' : 'your applications'

export function iconAddedSentence(place: IconPlace, label: string): string {
  return `${iconName(label)} is in ${placeName(place)}.`
}

export function iconRemovedSentence(place: IconPlace, label: string): string {
  return `${iconName(label)} is no longer in ${placeName(place)}.`
}

/** What did not happen. What went wrong goes under it. */
export function iconFailedSentence(label: string, on: boolean): string {
  return `Couldn’t ${on ? 'add' : 'remove'} ${iconName(label)}.`
}
