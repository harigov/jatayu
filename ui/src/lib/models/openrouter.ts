// Connecting OpenRouter in one tap: the person signs in at openrouter.ai, the
// app catches where the browser comes back to, and the service trades the code
// for an API key and fills the model tiers with it.
//
// It rides the same redirect catcher the mail and calendar sign-ins use
// (`oauth-catch.ts`), so it works wherever the app can catch a redirect -- the
// desktop and phone apps -- and nowhere else: a plain browser has no loopback
// of its own to be sent back to, and there the person pastes a key instead.
//
// OpenRouter's bot check can refuse the sheet a phone app opens, so there are
// two ways on: its own code, copied from the person's browser, or an API key.
// See "OpenRouter in one tap" in docs/plans/phone-own-vault.md.

import { api } from '../api'
import {
  canCatch,
  errorCode,
  oauthCatchBegin,
  oauthCatchCancel,
  oauthCatchWait,
  oauthOpen,
} from '../accounts/oauth-catch'
import { openExternal } from '../shell/open-external'
import type { OpenRouterConnected } from '../types'

/** Where somebody adds credit to their OpenRouter account. */
export const OPENROUTER_CREDITS_URL = 'https://openrouter.ai/settings/credits'

/** Where somebody makes a key, when signing in does not work for them. */
export const OPENROUTER_KEYS_URL = 'https://openrouter.ai/keys'

/** Why Jatayu never offers or accepts these: said wherever OpenRouter is. */
export const OPENROUTER_PRIVACY =
  'OpenRouter is one account for many AI providers. Jatayu asks it to use only ones that say they don’t collect your data.'

/** Whether this shell can catch the redirect (the desktop and phone apps can; a browser can't). */
export async function canConnectOpenRouter(): Promise<boolean> {
  return canCatch()
}

/**
 * Why a model id may not be used through OpenRouter, or `null` when it may.
 * `:free` variants are paid for with the person's data and `:batch` ones are
 * not for chat; the service refuses both, and this says so before it has to.
 */
export function openRouterModelRefusal(model: string): string | null {
  const id = model.trim().toLowerCase()
  if (id.endsWith(':free') || id.endsWith(':batch')) {
    return 'Jatayu can’t use models ending in :free or :batch. Free models are paid for with your data.'
  }
  return null
}

/** A plain sentence for what went wrong. */
function plainly(e: unknown): Error {
  if (errorCode(e) === 'cancelled') return new Error('Sign-in was closed before it finished.')
  const message = e instanceof Error ? e.message : typeof e === 'string' ? e : ''
  return new Error(message || 'Can’t connect to OpenRouter. Try again.')
}

/**
 * A sign-in stopped because the person chose another way to connect. It has no
 * words, so a screen that shows what went wrong shows nothing for it.
 */
export class SignInSetAside extends Error {
  constructor() {
    super('')
    this.name = 'SignInSetAside'
  }
}

/** What a sign-in asks of the shell and the service; a test passes its own. */
export interface SignInSteps {
  catchBegin: typeof oauthCatchBegin
  open: typeof oauthOpen
  wait: typeof oauthCatchWait
  cancel: typeof oauthCatchCancel
  begin: (callback: string) => Promise<{ url: string }>
  finish: (state: string, code: string) => Promise<OpenRouterConnected>
}

const STEPS: SignInSteps = {
  catchBegin: oauthCatchBegin,
  open: oauthOpen,
  wait: oauthCatchWait,
  cancel: oauthCatchCancel,
  begin: (callback) => api.openrouterConnectBegin(callback),
  finish: (state, code) => api.openrouterConnectFinish(state, code),
}

interface Attempt {
  catchId: string | null
  setAside: boolean
  cancel: SignInSteps['cancel']
  /** Settles when the attempt is over: true when it connected nothing. */
  ended: Promise<boolean>
}

/** The sign-in being waited on, so that choosing another way can stop it. */
let current: Attempt | null = null

/**
 * Connect OpenRouter: the person signs in at openrouter.ai, and the key comes
 * back here. Resolves with the tiers that were filled; rejects with a message
 * fit to show (the catch is always cancelled on a failure).
 */
export function connectOpenRouter(steps: SignInSteps = STEPS): Promise<OpenRouterConnected> {
  const attempt: Attempt = {
    catchId: null,
    setAside: false,
    cancel: steps.cancel,
    ended: Promise.resolve(true),
  }
  current = attempt
  const run = catchSignIn(attempt, steps)
  attempt.ended = run.then(
    () => false,
    () => true,
  )
  return run
}

async function catchSignIn(attempt: Attempt, steps: SignInSteps): Promise<OpenRouterConnected> {
  // Looked at after every step, so that nothing finishes once it is set aside.
  const stillWanted = () => {
    if (attempt.setAside) throw new SignInSetAside()
  }
  try {
    const begun = await steps.catchBegin()
    attempt.catchId = begun.catchId
    stillWanted()
    const started = await steps.begin(begun.redirect)
    stillWanted()
    await steps.open(begun.catchId, started.url)
    stillWanted()
    const got = await steps.wait(begun.catchId, started.url)
    stillWanted()
    return await steps.finish(got.state, got.code)
  } catch (e) {
    if (attempt.catchId) void steps.cancel(attempt.catchId).catch(() => {})
    throw attempt.setAside ? new SignInSetAside() : plainly(e)
  }
}

/**
 * Stop waiting on the sign-in, before another way of connecting starts.
 * Answers false when it had already got its code and connected, so that there
 * is nothing left to start.
 */
export async function stopOpenRouterSignIn(): Promise<boolean> {
  const attempt = current
  if (!attempt) return true
  attempt.setAside = true
  if (attempt.catchId) await attempt.cancel(attempt.catchId).catch(() => {})
  const stopped = await attempt.ended
  if (current === attempt) current = null
  return stopped
}

/**
 * Start a sign-in in the person's own browser, where OpenRouter shows a code
 * to copy rather than coming back here. `opened` is false when no browser
 * could be opened, and the address then has to be copied.
 */
export async function beginOpenRouterInBrowser(): Promise<{
  state: string
  url: string
  opened: boolean
}> {
  // Nothing is sent back, so no address to come back to is given.
  const started = await api.openrouterConnectBegin()
  const opened = await openExternal(started.url)
  return { state: started.state, url: started.url, opened }
}

/** The code in what was pasted: by itself, or inside an address. */
export function pastedCode(text: string): string {
  const trimmed = text.trim()
  const q = trimmed.indexOf('?')
  const query = (q >= 0 ? trimmed.slice(q + 1) : trimmed).split('#')[0] ?? ''
  return new URLSearchParams(query).get('code') || trimmed
}

/** Finish a sign-in from the person's own browser with the code they pasted. */
export function finishOpenRouterWithCode(
  state: string,
  text: string,
): Promise<OpenRouterConnected> {
  return api.openrouterConnectFinish(state, pastedCode(text))
}
