// A restore from a backup, for as long as it goes on.
//
// It can take an hour, and the window locks itself in fifteen minutes. So the
// restore is kept here and not by its screen (`onboarding/Restore.svelte`):
// the screen can go and come back, and the vault that is open is only ever
// swapped by somebody looking at it. What opens the copy is not kept here --
// a password does not outlive the screen it was typed on.

import { api } from '../api'
import { errorMessage } from '../errors'
import type { BackupProgress, BroughtBack, Destination } from '../types'
import { app } from '../state.svelte'
import { notify } from '../ui/notify.svelte'
import { sentence } from './backup'

/** Where to start: at a copy at this place, or at "where are they?". */
export type RestoreFrom = { destination: Destination; snapshot: string | null } | null

class Restores {
  /** The screen over the window, opened from Settings. `null` when it isn't. */
  shown = $state<{ from: RestoreFrom } | null>(null)
  running = $state(false)
  stopping = $state(false)
  progress = $state<BackupProgress | null>(null)
  /** Whole, and not opened: nobody was looking when it finished. */
  ready = $state<BroughtBack | null>(null)
  /** Why the last one failed, if nobody was looking. */
  failed = $state<string | null>(null)

  constructor() {
    // Behind the lock screen a restore goes on, and its screen is there again
    // afterwards. One not started yet is somebody's typing, and goes.
    app.onLock(() => {
      if (!this.running && !this.ready) this.shown = null
    })
  }

  show(from: RestoreFrom) {
    // Said already, when it happened.
    if (!this.shown) this.failed = null
    this.shown = { from }
  }

  close() {
    this.shown = null
    this.ready = null
    this.failed = null
  }

  /** Copy the vault down. Settles when it has, or was stopped, or failed. */
  async run(opts: Parameters<typeof api.restoreBackup>[0]): Promise<BroughtBack> {
    this.running = true
    this.stopping = false
    this.progress = null
    this.failed = null
    const poll = setInterval(() => {
      api.restoreProgress().then(
        (p) => (this.progress = p ?? this.progress),
        () => {},
      )
    }, 500)
    try {
      return await api.restoreBackup(opts)
    } finally {
      clearInterval(poll)
      this.running = false
    }
  }

  stop() {
    this.stopping = true
    void api.cancelRestore()
  }

  /** It finished with nobody looking: wait to be asked before opening it. */
  finishedUnseen(back: BroughtBack) {
    this.ready = back
    if (this.shown) return
    notify.success('Your restored vault is ready', {
      timeout: null,
      action: { label: 'Open…', run: () => this.show(null) },
    })
  }

  failedUnseen(e: unknown) {
    this.failed = `Couldn’t restore it. ${sentence(errorMessage(e))}`
    if (this.shown) return
    notify.error('Your vault wasn’t restored', { body: sentence(errorMessage(e)), timeout: null })
  }
}

export const restores = new Restores()
