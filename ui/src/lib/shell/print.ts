// Printing something the app rendered. A computer and a browser print from the
// window itself: the page goes into `#print-root`, and on paper that is all
// there is (app.css). A phone makes a PDF of it and opens the share sheet,
// which is where a phone prints from.

import printCss from '../../styles/print.css?raw'
import { api, mobileShell } from '../api'
import { app } from '../state.svelte'
import { printPage, type Printable } from './print-page'

function clear() {
  document.getElementById('print-root')?.remove()
}

let clearsOnLock = false

export async function printDocument(doc: Printable): Promise<void> {
  if (mobileShell) {
    await api.sharePageAsPdf(doc.title, printPage(doc, printCss))
    return
  }
  if (!clearsOnLock) {
    clearsOnLock = true
    app.onLock(clear)
  }
  // Left in place afterwards: a Mac's print sheet reads the page after
  // `print` has returned.
  clear()
  const root = document.createElement('div')
  root.id = 'print-root'
  root.innerHTML = doc.body
  document.body.append(root)
  window.print()
}
