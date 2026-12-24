// `lib/phone/push-keys.ts`: the vault's public key as the bytes a push subscription
// is made with. A wrong byte is a phone that never gets a notification and no
// error anywhere to say why.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/phone/push-keys.ts')
const { keyBytes } = module

try {
  // RFC 8291's example user agent key: 65 bytes, uncompressed (0x04 first),
  // whatever padding the base64url arrives with.
  const key =
    'BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4'
  const bytes = keyBytes(key)
  assert.equal(bytes.length, 65)
  assert.equal(bytes[0], 4)
  assert.deepEqual([...keyBytes(key + '=')], [...bytes])
  assert.equal(Buffer.from(bytes).toString('base64url'), key)
  console.log('push-keys: all checks passed')
} finally {
  await close()
}
