import type {
  DraftedSession,
  HowTo,
  LinkCard,
  SavedSession,
  SavedSessionId,
  SessionLook,
  SessionsOverview,
  Sitting,
  SittingFrom,
  SittingId,
  StampedAct,
  SuggestedChange,
  TodayChange,
} from '../types'
import { call } from './transport'

export const sittingsApi = {
  // ── Sessions done step by step ───────────────────────────────────────
  sessionsOverview: (): Promise<SessionsOverview> => call('sessionsOverview', {}),
  /** What starting it would be, without starting it. */
  previewSitting: (from: SittingFrom): Promise<Sitting> => call('previewSitting', { from }),
  startSitting: (from: SittingFrom, change: TodayChange | null = null): Promise<Sitting> =>
    call('startSitting', { from, change }),
  sitting: (id: SittingId): Promise<Sitting> => call('sitting', { id }),
  /** Acts it has had before do nothing, so sending them again is safe. */
  actOnSitting: (id: SittingId, acts: StampedAct[]): Promise<Sitting> =>
    call('actOnSitting', { id, acts }),
  savedSessions: (): Promise<SavedSession[]> => call('savedSessions', {}),
  /** One with an id, not saved yet. */
  newSavedSession: (name: string, look: SessionLook): Promise<SavedSession> =>
    call('newSavedSession', { name, look }),
  saveSavedSession: (session: SavedSession): Promise<SavedSession> =>
    call('saveSavedSession', { session }),
  deleteSavedSession: (id: SavedSessionId): Promise<void> => call('deleteSavedSession', { id }),
  /** A list drawn up from a few words by a small model. */
  draftSession: (text: string): Promise<DraftedSession> => call('draftSession', { text }),
  /** What some words about today come to, for one under way or one about to
   *  be started. */
  suggestToday: (
    text: string,
    from: SittingFrom | null = null,
    id: SittingId | null = null,
  ): Promise<SuggestedChange> => call('suggestToday', { text, from, id }),
  /** How a step is done, from what is kept: nobody is asked. `exercise` is its
   *  id, '' for one with none, and null for a step that is no exercise. */
  howTo: (what: string, exercise: string | null = null): Promise<HowTo> =>
    call('howTo', { what, exercise }),
  /** A video of it, looked for on YouTube: only on a press. */
  howToVideo: (what: string, exercise: string | null = null, another = false): Promise<LinkCard> =>
    call('howToVideo', { what, exercise, another }),
}
