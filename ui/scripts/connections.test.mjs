// Behaviour checks for what the Connections pane works out without asking the
// backend: the status words, which policy is in force, a form made from a
// preset and what keeps it from being saved, how a command line is split and
// joined, and which tools a search keeps.

import { load, makeCheck } from './harness.mjs'

const { module: c, close } = await load('/src/lib/connections/connections.ts')
const { check, ok, finish } = makeCheck()

// ── status words ─────────────────────────────────────────────────────────

check(
  'a word for each status',
  ['off', 'needsSetup', 'needsSignIn', 'error', 'ready', 'unknown'].map(c.statusLabel),
  ['Off', 'Needs setup', 'Sign in needed', 'Not working', 'Ready', 'Not checked yet'],
)

// ── policies ─────────────────────────────────────────────────────────────

const tool = (name, hints = {}, extra = {}) => ({
  name,
  description: '',
  inputSchema: { type: 'object' },
  hints,
  ...extra,
})

check('read-only runs', c.defaultPolicy(tool('a', { readOnly: true })), 'allow')
check('not saying asks', c.defaultPolicy(tool('a')), 'ask')
check('writing asks', c.defaultPolicy(tool('a', { readOnly: false })), 'ask')
check(
  'read-only and destructive asks',
  c.defaultPolicy(tool('a', { readOnly: true, destructive: true })),
  'ask',
)
check(
  'read-only and not destructive runs',
  c.defaultPolicy(tool('a', { readOnly: true, destructive: false })),
  'allow',
)

const conn = (policies = {}) => ({ id: 'c1', name: 'X', policies })
check(
  'a chosen policy beats the hints',
  c.effectivePolicy(conn({ a: 'off' }), tool('a', { readOnly: true })),
  'off',
)
check(
  'an unchosen tool follows its hints',
  c.effectivePolicy(conn({ b: 'off' }), tool('a', { readOnly: true })),
  'allow',
)

// ── a form from a preset ─────────────────────────────────────────────────

const github = {
  key: 'github',
  name: 'GitHub',
  description: '',
  transport: { type: 'http', url: 'https://api.githubcopilot.com/mcp/', headers: [] },
  auth: { type: 'bearer' },
  needs: [
    {
      kind: 'token',
      name: null,
      label: 'Personal access token',
      help: '',
      optional: false,
    },
  ],
  help: '',
  helpUrl: null,
}
const slack = {
  key: 'slack',
  name: 'Slack',
  description: '',
  transport: { type: 'http', url: 'https://mcp.slack.com/mcp', headers: [] },
  auth: { type: 'oAuth', clientId: null, scopes: [], redirectPort: 33418 },
  needs: [
    { kind: 'clientId', name: null, label: 'Client ID', help: '', optional: false },
    { kind: 'clientSecret', name: null, label: 'Client secret', help: '', optional: false },
  ],
  help: '',
  helpUrl: null,
}
const datadog = {
  key: 'datadog',
  name: 'Datadog',
  description: '',
  transport: { type: 'http', url: 'https://mcp.datadoghq.com/v1/mcp', headers: ['DD-API-KEY'] },
  auth: { type: 'none' },
  needs: [
    { kind: 'header', name: 'DD-API-KEY', label: 'API key', help: '', optional: false },
    { kind: 'header', name: 'DD-APPLICATION-KEY', label: 'App key', help: '', optional: true },
  ],
  help: '',
  helpUrl: null,
}
const stdio = {
  key: 'custom-stdio',
  name: 'Other server (command)',
  description: '',
  transport: { type: 'stdio', command: '', args: [], env: ['API_TOKEN'], cwd: null },
  auth: { type: 'none' },
  needs: [{ kind: 'env', name: 'API_TOKEN', label: 'API token', help: '', optional: false }],
  help: '',
  helpUrl: null,
}

{
  const form = c.formFromPreset(github, [])
  check(
    'a form takes its preset and name',
    [form.preset, form.name, form.secrets],
    ['github', 'GitHub', {}],
  )
  form.transport.url = 'https://changed.example/'
  form.auth.type = 'none'
  check(
    'and shares nothing with it',
    [github.transport.url, github.auth.type],
    ['https://api.githubcopilot.com/mcp/', 'bearer'],
  )
}
check('a taken name gets a 2', c.formFromPreset(github, ['github']).name, 'GitHub 2')
check(
  'and the next free number after that',
  c.formFromPreset(github, ['GitHub', ' github 2 ', 'Other']).name,
  'GitHub 3',
)
check(
  'names are only compared with themselves',
  c.formFromPreset(github, ['GitHub Work']).name,
  'GitHub',
)

// ── what keeps a form from being saved ───────────────────────────────────

const form = (preset, patch = {}) => ({ ...c.formFromPreset(preset, []), ...patch })

check(
  'a good form has no problem',
  c.formProblem(form(github, { secrets: { bearer: 'ghp_x' } }), github),
  null,
)
check('a token is needed', c.formProblem(form(github), github), 'Paste the personal access token.')
check(
  'a blank token is no token',
  c.formProblem(form(github, { secrets: { bearer: '  ' } }), github),
  'Paste the personal access token.',
)
check('a name is needed', c.formProblem(form(github, { name: '  ' }), null) !== null, true)
check(
  'and at most 80 characters',
  c.formProblem(form(github, { name: 'x'.repeat(81) }), null) !== null,
  true,
)
ok('80 is allowed', c.formProblem(form(github, { name: 'x'.repeat(80) }), null) === null)

{
  const noUrl = form(github, { transport: { type: 'http', url: '', headers: [] } })
  ok('an address is needed', c.formProblem(noUrl, null) !== null)
  const word = form(github, { transport: { type: 'http', url: 'not a url', headers: [] } })
  ok('and has to be one', c.formProblem(word, null) !== null)
  const ftp = form(github, { transport: { type: 'http', url: 'ftp://x.example/', headers: [] } })
  ok('and http or https', c.formProblem(ftp, null) !== null)
  for (const url of ['http://127.0.0.1:6767/mcp', 'http://localhost/mcp', 'http://[::1]:1/x']) {
    const f = form(github, { transport: { type: 'http', url, headers: [] } })
    check(`plain http is fine to this computer: ${url}`, c.formProblem(f, null), null)
  }
  const far = form(github, {
    transport: { type: 'http', url: 'http://example.com/mcp', headers: [] },
  })
  ok('but not to anywhere else', c.formProblem(far, null) !== null)
}

check(
  'a command is needed',
  c.formProblem(form(stdio, { secrets: { env: { API_TOKEN: 'k' } } }), stdio) !== null,
  true,
)
{
  const f = form(stdio, { secrets: { env: { API_TOKEN: 'k' } } })
  f.transport.command = 'npx'
  check('a command and its variable are enough', c.formProblem(f, stdio), null)
  f.secrets = { env: { API_TOKEN: '' } }
  check('an empty variable is not', c.formProblem(f, stdio), 'Paste the API token.')
}

{
  const f = form(slack)
  check('a client ID is needed', c.formProblem(f, slack), 'Paste the client ID.')
  f.auth.clientId = 'abc'
  check('then its secret', c.formProblem(f, slack), 'Paste the client secret.')
  f.secrets = { clientSecret: 'shh' }
  check('then nothing', c.formProblem(f, slack), null)
}
{
  const f = form(datadog)
  check('a header is needed', c.formProblem(f, datadog), 'Paste the API key.')
  f.secrets = { headers: { 'DD-API-KEY': 'k' } }
  check('and an optional one is not', c.formProblem(f, datadog), null)
}

// ── how the list shows where it goes ─────────────────────────────────────

check(
  'a host and path, no query',
  c.transportSummary({ type: 'http', url: 'https://mcp.linear.app/mcp?x=1#y', headers: [] }),
  'mcp.linear.app/mcp',
)
check(
  'a bare host has no slash',
  c.transportSummary({ type: 'http', url: 'https://example.com/', headers: [] }),
  'example.com',
)
check(
  'a port stays',
  c.transportSummary({ type: 'http', url: 'http://127.0.0.1:6767/mcp/agents', headers: [] }),
  '127.0.0.1:6767/mcp/agents',
)
check(
  'a command and its arguments',
  c.transportSummary({ type: 'stdio', command: 'npx', args: ['-y', 'pkg@latest'], env: [] }),
  'npx -y pkg@latest',
)
{
  const long = c.transportSummary({
    type: 'stdio',
    command: 'node',
    args: ['/very/long/path/to/some/server/that/goes/on/and/on/index.js', '--flag', '--other'],
    env: [],
  })
  ok('a long one is cut', long.length <= 60 && long.endsWith('…'))
}

// ── command lines ────────────────────────────────────────────────────────

check('plain words', c.splitArgs('-y  chrome-devtools-mcp@latest '), [
  '-y',
  'chrome-devtools-mcp@latest',
])
check('double quotes', c.splitArgs('--name "two words" x'), ['--name', 'two words', 'x'])
check('single quotes', c.splitArgs("'a b' c"), ['a b', 'c'])
check('quotes inside the other kind', c.splitArgs(`"it's" 'say "hi"'`), ["it's", 'say "hi"'])
check('an escape inside double quotes', c.splitArgs('"a \\"b\\" \\\\"'), ['a "b" \\'])
check('an empty quoted word is a word', c.splitArgs("a '' b"), ['a', '', 'b'])
check('a quote joins its neighbours', c.splitArgs('--p="a b"'), ['--p=a b'])
check('an open quote runs to the end', c.splitArgs('a "b c'), ['a', 'b c'])
check('a path keeps its backslashes', c.splitArgs('C:\\tools\\x.exe'), ['C:\\tools\\x.exe'])
check('nothing is nothing', c.splitArgs('   '), [])

for (const args of [
  [],
  ['-y', 'pkg@latest'],
  ['a b', 'c'],
  ["it's", 'x y'],
  ['say "hi"', '"'],
  ['', 'a'],
  ['back\\slash', 'with space\\', 'a\\"b c'],
  ['ends\\', 'next'],
  ['a\'b"c d\\e'],
  ['--flag=a b'],
]) {
  check(`round trip ${JSON.stringify(args)}`, c.splitArgs(c.joinArgs(args)), args)
}
check('plain words are not quoted', c.joinArgs(['-y', 'x@1']), '-y x@1')
check('a word with a space is', c.joinArgs(['a b']), "'a b'")

// ── tools ────────────────────────────────────────────────────────────────

const view = {
  connection: conn({ delete_issue: 'off', list_issues: 'ask' }),
  state: {
    tools: [
      tool('list_issues', { readOnly: true }, { title: 'List issues', description: 'Find them' }),
      tool('create_issue', {}, { title: null, description: 'Make a ticket' }),
      tool('delete_issue', { destructive: true }, { description: '' }),
    ],
    needsSignIn: false,
  },
  secrets: {},
  status: 'ready',
  live: false,
}
check(
  'every tool in order with its policy',
  c.toolRows(view, '').map((r) => [r.tool.name, r.policy, r.chosen]),
  [
    ['list_issues', 'ask', true],
    ['create_issue', 'ask', false],
    ['delete_issue', 'off', true],
  ],
)
check(
  'by name',
  c.toolRows(view, 'CREATE').map((r) => r.tool.name),
  ['create_issue'],
)
check(
  'by title',
  c.toolRows(view, 'list issues').map((r) => r.tool.name),
  ['list_issues'],
)
check(
  'by description',
  c.toolRows(view, 'ticket').map((r) => r.tool.name),
  ['create_issue'],
)
check('by nothing it has', c.toolRows(view, 'zzz'), [])
check('blank keeps all', c.toolRows(view, '   ').length, 3)

// ── choosing a service ───────────────────────────────────────────────────

const service = (key, name, category, extra = {}) => ({
  key,
  name,
  description: '',
  category,
  also: [],
  transport: { type: 'http', url: `https://${key}.example/mcp`, headers: [] },
  auth: { type: 'oAuth', clientId: null, scopes: [], redirectPort: null },
  needs: [],
  places: [],
  help: '',
  helpUrl: null,
  ...extra,
})
const local = (url) => ({ transport: { type: 'http', url, headers: [] }, auth: { type: 'none' } })
const gitlab = service('gitlab', 'GitLab', 'code', { description: 'Merge requests and issues.' })
const jira = service('atlassian', 'Jira and Confluence', 'work', { also: ['Atlassian', 'Trello'] })
const linearApp = service('linear', 'Linear', 'work', { description: 'Issues and projects.' })
const paseo = service('paseo', 'Paseo', 'other', local('http://127.0.0.1:6767/mcp/agents'))
const chrome = service('chrome', 'Google Chrome', 'other', {
  transport: { type: 'stdio', command: 'npx', args: [], env: [], cwd: null },
  auth: { type: 'none' },
})
const byAddress = service('custom-http', 'Other server (web address)', 'other')
const all = [jira, linearApp, gitlab, paseo, chrome, byAddress]
const keys = (groups) => groups.flatMap((g) => g.presets.map((p) => p.key))

check(
  'with nothing typed, everything is under a heading',
  c.presetGroups(all, ' ').map((g) => [g.title, keys([g])]),
  [
    ['Projects, documents and files', ['atlassian', 'linear']],
    ['Code and hosting', ['gitlab']],
    ['Anything else', ['paseo', 'chrome', 'custom-http']],
  ],
)
check('by the start of a name', keys(c.presetGroups(all, 'gitl')), ['gitlab'])
check('by a name split in two', keys(c.presetGroups(all, 'Git Lab')), ['gitlab'])
check('by a word inside a name', keys(c.presetGroups(all, 'conflu')), ['atlassian'])
check('by another name for it', keys(c.presetGroups(all, 'trello')), ['atlassian'])
check('by what it is for', keys(c.presetGroups(all, 'hosting')), ['gitlab'])
check(
  'the closest first',
  keys(c.presetGroups([gitlab, linearApp, service('i', 'Issues', 'work')], 'issues')),
  ['i', 'gitlab', 'linear'],
)
check('every word has to be there', keys(c.presetGroups(all, 'linear merge')), [])
check('a blank form is never a result', keys(c.presetGroups(all, 'other server')), [])
check('nor is anything for a word nothing has', c.presetGroups(all, 'zzz'), [])
{
  // A server from before the catalogue grew says less of each service.
  const older = [github, slack]
  check(
    'an older server’s services are all there',
    c.presetGroups(older, '').map((g) => [g.title, keys([g])]),
    [['Anything else', ['github', 'slack']]],
  )
  check('and can be searched', keys(c.presetGroups(older, 'git')), ['github'])
  const later = service('new', 'New', 'heading-of-the-future')
  check('a heading nobody knows yet is the last', keys(c.presetGroups([later], '')), ['new'])
}

const offered = (mayAddPrograms, ownComputer) =>
  c.offeredPresets(all, { mayAddPrograms, ownComputer }).map((p) => p.key)
check(
  'a computer of your own offers it all',
  offered(true, true),
  all.map((p) => p.key),
)
check('no programs from another device', offered(false, true), [
  'atlassian',
  'linear',
  'gitlab',
  'paseo',
  'custom-http',
])
check('and nothing of this computer’s where there is none', offered(false, false), [
  'atlassian',
  'linear',
  'gitlab',
  'custom-http',
])

check(
  'what each will take is said',
  [
    gitlab,
    { ...slack, places: [] },
    github,
    datadog,
    paseo,
    chrome,
    byAddress,
    service('open', 'Open', 'code', { auth: { type: 'none' } }),
  ].map((p) => c.effortLabel(p, 'this computer')),
  [
    'Sign in with your account',
    'Needs an app you set up there',
    'Needs a key from there',
    'Needs a key from there',
    'Runs on this computer',
    'Runs a program on this computer',
    'Needs its address',
    'Nothing to sign in to',
  ],
)

// ── an address with gaps ─────────────────────────────────────────────────

const site = 'https://{site}.example.com/mcp'
check('a gap left empty stays', c.fillAddress(site, {}), site)
check('a name fills it', c.fillAddress(site, { site: ' Acme ' }), 'https://acme.example.com/mcp')
for (const pasted of [
  'acme.example.com',
  'https://acme.example.com/home?x=1#y',
  'acme.example.com/',
]) {
  check(`so does ${pasted}`, c.fillAddress(site, { site: pasted }), 'https://acme.example.com/mcp')
}
const billing = 'https://{site}.mcp.chargebee.com/data'
for (const pasted of ['acme', 'acme.chargebee.com', 'https://ACME.mcp.chargebee.com/x']) {
  check(
    `their own address beside it does: ${pasted}`,
    c.fillAddress(billing, { site: pasted }),
    'https://acme.mcp.chargebee.com/data',
  )
}
check(
  'in whichever place it is',
  c.fillAddress('https://{site}.mcp.eu.chargebee.com/data', { site: 'acme.eu.chargebee.com' }),
  'https://acme.mcp.eu.chargebee.com/data',
)
check(
  'somebody else’s address stays what it is',
  c.fillAddress(billing, { site: 'acme.example.com' }),
  'https://acme.example.com.mcp.chargebee.com/data',
)
check(
  'a whole host keeps its port',
  c.fillAddress('https://{host}/api/mcp', { host: 'https://git.acme.dev:8443/group' }),
  'https://git.acme.dev:8443/api/mcp',
)
check(
  'a name before an @ is not a host',
  c.fillAddress('https://{host}/mcp', { host: 'me@evil.example' }),
  'https://evil.example/mcp',
)
check(
  'a gap in the path holds one step of it',
  c.fillAddress('https://x.example/v1/{account}/mcp?team={team}', {
    account: '/a b/../c/',
    team: 'x&y',
  }),
  'https://x.example/v1/a%20b%2F..%2Fc/mcp?team=x%26y',
)

{
  const hosted = service('git', 'GitLab', 'code', {
    transport: { type: 'http', url: 'https://{host}/api/v4/mcp', headers: [] },
    // Sent as optional, for apps with no field for one; asked for all the same.
    needs: [{ kind: 'address', name: 'host', label: 'GitLab address', help: '', optional: true }],
  })
  const f = form(hosted)
  check('an empty gap is asked for by name', c.formProblem(f, hosted), 'Enter the GitLab address.')
  f.transport.url = c.fillAddress(f.transport.url, { host: 'git.acme.dev' })
  check('and a filled one is not', c.formProblem(f, hosted), null)
}

{
  const args = ['-y', '@x/mcp', '{organization}', '--user={name}']
  check('a program’s gaps too', c.fillArgs(args, { organization: ' Contoso ', name: '' }), [
    '-y',
    '@x/mcp',
    'Contoso',
    '--user={name}',
  ])
  const program = service('ado', 'Azure DevOps', 'code', {
    transport: { type: 'stdio', command: 'npx', args, env: [], cwd: null },
    auth: { type: 'none' },
    needs: [
      { kind: 'address', name: 'organization', label: 'Organization', help: '', optional: false },
    ],
  })
  const f = form(program)
  check('and asked for', c.formProblem(f, program), 'Enter the organization.')
  f.transport.args = c.fillArgs(args, { organization: 'contoso', name: 'me' })
  check('until filled', c.formProblem(f, program), null)
}

// ── changing a filled one by hand ────────────────────────────────────────

{
  const from = (template, typed = {}) => ({ template, typed })
  const at = 'https://{site}.example.com/v1/{account}/mcp'
  const both = from(at, { site: 'acme', account: '42' })
  const filled = c.fillAddress(at, both.typed)

  const added = c.editedAddress(both, `${filled}?toolsets=all`)
  check('what is added at the end stays', added, from(`${at}?toolsets=all`, both.typed))
  check(
    'when a gap is typed in next',
    c.fillAddress(added.template, { ...added.typed, site: 'other' }),
    'https://other.example.com/v1/42/mcp?toolsets=all',
  )
  check(
    'and what is changed between two gaps',
    c.editedAddress(both, filled.replace('/v1/', '/v2/')),
    from(at.replace('/v1/', '/v2/'), both.typed),
  )
  check(
    'changing what fills a gap is typing in it',
    c.editedAddress(both, filled.replace('acme', 'acne')),
    from(at, { site: 'acne', account: '42' }),
  )
  check(
    'so is filling one there',
    c.editedAddress(from(at), at.replace('{site}', 'acme')),
    from(at, { site: 'acme' }),
  )
  check(
    'and writing beside an empty one is not',
    c.editedAddress(from(at), at.replace('{site}', '{site}-eu')),
    from(at.replace('{site}', '{site}-eu')),
  )
  check(
    'a gap written over is gone, and the other is not',
    c.editedAddress(both, 'https://proxy.local/v1/42/mcp'),
    from('https://proxy.local/v1/{account}/mcp', { account: '42' }),
  )
  check('and everything can be', c.editedAddress(both, ''), from('', {}))
  // Whatever is typed, one key at a time, the text is what was typed.
  let now = both
  let text = filled
  for (const [where, key] of [
    [12, 'x'],
    [8, '-'],
    [40, '/'],
    [0, ' '],
    [20, '{'],
    [3, '😀'],
  ]) {
    text = text.slice(0, where) + key + text.slice(where)
    now = c.editedAddress(now, text)
    check(`typed by hand: ${text}`, c.fillAddress(now.template, now.typed), text)
  }

  const args = from(['-y', '@x/mcp', '{organization}', '--user={name}'], {
    organization: 'contoso',
  })
  check(
    'an argument added keeps the rest',
    c.editedArgs(args, ['-y', '@x/mcp', 'contoso', '--user={name}', '--read-only']),
    from([...args.template, '--read-only'], args.typed),
  )
  check(
    'one changed is typed in',
    c.editedArgs(args, ['-y', '@x/mcp', 'contoso ltd', '--user={name}']),
    from(args.template, { organization: 'contoso ltd' }),
  )
  check(
    'one taken away is gone',
    c.editedArgs(args, ['-y', '@x/mcp', '--user={name}']),
    from(['-y', '@x/mcp', '--user={name}'], {}),
  )

  const us = 'https://mcp.us.example.com/mcp'
  const eu = 'https://mcp.eu.example.com/mcp'
  check('another place', c.movedTo(eu, us, us), eu)
  check('with what was added', c.movedTo(eu, us, `${us}?toolsets=all`), `${eu}?toolsets=all`)
  check('or from the start', c.movedTo(eu, us, 'https://proxy.local/mcp'), eu)
}

// ── what is said before adding it ────────────────────────────────────────

check(
  'that it signs in in the browser, where nothing else says so',
  [
    { ...gitlab, name: 'GitLab (self-managed)', help: 'An administrator has to allow it.' },
    linearApp,
    { ...slack, help: 'Needs an app.' },
    { ...github, help: '' },
    { ...byAddress, help: 'Paste it.' },
  ].map(c.presetNote),
  [
    'Add it, then sign in with your GitLab account in the browser. An administrator has to allow it.',
    'Add it, then sign in with your Linear account in the browser.',
    'Needs an app.',
    '',
    'Paste it.',
  ],
)

// ── coming back ──────────────────────────────────────────────────────────

check('a fixed port is the only one', c.signInPort({ auth: slack.auth }), {
  port: 33418,
  only: true,
  byName: false,
})
check('otherwise the usual one first', c.signInPort(linearApp), {
  port: 33418,
  only: false,
  byName: false,
})
check('no sign-in, no port', c.signInPort({ auth: { type: 'bearer' } }), undefined)
check('no connection, no port', c.signInPort(undefined), undefined)

{
  const hosts = ['mcp.slack.com', '.dynamics.com']
  const at = (url) => c.namesLocalhost(hosts, { type: 'http', url, headers: [] })
  ok('by name for a service that goes by the letter', at('https://mcp.slack.com/mcp'))
  ok('for every host of one', at(' https://contoso.crm.dynamics.com/api/mcp'))
  ok('before its gap is filled too', at('https://{org}.dynamics.com/api/mcp'))
  ok('not for one that only looks like it', !at('https://notdynamics.com/mcp'))
  ok('nor one that starts like it', !at('https://mcp.slack.com.example.com/mcp'))
  ok('nor for no address', !at('mcp.slack.com'))
  ok('nor from a server that has no list', !c.namesLocalhost(undefined, slack.transport))
  check('and the port goes with it', c.signInPort(slack, hosts), {
    port: 33418,
    only: true,
    byName: true,
  })
}

const callback = 'https://vault.example/v1/oauth/callback'
check(
  'an app is told this device',
  c.returnAddress(slack.auth, callback, false),
  'http://127.0.0.1:33418/callback',
)
check('a browser on a server, the server', c.returnAddress(slack.auth, callback, true), callback)
check(
  'a browser on one without, this device',
  c.returnAddress(slack.auth, null, true),
  'http://127.0.0.1:33418/callback',
)
check('nothing to write down for any port', c.returnAddress(linearApp.auth, null, false), null)
check('nor without a sign-in', c.returnAddress({ type: 'none' }, callback, true), null)

ok('OAuth is known by its auth', c.usesOAuth({ connection: { auth: { type: 'oAuth' } } }))
ok('and nothing else is', !c.usesOAuth({ connection: { auth: { type: 'bearer' } } }))

await close()
finish('connections')
