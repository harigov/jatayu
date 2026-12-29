// The toast that says why a tapped notification opened what it did: its
// address carried `from`, the notice's id. The words are `arrived.ts`'s; the
// caller (`calls.svelte.ts`) has already waited for the vault and opened the
// thing.

import { api } from '../api'
import { quietly } from '../errors'
import type { Opened } from '../shell/open-address'
import type { ActivityRow } from '../types'
import { app } from '../state.svelte'
import { notify } from '../ui/notify.svelte'
import { panels } from '../ui/panels.svelte'
import { explanationFor, wantsAnswer, type Told } from './arrived'
import { noticePart } from './notices'
import { notices } from './notices.svelte'

/** How long it stays when nothing is wanted of the person, and when an
 *  answer is: that one waits in Activity, so no toast stays for good. */
const DWELL_MS = 8_000
const ASKING_MS = 20_000

/** How many notices are looked through: the most the service answers with. */
const PAGE = 200

class Arrived {
  /** How many times the vault has locked, so that a read which straddles one
   *  says nothing: a toast quotes what is in the vault. */
  #locks = 0

  constructor() {
    app.onLock(() => this.#locks++)
  }

  /** Say what notice `from` was about, over `opened`. Nothing kept of it, no
   *  toast. */
  async explain(from: string, opened: Opened): Promise<void> {
    if (app.screen !== 'main' || !notices.enabled) return
    const locks = this.#locks
    const told = (await this.#recorded(from)) ?? (await this.#noticed(from))
    if (!told || locks !== this.#locks || app.screen !== 'main') return
    const said = explanationFor(opened, told)
    if (!said) return
    notify[said.failed ? 'error' : 'info'](said.title, {
      body: said.body,
      key: 'arrived',
      timeout: said.sticky ? ASKING_MS : DWELL_MS,
      action: {
        label: 'Show in Activity',
        run: () => panels.openSettings('activity', noticePart(from)),
      },
    })
  }

  /** The row in Activity, which has the notice's own id. None where it is not
   *  written yet, or the computer with the vault keeps no record. */
  async #recorded(id: string): Promise<Told | null> {
    let row: ActivityRow
    try {
      row = await api.getActivity(id)
    } catch (e) {
      await quietly(e)
      return null
    }
    // Whether it still waits for an answer is the notice's to say, where this
    // window has read it.
    const notice = notices.byId(id)
    return {
      source: row.source ?? '',
      title: row.text,
      text: row.detail ?? '',
      asks: notice ? wantsAnswer(notice) : !!row.asks && !row.answer,
      failed: row.outcome === 'failed',
      urgent: row.weighty,
    }
  }

  /** The same from the notices themselves. */
  async #noticed(id: string): Promise<Told | null> {
    let notice = notices.byId(id)
    if (!notice) {
      try {
        // Not loaded yet, or newer than the last read.
        notice = (await api.listNotices(false, PAGE)).find((n) => n.id === id)
      } catch (e) {
        await quietly(e)
        return null
      }
    }
    if (!notice) return null
    return {
      source: notice.source,
      title: notice.title,
      text: notice.text,
      asks: wantsAnswer(notice),
      failed: notice.failed,
      urgent: notice.urgency === 'high' || notice.urgency === 'critical',
    }
  }
}

export const arrived = new Arrived()
