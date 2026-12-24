// Which way a phone's reply bar answers by default -- `src/lib/mail/mail-reply.ts`.

import { load, makeCheck } from './harness.mjs'

const { module: m, close } = await load('/src/lib/mail/mail-reply.ts')
const { defaultReplyAll } = m
const { check, finish } = makeCheck()

const me = new Set(['me@example.com', 'alias@example.com'])
const who = (email) => ({ email })
const msg = (from, to = [], cc = []) => ({
  from: who(from),
  to: to.map(who),
  cc: cc.map(who),
})

check(
  'written to me alone: Reply',
  defaultReplyAll(msg('petra@x.org', ['me@example.com']), me),
  false,
)
check(
  'to me and one other: Reply all',
  defaultReplyAll(msg('petra@x.org', ['me@example.com', 'sam@x.org']), me),
  true,
)
check(
  'a person on cc: Reply all',
  defaultReplyAll(msg('petra@x.org', ['me@example.com'], ['sam@x.org']), me),
  true,
)
check(
  'to the sender and me only (a list-less echo): Reply',
  defaultReplyAll(msg('petra@x.org', ['petra@x.org', 'me@example.com']), me),
  false,
)
check(
  'my other address is still me',
  defaultReplyAll(msg('petra@x.org', ['alias@example.com', 'me@example.com']), me),
  false,
)
check(
  'case does not make another person',
  defaultReplyAll(msg('Petra@X.org', ['ME@example.com', 'petra@x.org']), me),
  false,
)
check(
  'my own message to one person: Reply',
  defaultReplyAll(msg('me@example.com', ['petra@x.org']), me),
  false,
)
check(
  'my own message to two: Reply all',
  defaultReplyAll(msg('me@example.com', ['petra@x.org'], ['sam@x.org']), me),
  true,
)
check('no recipients at all: Reply', defaultReplyAll(msg('petra@x.org'), me), false)

await close()
finish('mail-reply')
