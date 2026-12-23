# Ready-made skills

Each `.md` file here is a skill that ships with Jatayu, switched on for
everybody from the start. Settings → Skills lists them under "Ready-made
skills", where the person can switch one off or edit it. Until they edit it,
theirs is whatever the file says in the release they run. See
`src/agent/skill_library.rs`.

A file's name is its slug and fixes the skill's id, which plans refer to, so
renaming a file makes a different skill. Its `name` may change freely.

A file is a front matter block with exactly two keys, then the
instructions:

```
---
name: Decision making
description: Use when ... (when to reach for it, under 400 characters)
---

The instructions, in Markdown, under 20,000 bytes.
```

Only the name and description are in every prompt, so keep the description
short and say what it is not for (just logging a meal, say); the body is read when
`read_skill` loads it. So keep credits out of the body -- they go here and
in `THIRD-PARTY-NOTICES.md`. A new file also needs a line in `FILES` in
`skill_library.rs`; a test fails until it has one. Write a tool's name in
backticks: another test checks that every one named exists.

A coaching skill sets a stance and an order to think in, and leaves the
textbook to the model. Facts earn their place only where a wrong one does
harm (an emergency threshold) or where the common belief is out of date.

## Where they come from

Each skill is written for Jatayu's own tools and storage, adapting the
process of a published skill. Nothing is copied verbatim.

- **socratic-tutor.md** -- adapted from Jane Street's `socratic-tutor`
  (https://github.com/janestreet/agent_skills, MIT, © 2026 Jane Street
  Group, LLC), with ideas from Matt Pocock's `teach`
  (https://github.com/mattpocock/skills, MIT, © 2026 Matt Pocock). Changed
  from the originals: rewritten around Jatayu's notes, which keep a course's
  map and where it stopped, and Practice, which keeps its cards and cases and
  decides when each card is asked again.
- **decision-making.md** -- combines Matt Pocock's `grilling`
  (https://github.com/mattpocock/skills, MIT, © 2026 Matt Pocock), Andy
  Bird's `premortem` (https://github.com/b1rdmania/premortem, MIT, © 2026
  Andy Bird), and `make-life-decision` and `run-decision-journal` from
  https://github.com/hermes-hq/hodios-dist (CC0 1.0). Methods: Gary Klein's
  premortem; Annie Duke's decision journal.
- **meal-planning.md** -- adapted from SkillHub's `meal-and-grocery-planner`
  (https://github.com/iflytek/skillhub, Apache-2.0, © 2026 SkillHub
  contributors). Changed from the original: rewritten for Jatayu's
  Library, calendar, Health and notes, with a disordered-eating safeguard
  added.

- **exercise-coaching.md** (shown as "Fitness coach"), **health-coach.md**
  and **nutrition-coach.md** -- written for Jatayu, with ideas adapted from
  Murph's `training`, `physical-therapy`, `chronic-illness-support`,
  `cardiometabolic-health`, `nutrition-strategy`, `body-composition` and
  `behavior-followthrough` (https://github.com/cobuildwithus/murph,
  Apache-2.0). health-coach.md also draws on Cat Hicks's `informed-patient`
  (https://github.com/DrCatHicks/informed-patient, CC BY 4.0) for weighing
  more than one explanation and preparing for a visit. Changed from the
  originals: rewritten around a private reasoning order, Jatayu's Health,
  goals and notes tools, and its rule that doses and diagnoses are the
  clinician's.
- **financial-coach.md** -- written for Jatayu, with ideas adapted from Open
  Accountant's `debt-payoff` and `financial-goals`
  (https://github.com/openaccountant/skills, MIT, © 2026 Open Accountant)
  and Erich Owens's `personal-finance-coach`
  (https://github.com/erichowens/some_claude_skills, MIT, © 2025 Erich
  Owens).
- **reading-goals.md**, **family-time.md** -- written for Jatayu from general
  knowledge of reading habits and family routines. Nothing is adapted from a published source, so no
  credit is due in this file or in `THIRD-PARTY-NOTICES.md`.
- **planning.md** -- adapted from five published skills, all MIT:
  `personal-quarterly-planner` (https://github.com/jfblg/personal-quarterly-planner-skill,
  © 2026 jfblg) for counting clear weeks before choosing, focus limits and
  naming what is deferred; `premortem`, `aar` and `retro`
  (https://github.com/neurofoo/agent-skills, © 2025) for the critique and the
  look back; `week-plan` and `week-review` (https://github.com/davekilleen/dex,
  © 2026 Dave Killeen) for matching work to the shape of the week and counts
  instead of percentages; `weekly-review-planning`
  (https://github.com/NousResearch/hermes-agent, © 2025 Nous Research) for
  reconciling commitments and approving before changing; and
  `personal-strategic-planning` (https://github.com/krishagel/geoffrey,
  © 2024-2026 Kris Hagel) for the yearly questions. Methods: Gary Klein's
  premortem, the US Army's after-action review, if-then planning (Peter
  Gollwitzer), estimating from one's own record (Kahneman and Tversky).
