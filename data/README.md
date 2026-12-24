# Made-up data

What the application is tried and tuned on. **Nobody in here is real**: every
person, company, address, phone number and message was made up for this
repository. Addresses and links end in `.example`, which nobody can own, and
phone numbers are `555-01xx`. Real mail, notes or recordings, anybody's, never
go in this folder.

| Folder | What is in it | Used by |
|---|---|---|
| [`personas/`](personas) | People, each with a life (goals, tasks, a calendar, notes), two weeks or more of mail, and the answers: what waits on them, what they really replied, what a good brief says | `crates/jatayu-service/tests/evals.rs` and [`scripts/evals/`](../scripts/evals/README.md); the files are described in [`FORMAT.md`](../scripts/evals/FORMAT.md) |

New kinds of data, such as recordings of voices, get a folder of their own here
and a line in the table. Text belongs in the repository; anything that would add
more than a few megabytes is downloaded by a script that pins its address and
checksum instead, as the wake-word training data is (`scripts/wakeword/`).
