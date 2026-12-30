# Practice

Written 22 December 2026 as a proposal, reviewed twice by Fable 5.2 and twice by
Gemini Neon (section 9), revised against the code, and built the same day as it is
written here. Tried the same evening with Claude in place of the models: section 10.
Sections 1 and 2 are why; 3 to 6 are the contract; 7 is the work.

## 1. What it is

One loop: **the assistant asks, you answer, the answer is held against a guide
written beforehand, and code decides when to come back.**

- **Card**: something to know. Short, and comes back for years. Vocabulary, tech
  concepts, music theory, poker concepts.
- **Case**: something to reason or talk through. Long, and done once (or tried
  again on purpose). Decisions, judging people, hard conversations, system
  design, a poker hand.

**Scope rule:** if it can be practised by talking or writing, Practice runs it.
If not (the piano, a poker table, a real conversation), a Goal with a Plan
schedules it and asks how it went. That already exists.

## 2. Principles

1. **A strong model prepares, a cheaper one converses.** Large writes questions,
   cases and guides, and marks cases. Medium follows up, plays cases and checks answers.
2. **Code counts and keeps the clock.** No model works out what is due.
3. **It still works, less well, when a model or a job does not run.**
4. **The person has the last word** on every mark, card and case.
5. **Never more than fits.** What comes in is limited, as well as what is asked.

## 3. What it is made of

Two new records, sealed like the rest, in `jatayu_core::practice`.

```
PracticeTopic  name, aim ("what good looks like")
               purpose?        a goal or an area; optional
               skills[]        what its cases are judged on
               notes           recurring gaps the assistant noticed; the person's to edit
               paused

PracticeItem   topic_id?       none = Unsorted, so keeping never needs a choice
               origin          Kept | Written | Prepared | Imported{from} | Again{item}
               body            Card | Case | Gaps | Import
               work?           Prepare | Draw | Mark: what a model still has to do
               failure?        why the last work was given up on, in a sentence
               offers[]        cards it suggests keeping { statement, question, taken }
               unseen          something finished while nobody was looking

  Card    statement, passage?, source?
          questions[0..3]      { rung: recall | explain | apply, ask*, answer*, mistakes[] }
          state                Waiting | Learning | Stuck | Retired
          memory?              stability, difficulty, due, last; none = not asked yet
          misses, log[≤20]

  Case    mode                 Decide | Talk | Teach
          phase                Preparing | Ready | Open | Marking | Done
          about, title, role, brief*, guide*
          facts[]              { label, body*, revealed }
          counterpart?         { name, who, wants, hides }
          judged_on[]          the topic's skills, or in Teach the points to make
          turns[]              { who, text, facts[], at }
          answer?, result?     { summary, marks[], counter, lines[], by_self, after[] }

  Gaps    phase, about, parts[] { name, questions[] { question, statement, said, grade } }

  Import  file_id, section?, label, make: Cards | Cases     gone once it has been read

  *  PracticeContent { text: Markdown, media[] }
     media           { file_id, kind: picture | audio | video | page, alt, from?, to? }
```

**Stored as** two tables, `practice_topics` and `practice_items`, in schema 11. The
only columns in the clear are the ones a query needs: `topic_id, kind, work,
created_us, updated_us`. Deleting a topic takes its items with it, and all of them
come back together from the Trash.

**What changed on the way from the proposal, and why:**
- *A case holds its own conversation.* It was going to point at one of the assistant's.
  A `Conversation` brings tools, titles, search, a list to be hidden from and a turn
  loop; a case needs none of them.
- *No tools at all, not three.* Every use of a model is one question with a structured
  answer (`crate::quick`). A case written from somebody else's words, and played for
  days, has nothing those words could make it do.
- *Code turns over facts.* The model playing a Decide case answers with the numbers of
  the facts that were asked for, and never sees the ones that were not. What the person
  reads is the fact as it was written, not a retelling.
- *`work` is the queue.* There is no job table. What is left to do is a column on the
  item, so it survives a restart, syncs, and goes when the item goes.
- *Teach it back* is its own mode, because it is marked on points and not on skills.
- *Cards from an import are only prepared when begun*, so a book costs one call a chapter
  and not one a card.

**Media** are files in the Files catalogue, pointed at and never copied into the record.
- A **page** is one self-contained HTML file: a diagram, an animation, a simulation with
  sliders. It is shown in the sandboxed frame the assistant's infographics already use,
  with nothing loosened.
- `from` and `to` play a part of a recording or a video.
- `alt` says in words what it shows, without giving away the answer. It is what a
  text-only model, a screen reader and a voice get, and what stands in when it cannot be
  shown.
- A page explains; it does not mark. What somebody does inside it is not graded.

**Rules held in code** (`session.rs`, `fsrs.rs`, `case.rs`, `gaps.rs`), each tested:
- **When a card comes back:** FSRS-5, aimed at a 90% chance of knowing it.
- **Which question:** recall until stability passes 7 days, explain until 60, then apply.
  A miss lowers stability, so it steps back by itself.
- **Session:** 5 cards, at most 2 never asked before. The likeliest to be forgotten go first.
- **Full:** when 35 are due, no new ones begin, and Practice says so once.
- **Stuck:** four misses in a row. It leaves the queue, and that same screen offers
  rewrite, split or drop. Rewriting starts the count again.
- **A quote is a quote:** one the person never said is taken out of the marks.
- **What is held back is held back:** `for_person` masks the guide, the facts not asked
  about and what the counterpart hides, and nothing leaves the service without it.

No attempt record, levels, strength scores, streaks or trends.

## 4. How it works, and what it stands on

| Needed | Already here, and used |
|---|---|
| One structured question to a model | `quick::run_prompt_within`, `vault.model_access(tier)`, `llm::client_for` |
| Work done in the background | the shape of `catalogue/task.rs`: `task_slot`, a wake, a pass; started by `start_refreshers` |
| "Your case is ready" | the notice log and its router, source `practice` |
| Reading a book's chapter | `svc.documents()`, a document's outline, `section_blocks`, `render` |
| Drawing a page | `images::infographic` and `images::keep_page`; shown by `InfographicFrame` |
| Pictures, sound, video | the Files catalogue, `media-data`, `video-play`, `FileView`'s part links |
| Speaking an answer | the `dictation` store, on a desktop, a phone and in a browser |
| Words put by from a page | the reader's, the editor's and the chat's own action rows |
| A lesson | the `socratic-tutor` skill, which already keeps a course note |
| Other models, over MCP | the assistant's tools, which MCP already serves |
| Deleting, moving, exporting | the Trash, `RecordKind`, `jatayu-transfer` |

**Cards come in** through *Keep this* (reader, feed, notes, chat), a lesson, *Find my
gaps*, a marked case, or an import. A kept card is due the same day.

**Preparing a card.** Large writes up to three questions, each with its own answer and
common mistakes. Until it has, the card can still be asked: "explain this in your own
words", with the statement and passage as the answer.

**Checking a card.** The question appears at once, with no model call.
- *Check*: Medium compares the answer with the guide and proposes Missed, Partly or Got
  it. That grade is already chosen; *Next* accepts it and one tap changes it.
- *Show answer*: no model. Think, look, grade yourself. The quick way for vocabulary,
  and the way that works with no model at all.
- *Ask about this*: follow-ups, or the question put another way.

**Find my gaps.** The way into a topic you half know. Large writes about ten questions
in one go, easy to hard, across the topic's parts. You answer them like cards, and code
stops a part after two misses. The result says which parts are solid and which are shaky,
adds that to the topic's notes, and offers cards for the shaky parts only. They wait like
an import, so the session limits hold.

**Doing a case.**
- *Decide*: ask questions for as many days as you like, then give an answer. If it is not
  in the file, you are told that the case does not say.
- *Talk*: the model plays the counterpart. *End and mark* finishes it.
- *Teach it back*: the counterpart is a curious beginner with one wrong idea. They ask
  "but why?" and never correct you.

**Marking.** In the background, on Large; a notice says when it is ready.
- For each skill or point: whether it showed, a quote, and what stronger looks like.
- *Decide* adds the best argument against your decision, and never scores which option
  you chose. *Talk* adds lines you could have said and what the other person held back.
- What was missed is offered as cards. A mark can be struck. Questions afterwards go to
  Large, not to the model that played the case.
- If it fails, you get the guide and mark yourself.

**The next case** is written when you press *New case*, so it never builds on a mark you
struck. It is told what the last ones never tested.

**Pictures and motion.** Large asks for a page only where words would teach worse. The
words are used at once and the page joins them later, so a slow or failed drawing never
holds up a card. Practice does not generate sound or video.

**When a model cannot be reached:** background work is tried three times, further apart,
then left with a sentence and a *Try again*. A limit on the account waits and does not
count as a try, and a case waiting to be marked can be marked by hand meanwhile. With no
model set up, a card is asked without its questions, which are written once there is one. Nothing said on the screen is stored until its answer has come, so
nothing is half written.

## 5. Interface

An app, **Practice**: one page with no sidebar, like the Overview. On a phone it sits
under More. Every colour is a theme token; its own is `--app-practice`.

```
Practice                                       [ + ]
┌─────────────────────────────────────────────────┐
│  5 cards · about 4 minutes            [ Start ]  │
└─────────────────────────────────────────────────┘
┌─────────────────────────────────────────────────┐
│  The acquisition offer               Decisions   │
│  You have asked 4 things · started Tuesday       │
└─────────────────────────────────────────────────┘
Topics
  Decisions         a case is open
  Rust async        34 cards · 20 waiting
  Vocabulary        112 cards
  Music theory      paused
```

**Card session**: full page, one at a time, the same on the phone.
```
2 of 5                                  Rust async
Why can a future that is never polled again
still hold a lock?
┌─────────────────────────────────────────┐
│ your answer…                         🎤 │
└─────────────────────────────────────────┘
[ Check ]    Show answer
──────────────────── after ────────────────────
You said …              A strong answer …
Missing: when drop runs.        from ch. 4, p. 61
( Missed )  (• Partly )  ( Got it )      [ Next ]
Ask about this · Edit · Drop
```

**Decide case**: two panes; on the phone the brief folds above the conversation.
```
You are the CTO of …       │ You   What's the runway?
                           │       Nine months, at today's burn.
What you've learned        │ You   Who else is bidding?
· Nine months of runway    │       The case does not say.
                           │ [ Ask…                     🎤 ]
                           │              [ Give my answer ]
```
**Talk and Teach**: the situation on top, then a chat with *Reply…* and *End and mark*.

**Result**: one page. How it went, each mark with its quote; the best argument against
you, or the lines you could have said; the guide; cards worth keeping. *Try again*,
*New case*.

**Topic page**: aim, cards (search, edit, drop, begin waiting ones), cases, what has been
noticed, and *Teach me*, *Find my gaps*, *Teach it back*, *New case*, *Import*.

**Elsewhere**: a card on the Overview with the same Start, and *Keep this* where words
are read. No badge, overdue count or streak.

**Everywhere it runs**: desktop, phone and browser are the same page. Two panes become
one under the width the rest of the app uses; Android's back and the top bar's leave a
session, a case or a topic; targets are the size the phone styles ask for; the answer box
stays above the keyboard; nothing depends on hovering.

## 6. The assistant

A kit, `practice`, of five tools: read the topics, read the cards (what is due among
them), add cards, add a case, and record an answer given in conversation. They are what
the tutor uses at the end of a lesson, what a voice session uses to ask cards away from
the screen, and what another model uses over MCP. Cards that came from somebody else's
words are marked as such when they are read back.

The assistant does not mark cases, and cannot open one: a case asks its questions of the
person.

## 7. The work

The foundation is laid first and compiled, so the rest can be built side by side. Each
package owns its files; nobody edits another's; one supervisor compiles.

| | Package | Owns |
|---|---|---|
| 0 | Foundation | `core/practice`, storage, vault, the 32 commands, the prompts, `types.ts`, `api.ts` |
| 1 | Background work | `service/practice/{task,prepare,mark,draw,import}.rs` |
| 2 | Live answers, service tests | `service/practice/live.rs`, `tests/practice.rs`, `tests/change_events.rs` |
| 3 | The assistant | `agent/tools/practice.rs`, the tutor skill, the tables that name tools |
| 4 | The app's place in the interface | the registry, store, demo data, live reloading, their tests |
| 5 | Home, topics, session, cards, import | their components |
| 6 | Cases, results, gaps, content, the answer box | their components |
| 7 | *Keep this*, the Overview's card, links into Practice | the places it is kept from |
| 8 | README, design notes, the site | documentation |

Then: compile, regenerate what is generated, run every check the ship skill asks for,
look at every screen at desktop and phone size in light and dark, review, fix, ship.

After it ships, before relying on it: one round of *Find my gaps* on a subject Hari knows
and one decision case, with the real models, to see whether the questions are good and
the marking is honest.

## 8. Later

- Answering with a picture (a sketch, a photo of a whiteboard).
- Pages that report what you did in them, so an interactive exercise can be marked.
- Historical cases with a known outcome, and a confidence to score against it.
- A twist after the first answer.
- Sessions by voice away from the screen (the microphone is in the answer box already).
- Nightly suggestions of what to keep, Karma.

**The line with the rest of the app:** Practice is where you go to answer something.
What the assistant notices about your life is shown where you already see it.
- Rehearsing a coming meeting: offered in the meeting brief; opens a Talk case.
- Whether you used what you practised: the assistant's feedback.
- The same gap across several topics: the assistant's monthly review.

Not here: looking back on your own real decisions. That is not practice. It belongs with
the decision-making skill, which already records what you expected and when to review it.

Not planned: MIDI, notation, ear training, poker odds, audio lessons, sharing decks.
Bringing a deck in from a file came later: [practice-sets.md](practice-sets.md).

## 9. What the reviews changed

**Changed:**
- four records became two;
- cards are prepared when kept, not weekly;
- no second-opinion pass: it would drop good cases that have two defensible answers;
- the person settles each grade, and there are no levels or trends;
- each question has its own answer, and is shown without a model call;
- new cards are limited, and stuck ones leave the queue;
- hard conversations got their own mode, since there the conversation is the answer;
- marking and writing the next case are separate steps;
- the twist and the confidence slider moved to Later.

**Decided against a reviewer:**
- *Large still prepares cards.* Neon would use Medium. It is one call per card, reused
  for years, and good questions are the point.
- *A topic is its own record.* Fable agreed; Neon preferred one settings record for
  all topics. Topics are named, deleted and pointed at one by one, like goals.
- *An app rather than only an Overview card.* Neon first said no app, then agreed.

## 10. What a first trial showed

The evening it was built, one of each kind was asked for and played through the app's own
service on a throwaway vault, with Claude Opus as Large and Sonnet as Medium: five cards,
a chapter of a book, a round on Postgres, a decision, a hard conversation and a lesson on
the dominant seventh. The answers were written by the assistant, right and wrong on
purpose. Not yet tried by a person, nor with DeepSeek or GLM.

**It works.** 23 answers were marked as decided beforehand in 20, and one step lower in
the other 3, as the prompt asks. A mark took two seconds, a finished case about twenty.
The people in the cases gave things up only when asked well.

**What it changed:**
- A question the case has no answer to was told "Nobody knows", which is itself a fact,
  and an absurd one about who has been trained. It is now told that the case does not say.
- The other person's description, which is read before starting, said how to handle them.
- A new case is told who the person was in the earlier ones and not only their titles:
  nearly every one had been the manager of something small.
- A wrong statement was answered correctly but stayed wrong on the card. It is put right
  when its first questions are written, and what it had said is kept with it. One that
  came with a question, or that puts its passage into other words, is left as it is.
- One lapse no longer undoes a skill that was shown elsewhere in the same conversation.

**What to know:** of 25 written answers one gave a remedy that does not work (locking a
parent row at REPEATABLE READ; tried on a real Postgres), and one reply afterwards came
to the wrong conclusion. A card can be wrong, which is why it can be argued with. Saying
what you do in a topic's aim sets its cases there.
