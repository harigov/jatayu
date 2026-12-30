# Practice: sets of cards, decks from elsewhere, and a page like the others

Written 30 December 2026, reviewed by Fable 5.2 and Gemini Neon, and revised before it
was built: section 10 is what they changed. Builds on [practice.md](practice.md), and
reverses three of its decisions: section 9.

## 1. Why

Practice has a good way to remember one card and no good way to get a hundred.

- **Ask for a hundred cards on poker** and the most that comes is 20, written in one
  breath by the model that is chatting. Each then costs one more question to the Deep
  model before it is asked in full.
- **Bring a deck** and there is a box to paste JSON into.
- **Begin a hundred cards** and each has to be begun by hand, or all at once, and a
  session asks five.
- **The page** has no sidebar, picture, icon or figure, where Money, Health, Feed and
  Screen time have all four.

What is asked for: a formal way to make a set in several steps, with the Deep model
planning and reviewing and the Everyday model writing; Anki decks, spreadsheets and
pasted lists; and a Practice that looks like the rest of Jatayu.

Not in this change: exercises for languages (listen, arrange, match), keeping cards from
the browser, meetings and mail, weekly suggestions, drawing formulas, taking a topic out
as an Anki deck (an export of the vault has every card and its history). Not planned at
all: Kindle, Readwise, fetching decks from AnkiWeb or Quizlet (their terms do not allow
it; the person downloads the file), a public library of sets.

## 2. A set of cards

### What the person sees

**New → Set of cards…** asks one thing, *What do you want to learn?* Under it, all
optional: what you know already, how many (*Jatayu decides*, or a number), what to work
from (*what Jatayu knows*, *the web*, or *a book or file*), and the topic (a new one,
named after the set). Beside the button: what is sent and where, and that a set of 100
takes about 17 questions to the AI provider.

It opens as a page of its own, and each stage can be left; a notice says when it wants
the person.

1. **Planning** (a minute or two).
2. **The plan, to look at**: a title, a sentence on why this many, and the parts, each a
   name, what it covers and how many cards. A part opens to **one line for each card**.
   Any line can be changed, added or removed, a part too, and a box asks for changes in
   words ("less on tournaments"); lines the person wrote or changed stay as they are.
   One filled button: **Write 96 cards**.
3. **Writing**: the parts, with how far each has got.
4. **The cards, to look at**: by part, first the ones Jatayu was unsure of and the ones
   it left out, with the reason. A card can be corrected, left out or put back. Pace
   (section 4), and **Add 94 cards**, with Undo.
5. **Added**: the set stays in its topic, with its plan. **More like these…** starts
   another from it, and knows what is there.

The assistant's tool `make_practice_set` starts the same thing from a chat and links to
the page. When somebody has said to go ahead without looking, it goes on from the plan
to the writing by itself (the sheet has the same choice); the cards still wait to be
added. Its guidance: a handful of cards still go through `keep_practice_cards`; more
than ten go through this.

### Who does what

| Step | Model | Calls for 100 cards |
| --- | --- | --- |
| Research, only for *the web*: write 3 to 5 searches; code searches and reads up to 5 pages | Everyday | (1) |
| Plan: parts, and one line for each card | Deep | 1 |
| Write: 10 cards in a call | Everyday | 10 |
| Review: 20 cards in a call | Deep | 5 |
| Last look: every statement at once, for what repeats, contradicts or is missing | Deep | 1 |

- **A line carries the claim itself**, numbers included ("call when your equity is at
  least the price divided by the pot after you call", never "pot odds"). So the Deep
  model owns what is true, the Everyday one how it is asked, and the review holds each
  card against its line. A category and a number would leave the Everyday model to choose
  what matters, and the person with nothing to look at.
- **More than 100**: the first plan is the parts and how many each needs, and the lines
  come a part at a time. 300 at most.
- **The number**: what was asked for, or what the subject needs. The Deep model says when
  fewer would do, and does not pad.
- **The writer** gets the aim, the level, the plan's headings and its lines. One question
  is enough for a plain fact; it adds one that asks why, or one that uses it, only where
  that asks for something the first does not. A set's cards are never sent to a model
  again to have questions written.
- **The review returns changes only**: fix (the corrected card), leave out (why) and
  unsure (why). A fix is to the card and not to the plan: where the line itself looks
  wrong it is unsure, with the card as it would be. A card from a line the person wrote
  is never left out, and one that was put right says so. For a card with numbers in it,
  it works the number out before it says anything about it: the schema asks for `worked`
  first, for every such card.
- **The last look** may leave a card out, be unsure of it, and add up to ten that are
  missing, which are marked as not in the plan. Only it may add: somebody who sees 20
  cards cannot know what the other 80 have.
- **What comes from the web or a file is quoted.** Each line of the plan carries the
  words it rests on, and code looks for them in the material, past the ways a model
  copies: other quotation marks and dashes, lines joined, words broken by a hyphen, an
  ellipsis where something was left out. A line whose words are not there is marked
  unsure. The writer and the reviewer get each line's words and what stands around them,
  not the whole of the material in every call, and the card keeps them and links to the
  page. A file is planned from its first 60,000 characters, and the page says so when
  there was more; a chapter can be picked instead. All of it is fenced, there are no tools, and the cards are
  marked `Imported`, as a chapter's are.
- **Code** gives the numbers of lines and cards, checks every shape, asks again only for
  the lines that did not come back, and drops a line or a card that says word for word
  what another in the set or its topic does. It never judges likeness: "in position" and
  "out of position" are two cards. That is the last look's.
- **No Deep model set up**: Everyday does every step, as it does everywhere in Jatayu,
  and the page says the result will be better with one.

### How it is kept

A fifth body for a `PracticeItem`, kind `set`. No new table.

```
Set   about, known, wanted?        what was asked for
      from                         Nothing | Web | File { fileId, section?, label }
      straightOn                   write without showing the plan
      stage                        Research | Plan | Lines | Planned | Write | Last |
                                   Ready | Added
      title, why
      wish                         changes asked for in words, until the next plan
      cut                          what it is written from was too long to use whole
      material[]                   { label, url?, text }   what the web gave; ≤ 5, 12,000 characters each
      parts[]                      name, covers, wanted
                                   lines[]  { text, quote?, from?, theirs, extra, tries,
                                              card? { statement, questions[1..3], note,
                                                      leftOut, reviewed } }
      repeats                      how many were dropped as said already
```

`Research`, `Plan`, `Lines`, `Write` and `Last` have `work = Prepare`. One step is a few
model calls at once and one save: the pass in `practice/task.rs` does one step, leaves
the work on, and goes round again, so a restart, a lock or a limit resumes at the step
reached and a case somebody is waiting for goes in between. A writing step is up to 40
lines: four writers at once, then two reviews at once, about a minute. What came back is
kept when another of them failed. A line that has not come back in two tries is left as
a line and said so. A step that fails three times leaves the sentence and **Try again**.

## 3. Bringing a deck in

**Import** takes a file or pasted text in one place, and works out what it is.

| What | How it is known | What comes |
| --- | --- | --- |
| Anki `.apkg`, `.colpkg` | a zip with a collection in it | every card in it, cloze included; pictures and sound; tags; its history, and when each is due |
| Text from Anki, or a spreadsheet as CSV or TSV | separators, `#separator` and the other headers | two columns as question and answer, chosen by the person when it is not plain; a column of tags |
| A pasted list | rows with a tab, ` - `, `: `, `;` or `,` in most of them (Quizlet's export among them) | question and answer |
| JSON | starts with `{` or `[` | as today, no longer offered |

Then a **preview**, before anything is kept: the name, how many cards, a few of them
drawn as they will be asked, which decks in the file to bring when there are several,
the two columns with a swap, how much sound and how many pictures and how big, how many
have a history, and what cannot come and why. Topic: a new one named after the deck.
Pace and how to answer: section 4. **Add 2,000 cards**, with Undo.

**Reading a deck** is `jatayu-service-docs/src/decks/`: bytes in, a `Deck` out, no
vault. The zip is read with the reader documents use and its limits; what is zstd with a
decoder written in Rust. The collection, a database a stranger made, is read by SQLite
**in the worker that reads documents**, a process of its own with no key and its own
limits (`worker.rs`), where there is one: Linux and the Mac. On Windows and on phones it
is read here. Either way: from memory, `query_only`, defensive, `trusted_schema` off,
`cell_size_check` on, an authorizer that allows reading the tables by name and nothing
else, limits on length and on work, no views or triggers, and a stand-in for Anki's
`unicase` collation. What comes out is the cards and the names of their media; a
picture is taken out of the zip when it is kept, one at a time. The newest layout in the file is the one read: a new package also
holds an old one with a single card saying "please update".

Limits: 512 MB for the file and 256 MB for the collection (100 and 64 on a phone, where
one program may not have more), 10,000 cards at once (choose decks past that), 20,000 entries, 64 MB for one.

**Turning a card into ours**: the cards that are in the deck, never ones worked out from
its templates. The template's fields, conditionals and filters (`cloze`, `hint`, `type`,
`text`, the furigana three) and special fields are filled in, to a fixed depth; what
comes before `<hr id=answer>`, or repeats the front, is cut from the answer; `<img>` and
`[sound:…]` become media; ruby becomes "漢字 (かんじ)"; formulas are kept as typed, as
code so that Markdown leaves them alone; the rest of the HTML becomes Markdown. Scripts,
styles and **every address outside the file** are left behind: nothing in a card asks the
network for anything.

- *Its name in lists*: the front's first line, else the note's sort field, else the
  back's; for a cloze, the sentence with the answer in it.
- *State*: suspended is **Put away**, whether or not it was ever answered. Buried is as
  if it were not. A card in a filtered deck is in its own deck and has its own due day
  (`odid`, `odue`).
- *Due* is read by the card's type and not by its queue, which suspending and burying
  overwrite: a position for a new card; days since the collection was made for one under
  review; for one being learned either, told apart by how large the number is.
- *Memory*: Anki's stability and difficulty when the deck has them, else worked out from
  its interval and ease as Anki does it, held to what is possible; new when neither. The
  due day is the deck's own. Its answers stay behind: the memory is what they came to,
  and read as given here they would use up the first day. How many there were is kept.
- *Media* is told by its first bytes, not its name, and kept in Files under a new
  origin, `Practice`: sealed, hidden from the list of files, never transcribed or
  indexed, the same file once, and gone when the last card that points at it is.

**Again.** A card remembers its note, by the name that is the same in every copy of a
deck, and which of its cards it is. Bringing the same deck, or a newer one, into the same
topic changes the words of the ones that are there, but for those changed here, and
keeps how well they are known, whether they are put away, and what they came in with.
Cards the newer one no longer has stay. The preview says how many are new, how many get
other words and how many are the same; Undo takes the new ones out again. A list has no
notes: a row whose question and answer are there already is left out.

**The bytes** go through `transfers`, which holds a file in memory for half an hour or
until the lock, and already works from a phone, a browser and a remote computer. It hands
out a share of them where it used to copy. Not a file on disk: a plain copy of
somebody's deck in a temporary folder is what that module exists to avoid.

**Adding** keeps the media first and then every card in one transaction, with progress
the page asks for. A window that is closed does not stop it. What a crash leaves is media
nothing points at, which the next unlock clears.

**Where it is offered** (a pattern in AGENTS.md): Practice's empty page, New, and
Settings → Import and export. Not in setup: Practice is off until somebody turns it on.
The sheet says how to get the file out of Anki, with *Include scheduling* on.

## 4. Going through two thousand cards

**`asIs` on a card.** A deck's cards, and a set's, are asked as they are written.
`begin_card` leaves no work on them, so 2,000 cards cost nothing to bring in.

**A pace for a topic**, optional: **new cards a day**, and **at most in a day**, all told.
Without one everything stays as it is: five cards a session, two of them new, no new ones
past 35 due. With one:

- the topic's day is what is due, up to the most, and then new cards, up to their number
  and to what is left of the most. So a deck with 400 due asks 100 a day and begins
  nothing new until it has caught up, by itself, and the page says why: "No new cards
  today: 140 due". Topics do not hold each other back;
- when more is due than a day holds, the ones likeliest still to be remembered go first:
  under a cap that saves the most;
- a session is 20 cards, new ones spread through it, and ends with **Keep going: 43 left
  today**. One across topics takes from each as it has of the day; topics with no pace
  give what they always did, and only they are held back by 35 due of their own;
- two cards of one note are not asked on the same day;
- how many were answered or begun today is read off the cards. There is no counter.

Suggested: 5 new and 50 at most for a set, 10 and 100 for a deck. Beside it: "2,000 cards
at 10 a day take about 7 months." Cards brought in this way are `Learning` and never
asked, and not `Waiting`: the pace holds them back. *Not started*, wherever it is said,
is a card that was never asked and is not put away; *known* is one that lasts 21 days;
*learning* is the rest.

**How you answer**, for a topic. *Say or type it*, as today, or *Think, then turn it
over*, which is what a deck starts with: the question, Space, the answer, and 1, 2 or 3,
which grades and goes on. No model, nothing to wait for; sound plays by itself. Either
way the last grade can be taken back (Z).

**Checking a typed answer.** One that is the expected answer, but for case, spaces and
closing punctuation, is proposed as **Got it** at once, with no model. *Spelling counts*
is a choice of the topic's, off until chosen, told to the model that compares.

**A card that is wrong** is found while being asked it. **Is this right?** on the answer
has the Deep model look at the card again: it says the card stands and why, or offers it
put right, to take or not. Every card says where it came from.

**A deck's page.** The list of a topic's cards can be searched, and kept to due, not
started, needing a rewrite, put away, to a tag, and to a set or deck; several can be
picked and put away, moved or deleted. It draws 100 at a time. **Remove "Spanish verbs"…**
takes out everything that came in together, to Recently deleted as one thing.

A deck's cards, and a set's, are taken out after eight misses in a row, not four.

Practice's first page reads every card. That is measured at 10,000 on this computer, and
if it takes longer than 150 ms, what the page needs of each card is kept in memory while
the vault is open.

## 5. The page

Practice becomes an app like Money: a sidebar, a wide page, one painted card, figures.

- **Sidebar**: Overview; **Topics** with how many are due in each, and + for a new one;
  No topic when there is anything in it. A drawer on a phone, as everywhere.
- **Overview**
  - *Today*, painted in Practice's green like Money's and Screen time's cards: how many
    there are today, large; about how long, from what sort of cards they are; columns for
    what comes due in the next 14 days; and **Start**, the one filled button, which says
    how many it asks.
  - *Under way*, when there is anything: sets, cases, rounds and chapters, the ones
    waiting for the person first, each with an icon for its kind and a bar where there is
    progress.
  - *Topics*: a row for each, with its name, one bar of its cards by how well they are
    known (known: past 21 days of stability; learning; not started), and what is due.
    Counts of cards, never a score, a streak or a trend, as practice.md decided.
- **Empty**: Set of cards, Import a deck, and the topics to begin with, as tiles with
  icons.
- **A topic**: the same bar with its three numbers, Start, the pace, weak spots, sets,
  cases and rounds, and the cards. Its buttons are said once, in the top bar.
- **A session**: a line for how far along it is, the card on a card, large, in the
  middle of the page, and the grades with their keys and with when each would bring the
  card back.
- **The Home card** takes the painted look too.

It is a fixed page and not a board of movable cards: there is one thing to do on it,
and three boxes nobody would rearrange.

## 6. What leaves the device

A set sends what was asked for, and the material, to the AI provider; with *the web*,
its searches go to the search engine and its pages are fetched. Both are said beside the
button. Bringing a deck in sends nothing, and turning cards over sends nothing. An
answer that is checked, a question about a card and *Is this right?* send the card, a
deck's too. `privacy.md` says all of it.

## 7. The contract

- Core: `practice/set.rs`; `PracticeCard.{as_is, tags, batch}`; `PracticeTopic.{pace,
  flip, spelling}`; `session::queue` with paces; `view` with each topic's due, known,
  learning, not started, and the 14 days; `Vault::add_practice_items` and
  `delete_practice_items` in one transaction each, with their conformance tests and one
  entry in Recently deleted; `FileOrigin::Practice` and the release of its files. New
  fields are `#[serde(default, skip_serializing_if)]`. `SCHEMA_VERSION` 23 with an empty
  step, `PROTOCOL` 9.
- Commands: `new_practice_set`, `save_practice_plan`, `replan_practice_set`,
  `write_practice_set`, `save_practice_set_card`, `add_practice_set`,
  `preview_practice_deck`, `add_practice_deck`, `practice_deck_progress`,
  `remove_practice_batch`, `undo_practice_answer`, `recheck_practice_card`.
- Tool: `make_practice_set`.
- UI: `PracticeNav`, `PracticeOverview`, `PracticeSetSheet`, `PracticeSet`,
  `PracticeImportSheet` rewritten, `PracticeTopicPage`, `PracticeSession` and
  `PracticeQuestionView` redrawn.

## 8. How it is tried

- **Decks made by Anki's own library**, in every layout it writes, with media, cloze,
  history, subdecks, tags, suspended, buried and filtered cards, each card held against
  what Anki itself renders. Kept in the tests as files.
- Hostile ones built by hand: a bomb, a path that climbs out, a view in place of a
  table, a template that includes itself, a missing collection.
- The pace and the session, by table, in core.
- A set from start to end with a scripted model: resume at every step, a wish, lines
  that do not come back, a step that fails, repeats, a limit.
- **The same sets written by the Everyday model and by the Deep one**, on subjects of
  four kinds, and mistakes planted to see what the review catches: section 11.
- The first page at 10,000 cards.
- Every page at 393, 900, 1440 and 2560 pixels, in Paper and Dusk.

## 9. Decisions reversed

- practice.md, "Not planned: … shared decks": bringing one in from a file is planned
  here. Sharing one is still not.
- practice.md, "Large still prepares cards": not for a set, where it plans and reviews,
  nor for a deck, whose cards are asked as they are.
- practice.md, five cards a session: still, but for a topic with a pace.

## 10. What the reviews changed

**Changed, both reviewers:** a session is a piece of the day's work and not a size worked
out from the pace; each topic has its own daily most, in place of one threshold across
all of them; decks are turned over and graded in one key, with no typing and no model;
the grade can be taken back; suspended cards stay out, `due` is read by queue, two cards
of one note are kept apart; tags are kept; only word-for-word repeats are dropped by
code; ten cards to a writing call and one question for a plain fact; the collection is
read outside the process that holds the key; the set stays in its topic and is not put
in Recently deleted; nothing in a deck may ask the network for anything.

**Changed, Fable:** lines carry the claim, and the words it rests on; more than 100 are
planned in two goes; hand-changed lines survive a new plan; *Is this right?*; a batch can
be taken out later and a deck brought again keeps what is known; progress while adding;
the cards in the file are read, not regenerated; tested against Anki's own rendering.

**Changed, Neon:** several calls at once in a step; a set can go straight on from its
plan; memory comes from Anki's own numbers and not from replaying its reviews through a
scheduler with other grades; filters and picking several on a topic's page.

**Decided against:**
- *The archive in a temporary file* (Neon). It would be the one plain copy of the
  person's data on disk. The limits are lower instead.
- *An index of due days now* (both). The sealed record is the one truth, and a second
  copy in the clear would say how somebody is doing. Measured first, then kept in memory.
- *A day that turns at 4 in the morning* (both). Every other app here turns at midnight.
- *Drop the review, or let the Deep model write* (Neon). Section 11: the two write
  equally well, and the review is what finds the wrong ones.
- *The last look only flags* (Neon). What it adds is written by the Deep model in the
  same answer, and marked for the person to look at.
**The second time, both:** due by type; suspended has one meaning; how a quotation is
looked for; only the last look adds; a deck's answers stay behind, so that today's are
today's; what a newer deck changes and what it leaves alone. **Fable:** a line the person
wrote is never quietly overruled; what *not started* counts; how a session is shared
among topics. **Neon:** pictures come out of the zip one at a time; lower limits on a
phone; a limit on how much of a file is planned from.

- *Undo a newer deck's words too* (both). It would mean keeping every old card beside the
  new. The preview says how many change before anything does.
- *Show the cost in tokens* (Fable). A number most people cannot turn into money. It
  says how many questions, and to whom.

## 11. What the trials showed

Written with the prompts Jatayu uses, with Sonnet as the Everyday model and Opus as the
Deep one, and every card of every set then read by the Deep model.

**Who should write.** The same plan written by each: 60 cards of poker, and 30 each of
the Spanish of a restaurant, Postgres indexes and first aid.

| Written by | Cards | Wrong, and put right | Unsure |
| --- | --- | --- | --- |
| Everyday | 150 | 4 | 2 |
| Deep | 150 | 9 | 0 |

The line carries the claim, so there is little left to get wrong and nothing to gain from
the dearer model. Everyday writes.

**What the review catches.** Sixteen mistakes were planted, of the kind a writer makes: a
number, a rule turned round, a definition that is the neighbour's, an answer the question
does not allow. It found all sixteen, with the plan's lines beside the cards and without
them, and changed nothing that was right.

**How long.** A plan takes 20 to 35 seconds, ten cards about 20, a review of twenty about
25: a set of 100 in four or five minutes.

## What was built

Where the code differs from the sections above:

- **`make_practice_set`** refuses when nobody is in the conversation, as writing a case
  does. It takes a whole file, not a chapter.
- **The first page** reads every card each time. Nothing is kept in memory for it.
- **A card from a set** keeps the set's title as where it is from, and links to the words
  it rests on only for the web and a file. Otherwise it links to the set.
- **Checking a typed answer** also ignores the stops and quotation marks around words,
  unless *Spelling counts* is on, where only outer spaces and closing punctuation are
  ignored. Every other mark counts: C is not C#, and 5 is not .5.
- **A deck's limits:** a package may hold 100,000 files, not 20,000, and on a phone one
  picture or recording may be 32 MB, not 64.
- **The sheet** says a set of 100 takes about 17 questions. From the web
  there is one more, for the searches.
- **The last look** says which card each one it adds is best learned after, so it goes there
  and not at the end.
- **A card remembers what its deck said** as a short hash. A newer deck is told from the one
  that was brought in by that, and not by what the card holds: a recording that could not be
  kept made its card look changed every time.
- **A set from the web** needs *Let Jatayu use the web*, as the assistant's own searches do.
  The sheet says so when it is off, and the assistant's tool and the step that searches
  refuse.
- **Undo after a newer deck** takes out only what was new, so the button says *Remove the new
  ones*. **Remove** on a topic's cards takes what is in that topic: a card that was moved to
  another stays there.
- **On a phone** Undo is in the bar at the foot during a session, so that *Show answer* never
  moves from under the thumb. A set's page has its topic there.

Measured with 10,000 cards in one topic: the first page 73 to 91 ms, a session 64 to 79 ms,
the topic's rows 109 to 129 ms, and adding them all 450 ms. A set of 40, with Opus as Deep and
Sonnet as Everyday, took just under two minutes, 38 seconds of it the plan.
