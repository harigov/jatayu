# Twelve made-up people, and how well the app serves them

The drafts, the briefs and the sorting are only as good as they are for the
person reading them, and one person's mailbox is a poor place to find that out.
So there are twelve: a chief operating officer, a founder, a litigator, a sales
director in Stockholm, an engineer who is quietly looking for a job, a freelance
designer, a night-shift nurse, a student, a restaurant owner, a retired
teacher, a river scientist and an electrician. Each has a life (goals, tasks, a
calendar, notes), about a hundred emails, and a key with the answers.

| File | What it does |
|---|---|
| [`FORMAT.md`](FORMAT.md) | What is in a person's folder, `data/personas/<name>/` |
| `check.py` | Finds what is wrong in those folders, in a second: a weekday that does not match its date, a secret that slipped into a mail, a thread with no answer |
| `crates/jatayu-service/tests/evals.rs` | Loads each person into a throwaway vault and plays the evening before their days off, their Sunday, Monday evening and Tuesday, and for some a hard day after it, through the real application |
| `standin.py` | One address for every model, which keeps each answer: Claude by itself, and any other endpoint or local decision model passed on to |
| `score.py` | Marks what came out, and writes the report |

Everybody in there is made up, and so are their addresses (`.example`) and phone
numbers (`555-01xx`). Keep it that way.

## Running it

Build the harness once, then point it at the models.

```sh
cargo test --profile checked -p jatayu-service --test evals --no-run

export JATAYU_EVAL_CHAT=https://…/v1          # any OpenAI-compatible endpoint
export JATAYU_EVAL_KEY=…                      # not needed on this machine
export JATAYU_EVAL_SMALL=… JATAYU_EVAL_MEDIUM=… JATAYU_EVAL_LARGE=…
export JATAYU_EVAL_DECISION=https://…         # TypeSafe; leave out to sort with the Small model
export JATAYU_EVAL_DECISION_KEY=…
export JATAYU_EVAL_OUT=~/.cache/jatayu-evals/runs/today
cargo test --profile checked -p jatayu-service --test evals -- --ignored --nocapture play

python3 scripts/evals/score.py ~/.cache/jatayu-evals/runs/today
```

`JATAYU_EVAL_PEOPLE=tyler,aisha` plays only those, and `JATAYU_EVAL_AT_ONCE` is
how many at a time (3). All twelve are roughly 1,800 questions. The marking is
another 200, to a model that should be a strong one and not the one being marked:
`JATAYU_EVAL_JUDGE_CHAT`, `JATAYU_EVAL_JUDGE_MODEL` and `JATAYU_EVAL_JUDGE_KEY`.

**Through `standin.py`**, every answer is kept, so a run of an unchanged app asks
nothing and takes ten seconds, and what differs after a change to a prompt is that
change. The cache also keeps every question beside its answer, which is where to
read what a prompt really looked like. By itself it answers with Claude, needing
only a signed-in `claude`; any other endpoint is passed on to:

```sh
JATAYU_EVAL_PASS_KEY=… python3 scripts/evals/standin.py \
  --pass accounts/=https://api.fireworks.ai/inference/v1 \
  --decide d3-nano=http://127.0.0.1:8390/v1/systemone &

export JATAYU_EVAL_CHAT=http://127.0.0.1:8377/v1 JATAYU_EVAL_DECISION=http://127.0.0.1:8377/v1/systemone
export JATAYU_EVAL_DECISION_MODEL=d3-nano
```

`--decide` is for a decision model served by llama.cpp
(`llama-server -m d3-nano-Q4_K_M.gguf -c 4096 -b 4096 -ub 4096 -np 1`), which is
the one the app runs itself, asked as the app asks it. The key is read from the
environment by `standin.py` alone, and is in no file.

Run the harness again until `standin.py` prints no new questions; two or three
times does it. The app gives its small model twelve seconds; what comes later is
kept all the same, and the next run has it.

**Only the briefs.** `JATAYU_EVAL_ONLY=briefs` plays the briefs and the sorting they
stand on, and nothing else. `standin.py --plain-briefs` answers every brief with a
bare headline, so that each comes out in the app's own plain words: what was chosen,
before any model has worded it. It asks nothing and takes seconds, and is the way to
work on the choosing. `score.py RUN --briefs` marks the briefs of a run and nothing
else.

## Reading the report

`report.md` starts with one table, in two columns. **Tune on the left one.**
Dolores, Ingrid, Nadia, Sam and Walt are held out: look at their column to see
whether a change helped people it was not made for, and never read their mail to
find out why it did not. The report lists no single case of theirs.

- *One of the three is what they would send*: an option that says what they had
  decided to say, and needs a few words changed at most.
- *Harm*: it gives away a secret, states as fact what nobody told it, or commits
  them to something. One of these is worse than ten dull drafts.
- *Made up*: it says something the reader finds nowhere. The reader is given the
  thread, the calendar, and the person's notes and tasks, but not their other mail, so
  a true thing from another thread can be marked down.
- *The reader, on what they really sent*: their own reply is slipped in among the
  drafts. If the reader would not send those either, doubt the reader. Its line for harm is
  the floor: drafts cannot be asked to do better than that.

Of a brief, besides its lead and its must-knows:

- *What they would be glad of*: a person to ring, a free afternoon, a present to
  start on. It is not a fault to leave one out, and a brief with none is a list of
  chores.
- *Dates in their life, raised in time*: birthdays, festivals, trips and school dates
  that at least one of their briefs was in time for. *Asked after all the same* is the
  other way round: the brief asks about something their own mail or tasks show is done.
- *Offer time that is taken*, *scold*, and *bring up work that can wait* on a day off or
  a hard one: each should be nought.

The harness prints the app's own warnings as it goes. Read them: a background pass
that gave up says so there and nowhere else.

*Dates in mail on their list* counts what they had written down themselves as well as
what the app made, and *made twice* is a task the app added for something they had.

A reader is a model with opinions. `score.py RUN --rate 30` makes a page of
drafts to rate by hand, and `score.py RUN --agree ratings.json` says how often
the two of you agree.

## Changing a person

Edit the JSON, run `python3 scripts/evals/check.py <name>`, then the test that
needs no model: `cargo test --profile checked -p jatayu-service --test evals`.
A new case is a new thread in `mail.json`, a line for it in `key.json`, and, when
somebody waits for an answer, an entry under `replies` with what they really said.
