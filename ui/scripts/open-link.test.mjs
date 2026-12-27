// Where a pressed link goes: what a `mailto:` address may put in a new
// message, and what a browser tab does with a link it cannot open.
//
// The address can be a stranger's, so what matters is what is left out of the
// message and that nothing in it becomes markup.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: new URL('http://localhost/'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [mailto, external, link],
  close,
} = await load(
  ['/src/lib/mail/mailto.ts', '/src/lib/shell/open-external.ts', '/src/lib/shell/open-link.ts'],
  { svelte: true },
)
const { mailtoContent } = mailto
const { openExternal } = external

try {
  assert.equal(mailtoContent('https://example.com'), null)
  assert.deepEqual(mailtoContent('mailto:'), {})

  assert.deepEqual(
    mailtoContent('mailto:ana@example.com,bo@example.com?to=cy@example.com&cc=di@example.com'),
    {
      to: [
        { name: '', email: 'ana@example.com' },
        { name: '', email: 'bo@example.com' },
        { name: '', email: 'cy@example.com' },
      ],
      cc: [{ name: '', email: 'di@example.com' }],
    },
  )
  assert.deepEqual(mailtoContent('MAILTO:Ana%20Diaz%20%3Cana+news@example.com%3E').to, [
    { name: 'Ana Diaz', email: 'ana+news@example.com' },
  ])

  assert.deepEqual(
    mailtoContent('mailto:a@b.co?subject=1+1%20%26%202&body=%3Cimg%20src%3Dx%3E%0D%0A%0D%0ABye'),
    {
      to: [{ name: '', email: 'a@b.co' }],
      subject: '1+1 & 2',
      bodyHtml: '<p>&lt;img src=x&gt;</p><p></p><p>Bye</p>',
    },
  )
  assert.deepEqual(
    mailtoContent('mailto:a@b.co?bcc=x@y.co&attach=/etc/passwd&from=z@y.co'),
    { to: [{ name: '', email: 'a@b.co' }] },
    'nothing the person cannot see is taken',
  )
  assert.equal(mailtoContent('mailto:a@b.co?subject=100%').subject, '100%', 'a bad escape is kept')

  // A browser tab: an answer of no is a blocked popup, and only that.
  const opened = []
  let tab = {}
  globalThis.open = (url) => {
    opened.push(url)
    return tab
  }
  assert.equal(await openExternal('https://example.com/'), true)
  assert.equal(tab.opener, null, 'the site is not handed this page')
  tab = null
  assert.equal(await openExternal('https://example.com/'), false)

  const pressed = []
  globalThis.document.createElement = () => ({
    click() {
      pressed.push(this.href)
    },
  })
  assert.equal(await openExternal('mailto:a@b.co'), true)
  assert.deepEqual(pressed, ['mailto:a@b.co'])
  assert.equal(opened.length, 2, 'an email address leaves no blank tab behind')

  // An address in mail being written is pressed to be edited, not written to.
  let follow
  globalThis.document.addEventListener = (_, handler) => (follow = handler)
  link.followLinks()
  let prevented = false
  const anchor = {
    getAttribute: () => 'mailto:me@b.co',
    closest: (selector) => (selector === '[data-writing-mail]' ? {} : null),
  }
  follow({
    button: 0,
    defaultPrevented: false,
    target: { closest: () => anchor },
    preventDefault: () => (prevented = true),
  })
  await new Promise((r) => setTimeout(r, 50))
  assert.equal(prevented, true, 'the system is not handed it either')
  assert.deepEqual(pressed, ['mailto:a@b.co'], 'and nothing is opened')

  console.log('open-link: all checks passed')
} finally {
  await close()
}
