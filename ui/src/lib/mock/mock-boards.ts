// The mock backend's pages of cards: `jatayu_service::domains::boards`,
// standing in for the vault's one record of every arranged page. The Rust is
// the authority (`jatayu_core::board`); this keeps what the interface saved,
// in memory, so arranging a page in a browser behaves as it does in the app.
// A page never saved is absent, and the interface draws its default.

import type { BoardCard, BoardId, BoardPage, Boards } from '../types'

export const MOCK_BOARD_COMMANDS: ReadonlySet<string> = new Set([
  'boards',
  'save_board',
  'reset_board',
])

let pages: Boards = {}

export function mockBoards(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'boards':
      return structuredClone(pages)
    case 'save_board': {
      const board = args.board as BoardId
      const introduced =
        (args.introduced as string[] | null | undefined) ?? pages[board]?.introduced
      const page: BoardPage = {
        cards: structuredClone(args.cards as BoardCard[]),
        introduced: [...(introduced ?? [])],
        updatedAt: new Date().toISOString(),
      }
      pages = { ...pages, [board]: page }
      return structuredClone(page)
    }
    case 'reset_board': {
      const next = { ...pages }
      delete next[args.board as BoardId]
      pages = next
      return null
    }
    default:
      throw new Error(`mock-boards does not answer ${cmd}`)
  }
}
