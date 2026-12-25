// The mock backend's pages of cards: `jatayu_service::domains::boards`,
// standing in for the vault's one record of every arranged page. The Rust is
// the authority (`jatayu_core::board`); this keeps what the interface saved,
// in memory, so arranging a page in a browser behaves as it does in the app.
// A page never saved is absent, and the interface draws its default.
//
// And the custom cards. The cleaning is `jatayu_mail::custom_card`'s, which is
// Rust: what stands in for it here takes out the plainest of what a card may
// not hold and says so, enough to see the editor say it. The frame would run
// none of it either way.

import type {
  BoardCard,
  BoardId,
  BoardPage,
  Boards,
  CustomCard,
  CustomCardDrawn,
  CustomCardTry,
} from '../types'
import { mockTrashed } from './mock-trash'

export const MOCK_BOARD_COMMANDS: ReadonlySet<string> = new Set([
  'boards',
  'save_board',
  'reset_board',
  'custom_cards',
  'save_custom_card',
  'delete_custom_card',
  'draw_custom_card',
])

let pages: Boards = {}

let cards: CustomCard[] = []
let made = 0

function draw(html: string): CustomCardTry {
  const problems: string[] = []
  const styles: string[] = []
  const body = html
    .replace(/<style\b[^>]*>([\s\S]*?)(?:<\/style>|$)/gi, (_, css: string) => {
      styles.push(css.trim())
      return ''
    })
    .replace(/<script[\s\S]*?(<\/script>|$)/gi, () => {
      problems.push('Scripts do not run in a card, so they were left out.')
      return ''
    })
    .replace(/<\/?a\b[^>]*>/gi, (tag) => {
      if (tag[1] !== '/')
        problems.push('Nothing in a card can be pressed, so the link was left out.')
      return ''
    })
  return { body, style: styles.join('\n'), problems: [...new Set(problems)] }
}

function drawn(card: CustomCard): CustomCardDrawn {
  const { body, style } = draw(card.html)
  return { card: { ...card }, body, style }
}

/** Take a card off every page, as deleting it does. */
function takeOff(id: string) {
  for (const page of Object.values(pages) as BoardPage[]) {
    page.cards = page.cards.filter((c) => !(c.type === 'custom' && c.subject === id))
  }
}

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
    case 'custom_cards':
      return cards.map(drawn)
    case 'save_custom_card': {
      const now = new Date().toISOString()
      const was = cards.find((c) => c.id === args.id)
      const card: CustomCard = {
        id: was?.id ?? `018f0000-0000-7000-8000-${String(++made).padStart(12, '0')}`,
        name: String(args.name),
        html: String(args.html),
        heading: args.heading === true,
        createdAt: was?.createdAt ?? now,
        updatedAt: now,
      }
      cards = was ? cards.map((c) => (c.id === card.id ? card : c)) : [...cards, card]
      return drawn(card)
    }
    case 'delete_custom_card': {
      const card = cards.find((c) => c.id === args.id)
      if (!card) return null
      cards = cards.filter((c) => c.id !== card.id)
      takeOff(card.id)
      mockTrashed({ kind: 'customCard', recordId: card.id, title: card.name }, () => {
        cards = [...cards, card]
      })
      return null
    }
    case 'draw_custom_card':
      return draw(String(args.html))
    default:
      throw new Error(`mock-boards does not answer ${cmd}`)
  }
}
