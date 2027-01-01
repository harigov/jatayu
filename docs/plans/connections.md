# Connections: the assistant reaching other services through MCP

The goal is to let the assistant do things this application does not do
itself: search Slack, file a Linear issue, read a GitHub pull request,
look through Google Drive, drive a Chrome window, query Datadog, hand a
task to a Paseo agent. None of that is built here. Each of those services
already publishes a Model Context Protocol server, so this application
becomes an MCP **client**. A **connection** is one signed-in MCP server.
There can be as many connections as there are accounts, and two
connections can point at the same server: "Work Slack" and "Club Slack"
are two connections to `https://mcp.slack.com/mcp`, each with its own
token.

There is no Slack code, no Linear code and no GitHub code anywhere in
the tree. The services differ in three ways only, and all three are data:

- **Transport.** Either a URL (Streamable HTTP) or a command to run
  (stdio).
- **Sign-in.** One of:
  - nothing at all;
  - a token or headers pasted in;
  - OAuth, with the client either registered on the spot or brought by
    the person.
- **Tools.** Whatever the server lists, which is read at run time.

## Pieces

| Piece | Where | What |
| --- | --- | --- |
| Records | `jatayu-core/src/connection.rs` | `Connection`, `ConnectionState`, `ConnectionSecret`, `RemoteTool`, `ToolPolicy`, tool search. Synchronous, no sockets. |
| Presets | `jatayu-core/src/connection/presets.rs` and a file per category beside it | The services the picker offers, as data. |
| Storage | `jatayu-store-sql/src/connections.rs`, schema v31 | One sealed singleton row: `settings` (the person's list) and `state` (what the runtime learned), kept apart as backups' two halves are. Credentials are `record_secrets` rows, owner kind `connection`, one per connection. |
| Vault facade | `jatayu-core/src/vault/connections.rs` | Read, save and validate connections; seal and open each one's secret. |
| MCP client | new crate `jatayu-connect` | JSON-RPC over Streamable HTTP and stdio, both protocol eras, `tools/list`, `tools/call`, and OAuth (discovery, dynamic registration, PKCE, refresh). No vault, no core. |
| Runtime | `jatayu-service/src/connections/` | `Hub`: one live client per connection, opened lazily and kept warm, with tokens refreshed, tool lists cached, and status written back. `signin.rs` runs the OAuth sign-in. `tools.rs` holds the assistant's two tools and the gate's judgement. |
| Commands | `jatayu-service/src/domains/connections.rs` | Settings → Connections. Scope `All`: a stdio connection runs a program, and nothing narrower may add one. |
| Interface | `ui/src/components/connections/`, `ui/src/lib/connections/` | The list, adding from a preset, signing in, the tools with a policy each, and removing. |

## Protocol

The client follows `docs/plans/mcp-protocol-notes.md`, from the other
side of the wire.

- **HTTP.** POST JSON-RPC with `Accept: application/json,
  text/event-stream`. A reply comes back either as JSON or as an SSE
  stream; the client reads events until the response with its `id`
  arrives. It keeps the `Mcp-Session-Id` the server mints and sends
  `MCP-Protocol-Version` once that version is negotiated.
  - A 401 is `Unauthorized`, carrying the `resource_metadata` from
    `WWW-Authenticate`.
  - A 404 on a request that carried a session id means the session
    expired: initialize once more and retry.
  - The older HTTP+SSE transport (a GET `/sse` endpoint) is not
    supported. Every preset speaks Streamable HTTP.
- **stdio.** Spawn the command with newline-delimited JSON-RPC on
  stdin/stdout.
  - Keep the last 4 KB of stderr, to explain a failure.
  - A command given without a path is looked up on `PATH`, and then in
    the places a desktop session's `PATH` often lacks:
    `~/.nvm/versions/node/*/bin` (newest first), `~/.local/bin`,
    `~/.cargo/bin`, `~/.bun/bin`, `~/.deno/bin`, `/usr/local/bin`,
    `/opt/homebrew/bin`. The found directory is put at the front of the
    child's `PATH` (npx needs node beside it).
  - The process is killed when the client is dropped.
  - Requests the server makes:
    - `ping` is answered `{}`;
    - `roots/list` is answered `{"roots": []}`;
    - anything else is answered `-32601`.
- **Eras.** The client opens with legacy `initialize`, at
  `protocolVersion` `2025-11-25`, and then sends
  `notifications/initialized`. Every server in the catalogue speaks the
  legacy era today. If the server refuses with `-32022` and lists
  `2026-07-28` or later among its supported versions, the client switches
  to the modern era. It sends `server/discover`, then stateless requests,
  each carrying `_meta` with the protocol version, client info and client
  capabilities, plus the `Mcp-Method` header and, for `tools/call`, the
  `Mcp-Name` header.
- **Tools.** `tools/list` is followed through every `nextCursor`. A
  `notifications/tools/list_changed` marks the cache stale.
- **Results.** The content blocks are rendered for the model:
  - text as it is;
  - an embedded text resource as its text;
  - a resource link as its title and URI;
  - an image or audio block as `[image: image/png, 34 KB]`.

  `structuredContent` is used only when there is no text. The result is
  cut at 40,000 characters, with a note saying so. `isError: true` is a
  failed call whose message goes back to the model.
- **Retries.** Listing tools reconnects and tries once more after a
  dropped connection. A `tools/call` is never sent twice: a drop or a 502
  may come after the server acted. Only a refused token is mended (with a
  refresh) and retried, and an expired session is renewed inside the client
  before the call goes out.
- **Moving a connection.** Pointing a connection at another origin, or
  another program, drops its OAuth grant, its bearer token and the person's
  per-tool choices. Changing how it signs in drops the grant. Any change to
  the transport empties the cached tool list until it is listed again.
- **Timeouts.**
  - Connecting: 30 s over HTTP and 90 s over stdio, since npx may
    download the server on first run.
  - A call: 120 s.
  - An idle stdio process is stopped after 10 minutes.
  - An idle HTTP client is dropped after 30 minutes.

## Sign-in

`AuthMethod` on the connection says which kind of sign-in it uses:

- **`none`.** Paseo and Chrome.
- **`bearer`.** A token is sealed and sent as `Authorization: Bearer`.
  This is GitHub with a personal access token.
- **`headers` / `env`.** Any named header (HTTP) or environment variable
  (stdio) may be given a sealed value. The connection records only the
  names.
- **`oAuth { clientId?, scopes, redirectPort? }`.** The MCP authorization
  flow:
  1. The server's 401 names its protected-resource metadata (RFC 9728).
     Without it, the client tries `/.well-known/oauth-protected-resource`
     with the server's path inserted, then at the root.
  2. Its first authorization server's metadata comes from RFC 8414 with
     the path inserted, then from OIDC `openid-configuration`.
  3. Who the client is, in the order the MCP authorization spec gives:
     - the connection's own `clientId`, if it has one;
     - the **client document**, where the server takes one (see below);
     - registering itself dynamically (RFC 7591) at the loopback redirect,
       once per sign-in, as `application_type: native`;
     - otherwise it fails with "this service needs a client ID of your
       own", and the panel asks for one (Slack, Google).
  4. PKCE S256, a random `state`, `resource=` set to the server's
     canonical URL (RFC 8707), and the scopes:
     - the connection's own, if it has any;
     - otherwise the `scope` from the challenge;
     - otherwise the resource metadata's `scopes_supported`.

     Google gets `access_type=offline&prompt=consent`, so that it sends a
     refresh token. An authorization server whose endpoints are plain HTTP
     off this machine, or that lists challenge methods without S256, is
     refused.
  5. The browser comes back to `jatayu_mail::oauth::Loopback` (see
     *Coming back*). If the answer carries `iss` (RFC 9207), it is compared
     with the issuer that was asked before the code goes anywhere, and a
     different one ends that sign-in. A server that says it sends `iss` and
     doesn't is refused too.
  6. The code is exchanged. The token endpoint's reply may be JSON or,
     from GitHub, form-encoded. Slack nests the token under `authed_user`.
     Everything needed to refresh is sealed into the connection's
     secret: the client id and secret, the token endpoint, the auth
     method, the resource, the access and refresh tokens, and the expiry.
  7. Before each connect, an access token due to expire within 60 s is
     refreshed, and any rotated refresh token is saved. If the refresh is
     refused, the connection is marked `needsSignIn`.

Two connections to the same server make two sign-ins and keep two
grants, so multiple accounts need nothing special.

### The client document

`site/oauth/client.json`, published at
`https://getjatayu.app/oauth/client.json`, says who Jatayu is: its name, its
icon and where a sign-in may come back to. Its address is the client ID, and
the service reads it from there (Client ID Metadata Documents, the way the
MCP spec now prefers; the metadata says
`client_id_metadata_document_supported`). Nobody registers anything, and a
service that no longer takes registrations still takes this.

- The address never changes. Every grant made with it names it.
- It is used only when the browser comes back to this device. A server's own
  address is not in the document, so a sign-in through one registers.
- If a sign-in that used it is not finished, the next try registers instead.
  Some services say they take it and then show their own error page, which
  nothing here can see.

### Coming back

`SIGN_IN_PORT` is 33418 and never changes: people have written it down in
apps of their own. A connection with `redirectPort` comes back to that port
and no other. The rest ask for 33418 first, for services that read addresses
to the letter, and take any free port if it is busy. A phone or another
computer listening on the vault's behalf does the same.

That makes 33418 the port most unfinished sign-ins are waiting on, for up to
ten minutes each. So one that can use no other ends whatever is waiting there,
and one that has a choice leaves it alone.

Most services take `http://127.0.0.1`. Slack, Webex, Front, HubSpot and
Dynamics take only `http://localhost`, so `comes_back_to_localhost` picks the
word by the server's host. It goes by the host and not by the preset, so that
a connection made by hand is treated the same. The list goes to the app with
the connections (`localhostOnly`), for a phone that listens itself. The form
shows the address to write down. Somebody whose Slack app lists only
`http://127.0.0.1:33418/callback` has to add
`http://localhost:33418/callback` to it before signing in again.

## The assistant

Listing every remote tool directly would put hundreds of tools in front
of the model; Datadog's server alone has more than a hundred. The prompt
cache would also break every time a server changed its list. So the
assistant gets two tools, declared in the service the way the browser's
are:

- **`find_connection_tools { query, connection? }`** searches the cached
  tool lists by name, title and description, and returns the best
  matches, ten by default. Each match comes with its connection, its
  input schema and whether it will ask first. A connection whose list is
  missing, or older than an hour, is listed first. A connection that
  cannot be reached shows up in `unavailable`, with the reason, rather
  than failing the search.
- **`use_connection_tool { connection, tool, arguments }`** calls the
  tool. `connection` is a connection's name, case-insensitive, or its id.

The guidance names the connections that are switched on, with their
presets, so the model knows what exists without spending a search on it.
Example: "Connected services: Work Slack (Slack), Linear (Linear).
Find their tools with find_connection_tools, then call one with
use_connection_tool."

**Policy.** Each tool has a `ToolPolicy`:

- `allow` runs without asking;
- `ask` stops for a confirmation card of kind `connection`, showing the
  connection, the tool and the arguments;
- `off` refuses, and the tool is left out of search results.

The default comes from the tool's own hints: `readOnlyHint: true`
without `destructiveHint` is `allow`, and everything else is `ask`. The
hints are the server's claim and nothing more, so a person can change
any tool in the panel.

Once a stranger's writing has reached the turn, only an `allow` the person
chose runs without asking; a tool allowed only by its own hint asks. A
mail, a page, a connection's result or a server's own instructions all
count as a stranger's writing. A read still sends its arguments to the
server, and an injected "search for <their notes>" is a read.

The gate fails closed: if the settings cannot be read, the call is refused.

**Where it is offered.**

- Never to a dream.
- To a routine or a background job only through connections switched to
  `unattended`. With nobody to ask, `ask` is refused there, as a send is.
- From the phone app, the question goes through the asker like any other
  confirmation.

**Taint.** Whatever a connection returns is a stranger's writing: a
Slack message or an issue body can carry instructions. A successful
`use_connection_tool` therefore sets the same flag that a mail read sets,
so a later fetch of an address the model composed asks first. Arguments
are written by the model, which is why a write tool's card shows them in
full.

## Presets

A preset fills in a form and nothing else: every field stays editable, and a
connection keeps working when its preset changes or goes. There are about
320, in `jatayu-core/src/connection/presets/`, one file per category. They
are never written to the vault, so a new field on `Preset` needs no new
schema.

The picker draws six under each heading and the rest on request. Its search
looks at the name, other names (`also`), the heading and the description, and
always offers the two blank forms, by address and by command.

| Part | For |
| --- | --- |
| `sign_in`, `key`, `open`, `program` | the four shapes: a browser sign-in, a pasted key, nothing at all, a program run where the vault is |
| `own_app`, `google`, `google_cloud` | a service that signs in only through an app the person makes there. The form shows the return address and the permissions to copy into it |
| `told_beforehand` | a service that signs in like any other once an admin there has allowed the return address, which the form then shows |
| `gap` | part of the address, or of a program's arguments, that is the person's own: `https://{host}/api/v4/mcp` |
| `places` | the same service at several addresses, one to choose: regions, a sandbox |
| `header`, `env`, with `optional` and `plain` | named values. `plain` is typed in the open |

A gap is filled from what the person types, which may be the whole of what is
in their browser's address bar. The address and the arguments can be changed by
hand as well, and what was changed stays when a gap or another place is filled
in after it (`editedAddress`, `editedArgs`).

An app and the server it talks to may be of different ages. A gap is sent as
`optional`, because an older app has no field for one and would wait for it for
ever; `Connection::validate` then refuses the address by the gap's name. An
older server sends no headings, other words, places or `localhostOnly`, and the
app does without.

What is left out, and why:

- Services whose server lets in only the clients it knows, or that have none:
  WhatsApp, ClickUp, Dropbox, Zendesk, Strava, Discord, Teams, Outlook,
  DocuSign, Figma's web server (the desktop app's is in). WhatsApp can be
  reached through Beeper.
- Password managers, and programs that run only on a Mac.
- Services that want a user name and a password joined and encoded by hand.

Harness is the program it publishes, because its hosted server has to be
switched on by its support. Datadog takes a token, because its browser
sign-in needs an organization admin to allow the return address first.
Services that reach many others (Zapier, Composio, Make) hold the sign-ins to
those, and each one's help says so.

### Adding a service

1. Find the server in the service's **own** documentation. A server somebody
   else runs for it would see everything that is asked.
2. Ask it without signing in, and read what it says:

   ```sh
   curl -si -X POST <address> -H 'content-type: application/json' \
     -H 'accept: application/json, text/event-stream' \
     -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"1"}}}'
   ```

   A 401 names its metadata in `www-authenticate`. Follow that to the
   authorization server's, and look for
   `client_id_metadata_document_supported` or `registration_endpoint`. With
   either, it is `sign_in` and nothing more. With neither, it takes a key or
   an app of the person's own.
3. Read whether only some clients are let in. A list of partners, or "contact
   us", means it does not belong here yet.
4. Add the row to its category's file, and run
   `UPDATE_PRESETS=1 cargo test --profile checked -p jatayu-core presets`.
   The tests hold every row to the rules: lengths, gaps with something to
   fill them, and that the finished form can be saved.
5. A key is never renamed or reused. Connections name it.

All of them were asked this way on 31 December 2026. Nobody signed in to
them: that takes an account at each.

## Not done

- Resources, prompts, sampling and elicitation.
- The deprecated HTTP+SSE transport.
- Exposing connections to outside MCP clients through this
  application's own server.
- Syncing anything from a connection into the vault.
- Proposals ("later") for connection calls.
