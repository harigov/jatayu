# assets/learn

Empty in git, on purpose. At deploy time `.github/workflows/pages.yml` copies
the Learn page's videos here from the GitHub release tagged `learn-videos`:
every `.mp4`, `.webm`, `.vtt` and `.jpg` on it. Each file is optional and the
page copes with any of them missing.

`<id>` is a lesson's id in `launch/video/lessons/order.json`: `mail`,
`first-day` and so on.

| File | What | Without it |
|---|---|---|
| `<id>.mp4` | The video, H.264 + AAC, 1920x1080 | The `.webm` plays, or the page says the video isn’t there |
| `<id>.webm` | The same, in VP9 or AV1 + Opus | The `.mp4` plays |
| `<id>.vtt` | English captions, WebVTT | No **Captions** button |
| `<id>.jpg` | Its first picture, 1280x720 | The page’s own cover stays: the symbol, the title and the promise |

How the page decides (in `assets/js/learn.js`): it asks for each file with a
`HEAD` request when a lesson is chosen. Nothing plays until it is pressed.

They are made in `launch/video/` (`node scripts/lessons.mjs render`, then
`encode`, which leaves them in `out/web/learn/`). To preview them here, copy
that folder’s files in; the `.gitignore` keeps them out of commits. To publish
them, see `site/README.md`.
