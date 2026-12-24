# Architecture, the third pass, December 2026

> **Delivered**, December 2026, before the code was announced. The first two
> passes are [architecture-refactor.md](architecture-refactor.md) and
> [architecture-review.md](architecture-review.md). How to add to what came out
> of this one is [adding-things.md](adding-things.md): read that to work here,
> and this to know why it is as it is.

The question this time was not only "what is written twice" but "what would
two people working at once collide in". Ten read-only reviews looked at
speech, models, integrations, commands and tools, the desktop shell, the
network, core storage, the service's boundaries, and the interface's data and
components. Two other models then read the findings and said what they would
not do. About fifty of seventy findings were done.

The rule was the one it has always been: **no stored byte, wire name, command,
tool, prompt or word on a screen changes.** Bugs found on the way were fixed in
commits of their own, each with a test that failed first. They are listed below.

## What was in the way

- **One file, many jobs.** `types.ts` was 12,620 lines, `mock.ts` 11,393,
  `api.ts` 4,364 and the scheduler 3,437, so every feature touched the same
  four files.
- **Rules held by hand.** Which commands take a password, which records an
  export carries, which kinds go in the trash, which windows float, which
  stores forget themselves on lock: each was a list somewhere else, which a
  new feature had to know to add to, and nothing said when it had not.
- **The same loop again.** Every background worker wrote out its own wait,
  wake and stop. Every vendor's name and address was in five tables.
- **Dependencies running upward.** Records knew the storage and the assistant's
  tools; the model connection knew the whole service.
- **Platform code by habit.** The convention was written down and nothing
  held anyone to it.

## What was done

**Crates.** Four came out of `jatayu-service` and one out of `jatayu-core`, each of
which builds and tests alone:

| Crate | Holds |
|---|---|
| `jatayu-assistant` | the assistant's tools and prompts, what is on screen, the briefs' text, dreaming |
| `jatayu-service-base` | errors, the caller, events, the supervisor, the guarded HTTP client |
| `jatayu-service-infer` | the engine worker's protocol and pool |
| `jatayu-service-engines` | how a model is talked to: connection, pool, meter, refusals, streaming |
| `jatayu-service-docs` | the document readers, writers, cache and parse worker |

`tests/layering.rs` holds the directions: nothing underneath names a feature,
speech and local models name none, and `Service` gains no fields.

`jatayu-assistant` stands on the core, which cannot name it, so editing a tool or a
prompt no longer rebuilds the storage crates. The records it works with stay in the
core, the assistant's own among them. A script moved it, and only paths changed,
apart from a few methods that became traits because their types stayed behind.

**Records and storage.** A record module no longer names storage, the vault or
the assistant's tools. Each record kind's spellings, and whether an export
carries it, are one row of one table, and so are the kinds of trash. The
baseline schema is built from the version steps, so a new table is written
once.

**Commands and tools.** A command says beside itself that it takes a password,
is idle, or announces nothing. A tool says its effect, its gate and its
summary beside where it is built. `offered_tools.txt` is what every kind of
turn is offered, in order, so a change to it shows in a diff. What follows an
assistant's write, which changes to announce and what to wake, is one file,
`agent/aftermath.rs`, for a chat turn and for a direct call. The two still
differ where they did, and the differences are listed there.

**Work in the background.** One set of helpers starts, waits and stops a
worker. The minute's passes are an ordered list, `SWEEPS`, and the scheduler is
a folder with one file a job.

**Speech, models and voice.** One table a vendor in the interface, for its names,
addresses and what the setup wizard says of it. The speech, voice and picture
cards answer where they send, and whether that takes a key, from one type
(`Reach`). One place decides who has the microphone or the speakers. A
conversation by voice is a folder with one file a job: pacing, the turn,
fillers, hearing, asking, dictation, updates, playback and reading aloud. The models
that run here have a file for each kind, beside the one download they share. Whose
an address is, and what each chat vendor wants written differently, is one
file each.

**Services on the internet.** Google's calendar and Microsoft's are one client
and two values of it. A client for a host this application names is built one
way, and only a test can point it elsewhere. A search engine that wants a key is
one file.

**The network.** The server's routes are a folder; protocol and token are
checked by two extractors, in an order that is written down; the multi-user
server is split by job.

**The desktop shell.** Offers, notices, the panel, the `jatayu:` addresses and
meeting capture are each a folder split by job. The floating windows are
listed once. The last platform differences in feature code are behind each
system's own file, and `platform_convention.rs` fails when feature code asks
which system it is on.

**The interface.** Types, calls and the mock each have a file a domain. Calls
that only pass their arguments on are generated. The mock is no longer in what
ships. Cards are components looked up by a table the compiler holds to the
catalogue, and an app that is not in the bar, or has no colour, does not
compile. The shared library in `components/ui/` gained the segmented control,
the pane header, the detail pane, the popover, the searchable list and the
sidebar's rows, and tests keep a second one from being written.

## Bugs fixed on the way

- Collecting unused attachments deleted the pictures of things still in
  Recently deleted.
- The phone keyboards spoke an old protocol, so a computer refused them.
- A guarded HTTP client that could not be built was replaced by a plain one.
- Reading a Google calendar gave up at the first "slow down", and a calendar
  write that never connected was reported as refused.
- The quick model's switches and the mirror's status were kept after the vault
  locked, and so were some panel cards.

## What was left, and why

Decided against:

- **A crate for each domain, and splitting `Service`.** Both were judged to
  cost more in plumbing than they would save. `layering.rs` stops `Service`
  growing instead.
- **Speech and local models in a crate of their own.** They link native
  libraries behind features, and the build is the risk; the boundary is held
  by a test.
- **Moving the client half out of `jatayu-server`**, and **one description of
  what it serves** for server, client and app: no feature is waiting on them.
- **Sharing the wording of failures** between services. Each sentence is seen
  by a person or a model, and they differ.
- **The largest components**: `HealthBody`, `MailView` and `MailCompose` are
  still over 2,500 lines. What could be taken out by moving was. The rest
  shares state with the editor and wants a design.
- **The app crate's modules still know each other.** Audio could come out
  next, now that one place decides who has it.

Known and unchanged, because each is a change in behaviour:

- `run_tool` announces no change for most writes made from another program, and
  does not wake the jobs, the scheduler or the downloads for some that a chat
  turn does. `agent/aftermath.rs` lists them.
- The Overview marks tomorrow's proposals as seen even when that card is off.
- Writing assists, albums and recordings are not exported. The export table
  says so.
- The mirror's and the quick model's reads can land after a lock if they were
  under way when it came.

## How it was checked

- The names of the Rust tests were compared, before and after. Three are gone,
  each with another in its place. Two held `build.rs` to the commands the
  desktop and the phone register; it now reads them from the handlers, so the
  new ones check that a handler names each command once. The third was a list
  of the commands that derive a key; the new one reads the command table, so a
  command that takes a password and does not say so fails it.
- The goldens are unchanged: the command surface, the MCP tools, the wire
  names, the change events, the card catalogue, the frozen vaults and the pinned
  labels. In the record schema, six descriptions name the new path of what they
  point to, and nothing else changed.
- A script compared each Rust function's body with the one before, token for
  token, so that reading went to those that had changed and not to those that
  had only moved.
- Every screen was drawn by both versions on the desktop, and on the phone in
  the apps whose sidebars, pickers and lists changed (Overview, Money, Screen
  time, Todo, Mail and Settings), and the markup compared. A screen drawn on a
  busy machine can be caught before its sample data has loaded, so one that
  differed was drawn again by both.
- Clippy with warnings as errors for Linux and for Android. `platforms.yml` builds and
  tests Windows, macOS, iOS and Android.
