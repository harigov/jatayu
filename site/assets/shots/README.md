# assets/shots

The pictures of the app on the home page. Every one is the real interface on
invented data: Sam Weatherby, an illustrator in Lisbon, on Monday, December 7,
2026 (`launch/video/capture/sam/README.md` says who they are and what is true
of them). The Learn videos are filmed on the same week.

All of them come from one script:

```sh
node site/_build/shots.mjs                  # every picture, in both themes
node site/_build/shots.mjs app-mail home    # only these
node site/_build/shots.mjs app-mail-dark    # only that file
node site/_build/shots.mjs --out=/tmp/look  # somewhere else, to look first
```

It needs a copy of the interface running at `http://127.0.0.1:5461` (or
`JL_URL`): see “The app that is filmed” in `launch/video/lessons/README.md`.
Nothing in the product is changed for a picture. What is done before each one,
and where it is cut, is in the table at the top of the script.

## Names

`<name>.webp` is in Paper, and `<name>-dark.webp` is the same in Ink, for a
computer set to dark. `-phone` is a phone’s own screen, shown to phones in
place of a window made small.

| Picture | Where on the page | Shown at |
|---|---|---|
| `home` | Under the headline, until the film is there | 1120 px wide |
| `app-<id>` | Beside the list of apps, one for each | 762 x 640 |
| `app-<id>-phone` | Under the app’s name, on a phone | 393 x 560 |
| `day-brief`, `day-draft`, `day-meeting`, `day-reader` | Beside the hours of the day | 632 px wide |
| `day-…-phone` | The same, on a phone | 393 px wide |
| `phone-home` | Behind the call, on the drawn phone | 264 px wide |

They are drawn at the size they are shown at, twice as sharp, so a word in a
picture is as large as it is in the app.

## When one changes

- The page’s `width` and `height` say each picture’s size, so nothing jumps
  while they load. Change them with it.
- Read its `alt` in `index.html` again: it says what is in the picture, and one
  `alt` covers the window, the phone and both themes.
- Look for a name that is a real company or product, for words from the demo
  data that are not Sam’s, and for anything on screen that claims more than the
  app does.
