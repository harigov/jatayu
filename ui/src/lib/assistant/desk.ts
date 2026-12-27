// What the pages say Jatayu can do at this computer. Each desktop can do
// different things, so the words are made from what its shell reports and
// never from a list of what some other desktop can.

import type { DeskAbilities } from '../types'
import { listedNames } from './agent'

const SWITCHES: Record<DeskAbilities['settings'][number], string> = {
  do_not_disturb: 'Do Not Disturb',
  dark_mode: 'dark mode',
  night_light: 'Night Light',
}

/** The (i) beside letting Jatayu act on this computer. `null` until the shell
 *  has answered, which promises only what every desk does. */
export function deskInfo(a: DeskAbilities | null): string {
  if (!a) return 'Opens links, searches sites and sets timers.'
  const does = [
    a.apps ? 'Opens apps, files and links' : 'Opens files and links',
    'searches sites',
    a.media ? 'controls music' : '',
    a.volume ? 'changes the volume' : '',
    a.settings.length ? `switches ${listedNames(a.settings.map((s) => SWITCHES[s]))}` : '',
    a.lock ? 'locks the screen' : '',
    a.copy ? 'copies text' : '',
    'sets timers',
  ]
  return `${listedNames(does.filter(Boolean))}.`
}

/** The same, as the two lines of setup's first box. */
export function computerStepWords(a: DeskAbilities | null): { label: string; also: string } {
  if (!a) return { label: 'Open links', also: 'Also searching sites and timers.' }
  const also = [
    a.media ? 'music' : '',
    a.volume ? 'volume' : '',
    ...a.settings.map((s) => SWITCHES[s]),
    a.copy ? 'the clipboard' : '',
    a.lock ? 'locking the screen' : '',
    'timers',
  ]
  return {
    label: a.apps ? 'Open apps, links and files' : 'Open links and files',
    also: `Also ${listedNames(also.filter(Boolean))}.`,
  }
}
