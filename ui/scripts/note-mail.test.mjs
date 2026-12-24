// A note written as Mail's editor takes it (`lib/notes/note-mail.ts`).
import { load, makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const { module: m, close } = await load('/src/lib/notes/note-mail.ts')

const t = (text, ...marks) => ({ type: 'text', text, ...(marks.length ? { marks } : {}) })
const p = (...content) => ({ type: 'paragraph', content })
const doc = (...content) => ({ type: 'doc', content })

// A line to a paragraph, an empty line between paragraphs, none after a heading.
check(
  'paragraphs and a heading',
  m.noteToMailHtml(
    doc(
      { type: 'heading', attrs: { level: 2 }, content: [t('Plan')] },
      p(t('One')),
      p(t('Two'), { type: 'hardBreak' }, t('three')),
    ),
  ),
  '<p><strong>Plan</strong></p><p>One</p><p></p><p>Two<br>three</p>',
)

// Text is escaped, marks nest, links keep only what the editor allows.
check(
  'marks and escaping',
  m.noteToMailHtml(
    doc(
      p(
        t('a < b & "c"'),
        t(' bold', { type: 'bold' }),
        t(' both', { type: 'bold' }, { type: 'italic' }),
        t(' code', { type: 'code' }),
        t(' gone', { type: 'strike' }),
        t(' site', { type: 'link', attrs: { href: 'https://x.org/?a=1&b="2"' } }),
        t(' bad', { type: 'link', attrs: { href: 'javascript:alert(1)' } }),
        t(' hi', { type: 'highlight' }),
      ),
    ),
  ),
  '<p>a &lt; b &amp; &quot;c&quot;<strong> bold</strong><strong><em> both</em></strong>' +
    '<code> code</code><s> gone</s><a href="https://x.org/?a=1&amp;b=&quot;2&quot;"> site</a>' +
    ' bad hi</p>',
)

// Lists, kept; the gap between blocks is not put between items.
check(
  'lists',
  m.noteToMailHtml(
    doc(
      {
        type: 'bulletList',
        content: [
          {
            type: 'listItem',
            content: [
              p(t('a')),
              {
                type: 'orderedList',
                attrs: { start: 3 },
                content: [{ type: 'listItem', content: [p(t('b'))] }],
              },
            ],
          },
          { type: 'listItem', content: [p(t('c'))] },
        ],
      },
      p(t('after')),
    ),
  ),
  '<ul><li><p>a</p><ol start="3"><li><p>b</p></li></ol></li><li><p>c</p></li></ul><p></p><p>after</p>',
)

// Boxes to tick are lines.
check(
  'task list',
  m.noteToMailHtml(
    doc({
      type: 'taskList',
      content: [
        { type: 'taskItem', attrs: { checked: false }, content: [p(t('milk'))] },
        {
          type: 'taskItem',
          attrs: { checked: true },
          content: [
            p(t('eggs')),
            {
              type: 'taskList',
              content: [
                { type: 'taskItem', attrs: { checked: false }, content: [p(t('free range'))] },
              ],
            },
          ],
        },
      ],
    }),
  ),
  '<p>☐ milk</p><p>☑ eggs</p><p>&nbsp;&nbsp;&nbsp;&nbsp;☐ free range</p>',
)

// Quote, code, rule, table.
check(
  'quote, code, rule and table',
  m.noteToMailHtml(
    doc(
      { type: 'blockquote', content: [p(t('said'))] },
      { type: 'codeBlock', content: [t('a <b>')] },
      { type: 'horizontalRule' },
      {
        type: 'table',
        content: [
          { type: 'tableRow', content: [{ type: 'tableHeader', content: [p(t('H'))] }] },
          { type: 'tableRow', content: [{ type: 'tableCell', content: [p(t('c'))] }] },
        ],
      },
    ),
  ),
  '<blockquote><p>said</p></blockquote><p></p><pre><code>a &lt;b&gt;</code></pre><p></p><hr><p></p>' +
    '<table><tbody><tr><th><p>H</p></th></tr><tr><td><p>c</p></td></tr></tbody></table>',
)

// Pictures stay where they stood and go along; other files go along; files
// kept in the Files app cannot, and are counted.
{
  const got = m.noteMail(
    doc(
      p(t('see')),
      { type: 'media', attrs: { blob: 'b1', kind: 'image', mime: 'image/png', filename: 'a.png' } },
      {
        type: 'media',
        attrs: { blob: 'b2', kind: 'file', mime: 'application/pdf', filename: 'x.pdf' },
      },
      {
        type: 'media',
        attrs: { blob: '', file: 'f1', kind: 'image', mime: 'image/png', filename: 'k.png' },
      },
      { type: 'media', attrs: { blob: 'b1', kind: 'image', mime: 'image/png', filename: 'a.png' } },
    ),
  )
  check(
    'media html',
    got.html,
    '<p>see</p><p></p><p><img data-blob="b1" data-mime="image/png" alt="a.png"></p><p></p>' +
      '<p><img data-blob="b1" data-mime="image/png" alt="a.png"></p>',
  )
  check('attachments, once each', got.attachments, [
    { blob: 'b1', filename: 'a.png', mimeType: 'image/png' },
    { blob: 'b2', filename: 'x.pdf', mimeType: 'application/pdf' },
  ])
  check('files left behind', got.left, 1)
}

check('nothing', m.noteToMailHtml(undefined), '')
check('subject: the title', m.noteSubject('  Plan  ', doc(p(t('x')))), 'Plan')
check(
  'subject: the first line',
  m.noteSubject('', doc({ type: 'media', attrs: {} }, p(t('Buy milk'), { type: 'hardBreak' }))),
  'Buy milk',
)
check('subject: neither', m.noteSubject('', doc()), 'Note')

await close()
finish('note-mail')
