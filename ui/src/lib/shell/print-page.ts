// A page to print, as a document of its own. Pure, so it can be checked
// without a window.

import { escapeHtml } from '../editor/markdown'

export interface Printable {
  title: string
  /** HTML this app rendered itself, with nothing in it that runs. */
  body: string
}

/** `doc` as a whole document, styled by `css`, that can load nothing. */
export function printPage(doc: Printable, css: string): string {
  return (
    '<!doctype html><html><head><meta charset="utf-8">' +
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">` +
    `<title>${escapeHtml(doc.title)}</title><style>${css}</style></head>` +
    `<body><div id="print-root">${doc.body}</div></body></html>`
  )
}
