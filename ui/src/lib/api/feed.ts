import { call } from './transport'
import type {
  ConsumedQuery,
  ConsumptionId,
  ContentRef,
  DeletedStories,
  FeedSettings,
  FileId,
  MailCategory,
  NewSource,
  NewsCategorySuggestion,
  NewsSource,
  NewsSourceId,
  ProgressReport,
  QueueEntryId,
  QueuePlace,
  StoryId,
  StoryQuery,
} from '../types'

export const feedApi = {
  // ── The Feed ─────────────────────────────────────────────────────────
  //
  // What somebody follows, and the stories it brings. "Feed" is the app and
  // `news` is the domain -- `feed` already meant a subscribed calendar in the
  // Rust -- so the wire names say news and these say what the screen does.
  // Available only when `status.capabilities.news` is true. A story's body is
  // not a command: it is served at `jatayu://news/body/{id}`, which
  // `feed.svelte.ts` fetches the way `mailview.ts` fetches a message. With
  // `?part=notes|transcript|summary` it is one document of the story's pane
  // (the tabs of `StoryTabs.svelte`) instead of the whole body.

  newsSources: () => call('listNewsSources', {}),
  /** Every feed at, or advertised by, an address somebody pasted. */
  discoverFeeds: (url: string) => call('discoverFeeds', { url }),
  addNewsSource: (source: NewSource) => call('addNewsSource', { source }),
  saveNewsSource: (source: NewsSource) => call('saveNewsSource', { source }),
  /** Unfollows, and takes the source's stories with it. */
  deleteNewsSource: (id: NewsSourceId) => call('deleteNewsSource', { id }),
  /** Stop getting each of these: a newsletter's sender is asked to take you
   *  off the list and it leaves the Feed; a feed or podcast is unfollowed. */
  unsubscribeNewsSources: (ids: NewsSourceId[]) => call('unsubscribeNewsSources', { ids }),
  /** These are not newsletters: turned down and out of the Feed, and with
   *  `category` their mail moves there in Mail. */
  markNotNewsletters: (ids: NewsSourceId[], category: MailCategory | null) =>
    call('markNotNewsletters', { ids, category }),
  /** Unfollow several feeds at once, each as `deleteNewsSource` does one. */
  deleteNewsSources: (ids: NewsSourceId[]) => call('deleteNewsSources', { ids }),
  /** Ask the decision model what each newsletter is, from a sample of its issues. */
  suggestNewsCategories: (ids: NewsSourceId[]): Promise<NewsCategorySuggestion[]> =>
    call('suggestNewsCategories', { ids }),
  /** Delete stories so a refresh does not bring them back; a newsletter's email stays in Mail. */
  deleteStories: (ids: StoryId[]): Promise<DeletedStories> => call('deleteStories', { ids }),
  /** Delete every story of these sources (all of them when none are named). */
  clearNewsStories: (sources: NewsSourceId[], keepSaved: boolean): Promise<DeletedStories> =>
    call('clearNewsStories', { sources, keepSaved }),

  stories: (query: StoryQuery) => call('listStories', { query }),
  story: (id: StoryId) => call('getStory', { id }),
  markStoriesRead: (ids: StoryId[], read: boolean) => call('markStoriesRead', { ids, read }),
  /**
   * Everything published up to `upTo` in these sources, read. Answers the
   * ids it changed, which is what makes an undo possible: marking them
   * unread again touches exactly those and nothing that was read already.
   */
  markAllStoriesRead: (sources: NewsSourceId[], upTo: string) =>
    call('markAllStoriesRead', { sources, upTo }),
  saveStories: (ids: StoryId[], saved: boolean) => call('saveStories', { ids, saved }),
  /** Ask the network: one source, or every source when `null`. */
  refreshNews: (source: NewsSourceId | null = null) => call('refreshNews', { source }),
  /** Fetch and extract the linked article, keeping it as the story's body. */
  fetchFullArticle: (id: StoryId) => call('fetchFullArticle', { id }),
  /** Writes an Articles item first and enriches it after, as the library does. */
  addStoryToLibrary: (id: StoryId) => call('addStoryToLibrary', { id }),
  importOpml: (xml: string) => call('importOpml', { xml }),
  exportOpml: () => call('exportOpml', {}),
  /** Who sent newsletters to this vault's inboxes over the last `days`. */
  newsletterSenders: (days: number) => call('newsletterSenders', { days }),

  // ── The Feed: podcasts, Up Next, and what was read and heard ─────────
  //
  // See `docs/plans/podcasts.md`. The directory is read over the service's
  // public client, never the person's network; downloads put an episode in
  // the files folder; Up Next, progress and the consumption record are
  // `upnext.svelte.ts`'s and `player.svelte.ts`'s to call.

  searchPodcasts: (query: string, limit?: number | null) =>
    call('searchPodcasts', { query, limit }),
  /** The charts, or a genre's; `genre` is a `PodcastGenre.id`. */
  topPodcasts: (genre?: number | null, limit?: number | null) =>
    call('topPodcasts', { genre, limit }),
  podcastGenres: () => call('podcastGenres', {}),
  /** Feeds by name -- RSS search, not podcasts. */
  searchFeeds: (query: string, limit?: number | null) => call('searchFeeds', { query, limit }),

  /** Ask for an episode's file in the files folder. Answers before it is there. */
  downloadEpisode: (id: StoryId) => call('downloadEpisode', { id }),
  cancelDownload: (id: StoryId) => call('cancelDownload', { id }),
  /** Move a downloaded episode's file to the files trash. */
  removeEpisodeDownload: (id: StoryId) => call('removeEpisodeDownload', { id }),
  /** Episodes downloading, waiting, or failed. */
  listDownloads: () => call('listDownloads', {}),

  listQueue: () => call('listQueue', {}),
  addToQueue: (what: ContentRef, place?: QueuePlace) => call('addToQueue', { what, place }),
  removeFromQueue: (ids: QueueEntryId[]) => call('removeFromQueue', { ids }),
  /** Just before `before`, or to the end. */
  moveInQueue: (id: QueueEntryId, before?: QueueEntryId | null) =>
    call('moveInQueue', { id, before }),

  recordProgress: (progress: ProgressReport) => call('recordProgress', { progress }),
  transcribeEpisode: (id: StoryId) => call('transcribeEpisode', { id }),
  transcribeFile: (id: FileId) => call('transcribeFile', { id }),
  writeArticle: (id: StoryId) => call('writeArticle', { id }),
  /** Find an episode's topics and ads now, or again: chapters first, else the Small model. */
  findTopics: (id: StoryId) => call('findTopics', { id }),
  /** Queue a summary of an article, kept in Files and linked as the story's `files.summary`. */
  summarizeStory: (id: StoryId) => call('summarizeStory', { id }),
  renderStoryAudio: (id: StoryId) => call('renderStoryAudio', { id }),
  listeningWork: () => call('listeningWork', {}),
  getConsumption: (what: ContentRef) => call('getConsumption', { what }),
  listConsumed: (query: ConsumedQuery) => call('listConsumed', { query }),
  forgetConsumption: (id: ConsumptionId) => call('forgetConsumption', { id }),

  feedSettings: () => call('feedSettings', {}),
  saveFeedSettings: (settings: FeedSettings) => call('saveFeedSettings', { settings }),
  recommended: (limit?: number | null) => call('recommended', { limit }),
  inProgress: (limit?: number | null) => call('inProgress', { limit }),
  storiesForMe: (query: StoryQuery, limit?: number | null) =>
    call('storiesForMe', { query, limit }),
  suggestCriteria: () => call('suggestCriteria', {}),
  answerSuggestion: (id: string, accept: boolean) => call('answerSuggestion', { id, accept }),
  setSourceLean: (source: NewsSourceId, lean: number) => call('setSourceLean', { source, lean }),
  rankingStatus: () => call('rankingStatus', {}),
  /** Forget every rank and start again; answers before it is done. */
  rerank: () => call('rerank', {}),
}
