// New versions of the app: what the shell knows, and asking it to look or to
// become one. The shell does all of it (`crates/jatayu-app/src/updates`);
// this holds its last answer, read again each time it says that changed.
//
// The desktop app's alone. A phone is updated by its store and a browser by
// whoever runs the server, so there `status` stays null and nothing is drawn.

import { api, isWeb, mobileShell, onUpdateChange } from '../api'
import { codeOf } from '../admin/admin'
import { errorMessage } from '../errors'
import type { UpdateStatus } from '../types'

class UpdatesState {
  status = $state<UpdateStatus | null>(null)
  /** A check somebody asked for is under way. */
  checking = $state(false)
  /** What the last button pressed came to, when that was nothing good. */
  error = $state<string | null>(null)
  /** The vault could not be copied first, and why: go on without? */
  noBackup = $state<string | null>(null)
  /** This copy is too old for the computer holding the vault, and somebody
   *  asked to see to it: `App.svelte` shows it over whatever is open. */
  needed = $state(false)

  #started = false

  /** Worth a word outside Settings: there is one, and it was not declined. */
  get ready(): boolean {
    const offer = this.status?.available
    return !!offer && !offer.skipped
  }

  /** Called by whatever shows this, each time it appears: whether a backup
   * is set up, or a conversation is in the way, changes without being told. */
  start(): void {
    if (isWeb || mobileShell) return
    if (!this.#started) onUpdateChange(() => void this.load())
    this.#started = true
    void this.load()
  }

  async load(): Promise<void> {
    try {
      const before = this.status?.checkedAt ?? null
      this.status = await api.updateStatus()
      // It has worked since.
      if (this.status.checkedAt !== before) this.error = null
    } catch {
      // Nothing to show, rather than an error about something nobody asked.
    }
  }

  async #run(work: () => Promise<UpdateStatus>): Promise<void> {
    this.error = null
    try {
      this.status = await work()
    } catch (e) {
      this.error = errorMessage(e)
    }
  }

  /** Find out now whether there is a new version, where that can be known. */
  async look(): Promise<void> {
    this.start()
    await this.load()
    if (this.status?.supported && !this.status.progress) await this.check()
  }

  async check(): Promise<void> {
    if (this.checking) return
    this.checking = true
    await this.#run(() => api.updateCheck())
    this.checking = false
  }

  /** Whether to look once a day. */
  setCheck(check: boolean): Promise<void> {
    return this.#run(() => api.setUpdateSettings(check, this.status?.skipped ?? null))
  }

  /** Not this version; or that version after all. */
  skip(skipped: boolean): Promise<void> {
    const { check = true, available } = this.status ?? {}
    return this.#run(() =>
      api.setUpdateSettings(check, skipped ? (available?.version ?? null) : null),
    )
  }

  /** Download it, back the vault up, install it and start again. */
  async install(skipBackup = false): Promise<void> {
    this.error = null
    this.noBackup = null
    try {
      await api.updateInstall(skipBackup)
    } catch (e) {
      if (codeOf(e) === 'confirm_required') this.noBackup = errorMessage(e)
      else this.error = errorMessage(e)
    }
  }
}

export const updates = new UpdatesState()
