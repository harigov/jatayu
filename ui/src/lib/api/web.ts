import type { ItemId, KindId, SearchEngine, SearchRequest, SearchResult } from '../types'
import { call } from './transport'

export const webApi = {
  // ── Web search ─────────────────────────────────────────────────────
  //
  // A facility rather than a feature of one app. `lib/library/websearch.ts` wraps
  // these with debouncing, cancellation and a cache; prefer that over
  // calling them directly.

  /** Search the web. The general entry point; anything may call it. */
  webSearch: (request: SearchRequest) => call('webSearch', { request }),
  /** Which engine the web is searched with, and whether each key is set. */
  webSearchInfo: () => call('webSearchInfo', {}),
  /** Choose the engine, or store a key -- or forget one, given an empty one.
   *  What is left out stays as it is. */
  saveWebSearch: (change: { engine?: SearchEngine; braveKey?: string; exaKey?: string }) =>
    call('saveWebSearch', change),
  /** One search as `saveWebSearch` would leave things, on that engine and no
   *  other, with nothing kept: how many results came back, or why none could. */
  checkWebSearch: (change: { engine?: SearchEngine; braveKey?: string; exaKey?: string }) =>
    call('checkWebSearch', change),
  /** The sources a search can be run against, for the picker. */
  searchSources: () => call('searchSources', {}),
  /** Look a title up using whatever source a shelf prefers. */
  lookupMetadata: (kindId: KindId, query: string, limit?: number) =>
    call('lookupMetadata', { kindId, query, limit: limit ?? null }),
  /** Apply a chosen result to an item, downloading its cover on the way. */
  applyMetadata: (id: ItemId, result: SearchResult, overwrite: boolean) =>
    call('applyMetadata', { id, result, overwrite }),
  /**
   * Download a picture into the vault as a cover -- no more than 800 pixels
   * on its longer side, as a JPEG -- and return its blob id.
   *
   * Nothing in the interface ever loads a remote image directly: the content
   * security policy allows images from `'self'` and `jatayu:` and nowhere
   * else, so a cover has to come home before it can be drawn.
   */
  fetchImage: (url: string) => call('fetchImage', { url }),
  /**
   * What the video at `url` is: its name, who made it and its picture, asked
   * of YouTube once and kept in the vault. `lib/video/cards.svelte.ts` wraps
   * this, so that a video drawn in two places is asked about once.
   */
  videoCard: (url: string) => call('videoCard', { url }),
  /**
   * Make a picture already in the vault into a cover -- shrunk and stored as
   * a JPEG, the way `fetchImage` stores one -- and return the cover's blob
   * id, which is the same id when it was one already. For a file chosen off
   * the disk, which arrives through `putBlob` like any attachment.
   */
  shrinkCover: (blob: string) => call('shrinkCover', { blob }),
  /**
   * Make a picture already in the vault into one for the assistant -- the
   * right way up, no larger than a model is shown, and stripped of where it
   * was taken -- and return it as the attachment `sendMessage` takes. For a
   * file chosen, pasted or dropped into the composer, which arrives through
   * `putBlob` like any attachment. Rejects, with a sentence to show, a file
   * that is not a picture the assistant can be sent.
   */
  preparePicture: (blob: string, filename: string) => call('preparePicture', { blob, filename }),
  /**
   * Look for pictures of something: Bing, then Wikimedia Commons when Bing
   * has nothing. Addresses only; nothing is fetched or kept.
   */
  imageSearch: (query: string, limit?: number) =>
    call('imageSearch', { query, limit: limit ?? null }),
  /**
   * One picture, small, as a `data:` address a grid can draw -- fetched on a
   * cover's terms and kept nowhere. The webview cannot load the address
   * itself, for `fetchImage`'s reason.
   */
  imagePreview: (url: string) => call('imagePreview', { url }),

  // ── Weather ────────────────────────────────────────────────────────
  //
  // The Overview's Weather widget reads this directly -- see
  // `overview.svelte.ts` -- rather than through a wrapper the way
  // `lib/library/websearch.ts` wraps the search calls above, because the service
  // already caches a result per place for a few minutes; a second cache on
  // this side would just be two clocks to keep straight. `place` left out,
  // or blank, asks for the profile's own location; a vault with neither
  // answers with a `VaultError` coded `no_location` rather than a forecast
  // -- `overview.svelte.ts`'s `fetchWeather` is what tells that apart from
  // every other failure.
  weather: (place?: string) => call('weather', { place: place?.trim() || null }),
}
