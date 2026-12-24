// Connecting OpenRouter in one tap: the person signs in at openrouter.ai, the
// app catches where the browser comes back to, and the service trades the code
// for an API key and fills the model tiers with it.
//
// It rides the same redirect catcher the mail and calendar sign-ins use
// (`oauth-catch.ts`), so it works wherever the app can catch a redirect -- the
// desktop and phone apps -- and nowhere else: a plain browser has no loopback
// of its own to be sent back to, and there the person pastes a key instead.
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
import type { OpenRouterConnected } from '../types'

/** Where somebody adds credit to their OpenRouter account. */
export const OPENROUTER_CREDITS_URL = 'https://openrouter.ai/settings/credits'

/** Why Jatayu never offers or accepts these: said wherever OpenRouter is. */
export const OPENROUTER_PRIVACY =
  'Jatayu never sends to OpenRouter providers that keep or train on your data.'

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
    return 'Jatayu does not use :free or :batch models. Free models are paid for with your data, and Jatayu never sends to OpenRouter providers that keep or train on it.'
  }
  return null
}

/** A plain sentence for what went wrong. */
function plainly(e: unknown): Error {
  if (errorCode(e) === 'cancelled') return new Error('The sign-in was cancelled.')
  const message = e instanceof Error ? e.message : typeof e === 'string' ? e : ''
  return new Error(message || 'OpenRouter could not be connected. Try again.')
}

/**
 * Connect OpenRouter: the person signs in at openrouter.ai, and the key comes
 * back here. Resolves with the tiers that were filled; rejects with a message
 * fit to show (the catch is always cancelled on a failure).
 */
export async function connectOpenRouter(): Promise<OpenRouterConnected> {
  let catchId: string | null = null
  try {
    const begun = await oauthCatchBegin()
    catchId = begun.catchId
    const started = await api.openrouterConnectBegin(begun.redirect)
    await oauthOpen(catchId, started.url)
    const got = await oauthCatchWait(catchId, started.url)
    return await api.openrouterConnectFinish(got.state, got.code)
  } catch (e) {
    if (catchId) void oauthCatchCancel(catchId).catch(() => {})
    throw plainly(e)
  }
}
