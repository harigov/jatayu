import type { BoardCard, BoardId, BoardPage } from '../types'
import { call } from './transport'

export const boardsApi = {
  // ── Pages of cards: the Overview and the apps' own pages ─────────────
  saveBoard: (
    board: BoardId,
    cards: BoardCard[],
    introduced?: string[] | null,
  ): Promise<BoardPage> => call('saveBoard', { board, cards, introduced: introduced ?? null }),
}
