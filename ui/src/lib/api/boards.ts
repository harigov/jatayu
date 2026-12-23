import type { BoardCard, BoardId, BoardPage, Boards } from '../types'
import { call } from './transport'

export const boardsApi = {
  // ── Pages of cards: the Overview and the apps' own pages ─────────────
  boards: (): Promise<Boards> => call('boards', {}),
  saveBoard: (
    board: BoardId,
    cards: BoardCard[],
    introduced?: string[] | null,
  ): Promise<BoardPage> => call('saveBoard', { board, cards, introduced: introduced ?? null }),
  resetBoard: (board: BoardId): Promise<void> => call('resetBoard', { board }),
}
