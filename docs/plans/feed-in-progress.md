# In progress, For me, and teaching the Feed what you want

> Agreed with the owner on 15 December 2026. He had written no ranking
> phrases, so Recommended was newest first; and nothing showed what he was
> partway through.

## What was wrong

1. **Progress was recorded and never shown as a list.** Every episode, article,
   recording and library item read through the Feed leaves a `Consumption`
   with how far and where. Only History showed it, mixed with everything
   finished. Documents read in the reader kept their page in the file's
   properties and appeared nowhere in the Feed at all.
2. **Interest was a separate page that needed phrases typed by hand.**
   Recommended only ordered unread stories of the last week by criteria
   written in Settings → Feed; with none written it was newest first. Inside
   one show, or under Podcasts, there was no way to sort by interest at all.

## What was decided

- **In progress covers the Feed, documents and the Library.**
  - An **In progress** chip on every list (Unread · In progress · All · Saved):
    the stories of that scope started and not finished, most recently
    touched first, each with how far and how much is left.
  - An **In progress** page in the Feed's sidebar (between Up Next and
    Recommended): everything partway through, wherever it lives — episodes,
    articles, recordings, documents in Files, books on a shelf — with Resume.
  - A **Continue** strip at the top of Up Next: what is playing now and the
    three most recently touched, with "See all".
  - **Show in Feed** from the player: the episode in its show's list.
- **"Started"** is `Consumption::in_progress`: a recording heard or stood in
  for 20 s or more, something read 5% or more of the way (or a page past the
  first, or a sentence into a reading aloud), not finished, and touched in the
  last 60 days. Older than that it was put down, not paused.
- **Documents join the Feed's memory.** `save_reader_position` also keeps a
  `Consumption` (mode read, `page`, `pages`, `progress = page / pages`,
  finished on the last page): of the library item when the file is one
  item's, of the file otherwise. Only for files of the folder's own (origin
  Files, Found or Feed): a clinical document, a mail attachment or a journal's
  picture must not appear in the Feed's record. So documents now show in
  History too. A record of a file or a library item is only ever shown to a
  caller that may see the file (Files scope and its origin) or the Library:
  `in_progress`, `list_consumed` and `get_consumption` all apply the same rule,
  so a connection with only the Feed never learns a document's name.
- A library item marked as being read/watched/played now (`Active`) with no
  record of its own is listed from its shelf, with its own progress
  ("page 120 of 300", "episode 4"). One whose record says finished (Mark
  finished on the In progress page) is not, even while its shelf still says
  Active.
- **For me** is a sort on every list (Newest · For me · Points on Hacker
  News), and the order of Recommended and of what tops up Up Next. One score
  from -1 to 1 blends:
  - the criteria's rank, when there are criteria and the story was answered
    (weight 0.5);
  - the source's **affinity** from what was done with it (0.35 with criteria,
    0.7 without): finished counts for, started-and-dropped against, how many
    of its recent stories were started at all; plus the person's own **lean**
    ("More from this show" / "Less from this show");
  - **how new** it is (the rest): half-life 7 days.
  A finished story sorts last; one partway through gets a small lift.
- **Every reason can be checked.** A criterion in the person's words, a goal,
  or what they did: "You finish most of The Daily", "You started 8 of its last
  10", "You asked for more of this".
- A list sorted For me is one page of up to 200, best first, read from the
  newest 500 that match. Stories there with no current rank are asked of the
  ranker ahead of its own window (`rank::want`), so an old episode of a show
  gets answered when somebody sorts that show For me. "Ordering N more…"
  counts only what the ranker will answer: nothing with no model to ask, and
  no newsletter mail's gate holds back.
- **Suggested phrases.** Once a week, and when somebody presses Suggest, the
  Small model reads the titles of what was finished or mostly read lately and
  of what was dropped, and proposes up to six descriptions of the kind a
  criterion is (of the story, never of the person), each with what it was
  drawn from. They wait in Settings → Feed and in Recommended's note: Add
  makes one a criterion, Not for me means never again. Newsletters are left
  out of what the model reads unless mail's own gate lets them go, as ranking
  does, and a document in Files never goes at all: its name is the person's
  own. Books and other library items do.

## The contract

### Core (`jatayu-core`)

- `news::listening`: `STARTED_MS`, `READ_STARTED`, `IN_PROGRESS_DAYS`;
  `Consumption.page`, `.pages`; `Consumption::heard_ms`, `::in_progress(now)`;
  `ConsumedQuery.unfinished_only` (SQL: `finished = false`).
- `news::settings`: `FeedSettings.suggestions: Vec<CriterionSuggestion>`,
  `.declined: Vec<String>`, `.suggested_at`, `.leans: Vec<SourceLean>`,
  `FeedSettings::lean_of`, `MAX_SUGGESTIONS` (6), `MAX_DECLINED` (200).
- `Vault::save_feed_settings` keeps `declined`, `suggested_at`, `leans` and
  `suggestions` as stored (dropping suggestions now among the criteria);
  `Vault::set_criterion_suggestions`, `::answer_suggestion`, `::set_source_lean`
  are the only writers of those.

### Service (`jatayu-service`)

| Command | Effect | Args | Returns | Module |
|---|---|---|---|---|
| `in_progress` | read | `limit?` (100, ≤ 200) | `InProgress[]` | `news::progress` |
| `stories_for_me` | read | `query: StoryQuery`, `limit?` (100, ≤ 200) | `ForMePage` | `news::interest` |
| `suggest_criteria` | write, Settings | — | `FeedSettings` | `news::suggest` |
| `answer_suggestion` | write, Settings | `id`, `accept` | `FeedSettings` | vault |
| `set_source_lean` | write, Settings | `source`, `lean` (-1/0/1) | `FeedSettings` | vault |

All in `domains/feedprogress.rs`. `Recommendation` gains `interest: f32` (the
blended score it is ordered by); `score` keeps meaning the criteria's rank.

### Interface (`ui/`)

- `lib/inprogress.svelte.ts`: `inProgress.items`, `load`, `watch`,
  `storiesIn(sources)`, `recent(n, except)`, `resume`, `markFinished`, `reset`.
- `lib/feed.svelte.ts`: `FEED_FILTERS` gains `progress`; `FeedSort` gains
  `forme`; `FeedScope` gains `{ kind: 'inprogress' }`; `feed.interestOf(id)`,
  `feed.forMeWaiting`, `feed.reveal(id)`, `feed.leanOf(source)`,
  `feed.setLean(source, lean)`.
- `lib/upnext.svelte.ts`: `upnext.suggestNow()`, `upnext.suggesting`,
  `upnext.answerSuggestion(id, accept)` (settings reloaded from the answer).
- Pure helpers in `lib/feed.ts`: `inProgressLine(entry)` (fraction + "32 min
  left" / "Page 47 of 300" / "40% read" / "Episode 4"), `inProgressKind(entry)`
  (episode, video, article, recording, document, book) and its icon,
  `leanLabel`; `rankingNote` says "by the shows you finish" rather than
  "newest first" when there are no criteria.

## Not done

- Per-story "more like this" that writes a criterion: the lean is per source,
  and suggestions cover topics.
- Anything from the assistant's own memory of tastes: the suggestion pass
  reads only what the Feed recorded.
