// What each of the functions that name a provider answers, for every address
// this interface knows and some it does not. They match differently on
// purpose -- `providerLabel` whole addresses, `providerOfEndpoint` the start
// of one -- so each is pinned here by itself.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [accounts, providers],
  close,
} = await load(['/src/lib/accounts/accounts.ts', '/src/lib/models/providers.ts'])
const {
  providerLabel,
  decisionProviderLabel,
  speechProviderLabel,
  voiceProviderLabel,
  imageProviderLabel,
} = accounts
const { providerOfEndpoint } = providers
const { check, finish } = makeCheck()

// [address, providerLabel, providerOfEndpoint]
const ADDRESSES = [
  [null, 'OpenAI', 'This computer'],
  ['', 'OpenAI', ''],
  ['https://api.openai.com/v1', 'api.openai.com', 'OpenAI'],
  ['https://api.openai.com/v1/decisions', 'api.openai.com', 'OpenAI'],
  ['https://generativelanguage.googleapis.com/v1beta/openai', 'Google', 'Google'],
  [
    'https://generativelanguage.googleapis.com/v1beta',
    'generativelanguage.googleapis.com',
    'Google',
  ],
  ['https://api.anthropic.com/v1', 'Anthropic', 'Anthropic'],
  ['https://api.anthropic.com/v1/', 'api.anthropic.com', 'Anthropic'],
  ['https://openrouter.ai/api/v1', 'OpenRouter', 'OpenRouter'],
  ['https://openrouter.ai/api/alpha/decisions', 'openrouter.ai', 'OpenRouter'],
  ['https://api.typesafe.ai/v1/systemone', 'api.typesafe.ai', 'TypeSafe'],
  ['https://gateway.typesafe.ai/v1', 'gateway.typesafe.ai', 'TypeSafe'],
  ['http://localhost:11434/v1', 'Ollama', 'Ollama'],
  ['http://localhost:11434/api', 'localhost', 'Ollama'],
  ['http://127.0.0.1:11434/v1', '127.0.0.1', '127.0.0.1'],
  ['http://localhost:1234/v1', 'LM Studio', 'localhost'],
  ['http://localhost:8000/v1', 'localhost', 'localhost'],
  ['https://gateway.example.com/v1', 'gateway.example.com', 'gateway.example.com'],
  ['https://proxy.example.com/api.openai.com', 'proxy.example.com', 'proxy.example.com'],
  ['not an address', 'not an address', 'not an address'],
]
for (const [address, label, of] of ADDRESSES) {
  check(`providerLabel ${address}`, providerLabel(address), label)
  check(`providerOfEndpoint ${address}`, providerOfEndpoint(address), of)
}
check('providerLabel undefined', providerLabel(undefined), 'OpenAI')

// [api, url, decisionProviderLabel]
const DECISIONS = [
  ['local', null, 'this computer'],
  ['local', 'https://api.openai.com/v1/decisions', 'this computer'],
  ['typeSafe', null, 'TypeSafe'],
  ['openAi', null, 'OpenAI'],
  ['google', null, 'Google'],
  ['llm', null, 'api.openai.com'],
  ['typeSafe', 'https://api.typesafe.ai/v1/systemone/', 'TypeSafe'],
  ['typeSafe', 'https://openrouter.ai/api/alpha/decisions', 'OpenRouter'],
  ['openAi', 'https://api.openai.com/v1/decisions', 'OpenAI'],
  ['google', 'https://generativelanguage.googleapis.com/v1beta', 'Google'],
  ['llm', 'https://api.anthropic.com/v1', 'api.anthropic.com'],
  ['llm', 'http://localhost:11434/v1', 'localhost'],
  ['typeSafe', 'https://decide.example.com/v1', 'decide.example.com'],
  ['typeSafe', 'not an address', 'not an address'],
]
for (const [api, url, label] of DECISIONS) {
  check(`decisionProviderLabel ${api} ${url}`, decisionProviderLabel({ api, url }), label)
}

// The speech, voice and picture cards name a provider by its kind, and a
// compatible server by its address as `providerLabel` does.
const NAMES = [
  ['', 'a compatible server'],
  ['  ', 'a compatible server'],
  ['https://openrouter.ai/api/v1/', 'OpenRouter'],
  [' http://localhost:11434/v1 ', 'Ollama'],
  ['http://localhost:1234/v1', 'LM Studio'],
  ['https://api.openai.com/v1', 'api.openai.com'],
  ['https://generativelanguage.googleapis.com/v1beta/openai', 'Google'],
  ['https://generativelanguage.googleapis.com/v1beta', 'generativelanguage.googleapis.com'],
  ['https://api.anthropic.com/v1', 'Anthropic'],
  ['https://speech.example.com/v1', 'speech.example.com'],
  ['not an address', 'not an address'],
]
const labellers = [
  ['speech', speechProviderLabel],
  ['voice', voiceProviderLabel],
  ['image', imageProviderLabel],
]
for (const [card, label] of labellers) {
  check(`${card} openAi`, label({ type: 'openAi' }), 'OpenAI')
  check(`${card} google`, label({ type: 'google' }), 'Google')
  check(`${card} local`, label({ type: 'local' }), 'this computer')
  for (const [baseUrl, name] of NAMES) {
    check(`${card} compatible ${baseUrl}`, label({ type: 'compatible', baseUrl }), name)
  }
}
check('speech builtin', speechProviderLabel({ type: 'builtin' }), 'this device')
check('voice builtin', voiceProviderLabel({ type: 'builtin' }), 'this device')

await close()
finish('provider names')
