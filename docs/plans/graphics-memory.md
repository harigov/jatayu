# The window's graphics memory

Built 31 Dec 2026. On Linux the window held about 1 GB of the graphics card,
which the local speech and voice models need too. It now holds about 270 MB in a
3440×1408 window with a dark glass theme. What was found, what was done about
it, and how to measure it again.

## What was wrong

**Closed 3D views were never let go of.** Each visit to Health left over 30 MB
behind (the body), and each visit to the Assistant some more (the bird), until
the program ended. Two things in three.js 0.186 hold a view:

- One small table of numbers for physical materials, shared by every renderer on
  the page. Each renderer listens to it and none stops listening when it is
  disposed of, so the table holds the renderer, its canvas and its context.
- The studio room a view is lit by (`RoomEnvironment`), when it is not disposed
  of.

Twenty visits to Health went from 285 MB to 963 MB. With the fix they end at
342 MB, and of 29 contexts made in one run only the one on screen is left.

**Two painting threads.** WebKitGTK paints with the graphics card on two threads,
and each keeps its own store of what it draws with.

**Inset shadows on large panels.** The line of light round a panel and along a
card's top was an inset `box-shadow`. On something large with round corners that
costs tens of megabytes. An `outline`, or the colour of a border, draws the same
line for almost nothing.

## What was done

- `ui/src/lib/ui/three-view.ts` is the only place that opens, lights and closes a
  3D view. Closing one disposes of the room's light and of the shared table,
  shrinks the canvas and gives the context back. A view still on screen takes the
  table up again the next time it draws. `ui/scripts/three-view.test.mjs` runs
  real renderers on a pretend context and counts who still listens, so an upgrade
  of three.js that moves the table fails there.
- `paint_on_one_thread` in `crates/jatayu-app/src/desktop/os/linux.rs` sets
  `WEBKIT_SKIA_GPU_PAINTING_THREADS=1` unless it is set already.
- A panel's line is a theme token, `--shell-line`, drawn as an outline.
  `--card-edge` is the colour of a card's top border. The glass themes' panels
  cast no shadow, apart from the small one Mica copies from Windows.
  `themes.test.mjs` keeps both tokens out of `box-shadow`.

| With the leak fixed, after two rounds of every app   | At rest    | During    |
| ---------------------------------------------------- | ---------- | --------- |
| Two painting threads                                 | 470–479 MB | 553–578   |
| One                                                  | 335        | 412–433   |
| One, and no panel shadow                             | 336        | 417–438   |
| One, and the panel's line as an outline              | 296        | 382–398   |
| The same, and the card's as a border                 | 287        | 379–384   |
| The same, and no panel shadow: what ships (Tide)     | 266–278    | 355–379   |

Pages open as quickly with one thread as with two (about 80 ms), and as few
frames of a scroll come late (3 to 5%).

In a light glass theme (Lagoon) the ring and small shadow outside each panel cost
another 40 MB, so those themes have one faint dark line instead: 340 MB came down
to 302.

## What was ruled out

- **Too many painters, each with a 256 MB store.** The first guess. A longer run
  climbed with any number of them, which is a leak and not a store.
- **Dropping the shadow alone.** It saves nothing while the line is an inset
  shadow (335 and 336), and about 20 MB once it is not.
- **Upgrading three.js.** Not now. A later version seems to let go of the table
  itself (read, not tried). `closeRenderer` does no harm there.

## Measuring it again

- Run the interface in WebKitGTK, not in Chromium: another browser says nothing
  about this. A bare GTK window on a hidden GNOME session is enough, with the
  page from `npm run dev`.
- Read the web process's own memory in `nvidia-smi`, at rest and during.
- Do many rounds. One visit to a page cannot tell a store that fills up from a
  leak. Twenty can.
- One window at a time, and not while something is compiling.

Not measured: macOS and Windows, whose webviews paint in their own way, and a
card that is not NVIDIA's. The leak was the same everywhere.
