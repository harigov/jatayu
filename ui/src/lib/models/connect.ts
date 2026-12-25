// Connecting an AI provider in one go: check it, point every kind of work it
// can do at it, keep its key, and turn the assistant on.
//
// The first run does this and nothing more; Settings → Models has a card for
// each kind of work. Both save through the same store and commands, and in the
// same order: the settings first, then the key, because a key is filed under
// the address its card points at *as saved*.

import { api } from '../api'
import { agent } from '../assistant/agent.svelte'
import { isLoopback } from '../assistant/agent'
import { errorCode } from '../accounts/oauth-catch'
import { errorMessage } from '../errors'
import type { MachineInfo, ModelChoice, ModelKind, ModelSettings } from '../types'
import { models } from './models.svelte'
import { connectOpenRouter } from './openrouter'
import {
  OLLAMA_URL,
  OPENROUTER_URL,
  PROVIDERS,
  SLOTS,
  applyPreset,
  blankSettings,
  canRunLocal,
  fillSlot,
  keyRefused,
  kindsServed,
  listEndpointOf,
  localDownloads,
  slotEndpoint,
  withLocal,
  type ProviderId,
  type SlotId,
} from './providers'

type Lists = Partial<Record<ModelKind, ModelChoice[]>>

export function labelOf(id: ProviderId): string {
  return id === 'local' ? 'Ollama' : (PROVIDERS.find((p) => p.id === id)?.label ?? 'The provider')
}

/** The vault's settings, to build on: a provider only takes the work it can do. */
async function current(): Promise<ModelSettings> {
  if (!models.settings) await models.refresh()
  const settings = models.settings
  if (!settings) throw new Error(models.error ?? 'Your model settings couldn’t be read.')
  // A plain copy: what the store holds is reactive, and this is changed freely.
  return JSON.parse(JSON.stringify(settings)) as ModelSettings
}

/**
 * The settings as they are, for connecting to build on. Each provider fills
 * only the work it can do, so the first run gives every choice the settings
 * from before any of them: a second then replaces the first, rather than
 * leaving it to sort the mail. Nothing is saved until the new one has
 * answered, so a wrong key costs nobody the provider that works.
 */
export const settingsNow = current

/** Every list `id` keeps for what it can do. One that can't be read is left
 *  out, and its card takes the names known by heart. */
async function readLists(id: ProviderId, key: string | null): Promise<Lists> {
  const kinds = kindsServed(id)
  const read = await Promise.allSettled(
    kinds.map((kind) => {
      const endpoint = listEndpointOf(id, kind)
      return endpoint ? api.listModels(kind, endpoint, key) : Promise.resolve([])
    }),
  )
  const lists: Lists = {}
  kinds.forEach((kind, i) => {
    const r = read[i]
    if (r?.status === 'fulfilled') lists[kind] = r.value
  })
  return lists
}

/** The assistant answers from here on: a provider is chosen for that. */
async function turnOn() {
  const settings = await api.agentSettings()
  await agent.saveSettings({ ...settings, enabled: true })
}

/** Use the models the server already has. */
export async function useServersModels() {
  await models.refresh()
  await turnOn()
}

/** OpenRouter lists its models to anybody, so a list that came back says
 *  nothing of the key: ask for the account, which only a good key can. Asked
 *  before the key is kept, so that a mistyped one never replaces one that
 *  works. */
async function checkRouterKey(key: string) {
  try {
    await api.openrouterAccount(key)
  } catch (e) {
    if (errorCode(e) === 'forbidden')
      throw new Error('OpenRouter didn’t accept that key. Check that you copied all of it.')
  }
}

/**
 * An OpenRouter key typed in place of signing in. With `base`, as in setup, it
 * is used like any provider's. Without, as in Settings, a model already at
 * OpenRouter keeps its choice and only the key changes, and the assistant is
 * left on or off as it was.
 */
export async function connectRouterKey(key: string, base: ModelSettings | null = null) {
  if (base) return connectKey('openrouter', key, base)
  const settings = await current()
  const at = SLOTS.find(({ id }) => slotEndpoint(settings, id)?.startsWith(OPENROUTER_URL))
  if (!at) return connectKey('openrouter', key, null, false)
  await checkRouterKey(key)
  await models.setKey(at.id, key)
}

/** Check `key` with its provider and use it for everything it can do, on top
 *  of `base` (`settingsNow`). */
export async function connectKey(
  id: ProviderId,
  key: string,
  base: ModelSettings | null = null,
  assistant = true,
) {
  const chat = listEndpointOf(id, 'chat')
  if (!chat) return
  // The check itself: the provider's own list, asked for with this key.
  let first: ModelChoice[]
  try {
    first = await api.listModels('chat', chat, key)
  } catch (e) {
    const message = errorMessage(e)
    throw new Error(
      keyRefused(message)
        ? `${labelOf(id)} didn’t accept that key. Check that you copied all of it.`
        : `Couldn’t reach ${labelOf(id)}. ${message}`,
    )
  }
  if (id === 'openrouter') await checkRouterKey(key)
  const lists: Lists = { ...(await readLists(id, key)), chat: first }
  const chosen = applyPreset(base ?? (await current()), id, lists)
  await models.save(chosen)
  for (const slot of PROVIDERS.find((p) => p.id === id)?.serves ?? []) {
    const endpoint = slotEndpoint(chosen, slot)
    if (endpoint && !isLoopback(endpoint)) await models.setKey(slot, key)
  }
  if (assistant) await turnOn()
}

/** Whether some other provider does `slot`'s work. */
function isElsewhere(settings: ModelSettings, slot: SlotId): boolean {
  const endpoint = slotEndpoint(settings, slot)
  return endpoint !== null && !endpoint.startsWith(OPENROUTER_URL)
}

/** Sign in at OpenRouter: the service fills the models that write, and this
 *  the ones that listen and speak, where OpenRouter lists any. What another
 *  provider was doing goes to OpenRouter, or back to what `base` had.
 *  `signIn` is how: by default the sheet that comes back by itself. */
export async function connectRouter(
  base: ModelSettings | null = null,
  signIn: () => Promise<unknown> = () => connectOpenRouter(),
) {
  await signIn()
  await models.refresh()
  // Signing in fills only what is empty.
  const signedIn = await current()
  if (SLOTS.some(({ id }) => isElsewhere(signedIn, id))) {
    await api.openrouterUseEverywhere()
    await models.refresh()
  }
  const before = await current()
  try {
    // With no key of its own given, the list is read with the one just kept.
    const lists: Lists = {}
    for (const kind of ['transcription', 'speech'] as ModelKind[])
      lists[kind] = await api.listModels(kind, OPENROUTER_URL).catch(() => [])
    let chosen = before
    if (base)
      for (const { id } of SLOTS)
        if (id !== 'medium' && isElsewhere(chosen, id)) chosen = { ...chosen, [id]: base[id] }
    if (!chosen.speech) chosen = fillSlot(chosen, 'speech', 'openrouter', lists)
    if (!chosen.voice) chosen = fillSlot(chosen, 'voice', 'openrouter', lists)
    if (chosen !== before) await models.save(chosen)
  } catch {
    // Listening and speaking are extras; what writes is connected.
  }
  await turnOn()
}

/** What stands between this computer and answering for itself. */
export type OllamaProblem = 'notRunning' | 'noModels'

/** Use Ollama on the computer that holds the vault, or say what is missing. */
export async function connectOllama(): Promise<OllamaProblem | null> {
  let list: ModelChoice[]
  try {
    list = await api.listModels('chat', OLLAMA_URL)
  } catch {
    return 'notRunning'
  }
  if (list.length === 0) return 'noModels'
  // Emptied first: "nothing leaves it" has to be true of every kind of work.
  await models.save(applyPreset(blankSettings(await current()), 'local', { chat: list }))
  await turnOn()
  return null
}

/** What the provider left undone that this computer can do, and what it takes. */
export interface OnThisComputer {
  slots: SlotId[]
  bytes: number
}

const CAN_FILL: SlotId[] = ['speech', 'voice']

/** Listening and speaking, when the provider does neither and this computer
 *  can. Pictures are left to Settings: they want a graphics card and gigabytes. */
export async function leftForThisComputer(): Promise<OnThisComputer | null> {
  const settings = await current()
  const caps = capsOf()
  const slots = CAN_FILL.filter(
    (slot) => !settings[slot as 'speech'] && canRunLocal(slot, caps, null),
  )
  if (slots.length === 0) return null
  const wanted = downloadsFor(settings, slots, null)
  await Promise.all([models.refreshSpeech(), models.refreshVoice()])
  const known = [...models.speech, ...models.voiceModels]
  const bytes = wanted
    .map((d) => known.find((m) => m.id === d.id))
    .reduce((sum, m) => sum + (m && !m.installed ? m.bytes : 0), 0)
  return { slots, bytes }
}

/** Have this computer listen and speak, and fetch what it needs meanwhile. */
export async function runOnThisComputer(slots: SlotId[]) {
  const settings = await current()
  const wanted = downloadsFor(settings, slots, null)
  await models.save(filled(settings, slots, null))
  for (const d of wanted) {
    if (d.kind === 'speech') await models.downloadSpeech(d.id)
    else if (d.kind === 'voice') await models.downloadVoice(d.id)
  }
}

function capsOf() {
  return {
    decisions: models.localDecisions,
    speech: models.localSpeech,
    voice: models.localVoice,
  }
}

function filled(settings: ModelSettings, slots: SlotId[], machine: MachineInfo | null) {
  return slots.reduce((s, slot) => withLocal(s, slot, capsOf(), machine), settings)
}

/** The downloads `slots` add, not the ones the settings already ask for. */
function downloadsFor(settings: ModelSettings, slots: SlotId[], machine: MachineInfo | null) {
  const before = new Set(localDownloads(settings).map((d) => d.id))
  return localDownloads(filled(settings, slots, machine)).filter((d) => !before.has(d.id))
}
