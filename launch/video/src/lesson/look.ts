// How a lesson looks: Paper, as the app does for somebody new
// (docs/plans/design-language.md). The film is midnight and gold; these are
// ink on paper.
export const ink = {
  fg: '#1f1d1a',
  muted: '#57534c',
  subtle: '#726d65',
  paper: '#fffefd',
  frame: '#f6f5f2',
  sunken: '#efede8',
  border: 'rgba(40,34,24,0.10)',
  strong: 'rgba(40,34,24,0.18)',
  gold: '#e5a52c',
  goldInk: '#b47b0a',
}
/** An app's own colour, as Paper draws it. */
export const hueOf = (h: number, l = 0.62, c = 0.125) => `oklch(${l} ${c} ${h})`

export const face = '"Inter Film", "Inter", system-ui, sans-serif'

/** The app's window in the frame. Captures are 1280x800 at 2.25. */
export const WIN = { x: 200, y: 96, w: 1520, h: 950, r: 16 }
