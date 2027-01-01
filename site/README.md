# The Jatayu site

The project’s web pages, live at https://getjatayu.app/: a home page, a
Learn page, the privacy policy and the terms, one stylesheet, two small scripts, and the app’s own brand assets
and fonts. The HTML is written by hand. No framework, no build step, nothing
fetched from anywhere else (but by [the player](#the-player)), no cookies,
analytics or trackers.
`.github/workflows/pages.yml` publishes it to GitHub Pages.

```
index.html            the home page
learn/index.html      the Learn page: eighteen short videos and the film
privacy/index.html    the privacy policy
terms/index.html      the terms
watch/                the page the app plays a video in (see “The player”)
oauth/client.json     who Jatayu is, for services people sign in to (see below)
404.html              self-contained (served at any missing path)
site.webmanifest      name, colors, icons
favicon.ico           from ui/public
CNAME                 the domain, getjatayu.app
assets/css/site.css   all the styling
assets/js/site.js     the home page: the download for this computer, the list of apps, the film
assets/js/learn.js    the Learn page: choosing a video, its captions and chapters
assets/fonts/         Inter and Source Sans 3 (woff2, OFL-1.1, licenses beside them)
assets/brand/         icon.svg (the master icon), tile.svg, tile-feathers.svg, wing.svg
assets/icons/         PNG icons from ui/public
assets/og*.png        the 1200x630 link-preview cards (source: _build/og-card.html)
assets/shots/         pictures of the app (see its README)
assets/film/          the launch film, filled in at deploy time (see its README)
assets/learn/         the Learn videos, filled in at deploy time (see its README)
_build/               what makes the pictures, the cards and the list of videos, and fetches the films; not deployed
```

Every URL in the pages is relative, so they work under the domain, as a
project page (`https://harigov.github.io/jatayu/`), or from any folder on
disk. The link-preview tags (`og:image`, `og:url`, `twitter:image`) need
absolute URLs; the workflow fills in the address Pages reports when it
deploys.

## Who Jatayu is

`oauth/client.json` is Jatayu’s client ID at every service that reads one
(`docs/plans/connections.md`, *The client document*). **Never move or rename
it**: the sign-ins people have made name its address. Its `client_id` has to
be that address to the letter. Services keep a copy for a while, so a change
can take a day to be seen, and taking a return address out of it breaks
whoever uses that one.

## How it looks

Like the app: `docs/plans/design-language.md`. The page is the app’s default
theme, Paper, and its dark counterpart, Ink, for somebody whose computer is
set to dark. The tokens at the top of `site.css` are those themes’ values.

- One accent, for the one filled button on a screen, for links and for focus.
  Each app’s color is a mark (its symbol), never a wash. Gold is Jatayu’s own
  and is only on its icon.
- The film is the one dark thing on a light page. It sits in a frame of paper
  with its caption, like a plate in a book.
- One left edge, from the bar to the foot. Sizes come from the scale in
  `site.css`; a new section should not need a new one.
- Words follow `docs/plans/words.md`.

## Preview it

```sh
node ui/node_modules/vite/bin/vite.js preview --outDir site --port 8000
# open http://localhost:8000/
```

Run it from the repository root, after `npm ci` in `ui`. `python3 -m http.server`
serves the pages too, but it can't start a video partway through, so chapters
don't work with it.

To check it under a sub-path, the way a project page is served, use
`--outDir .` instead and open `http://localhost:8000/site/`.

Without the film and the videos, the home page shows Home where the film goes,
and Learn says that a video isn’t there. A handful of requests for them come
back 404 in the console, which is expected. To see them, put the files in
`assets/film/` and `assets/learn/`; the `.gitignore` keeps them out of commits.

## The player

`watch/` is not a page to visit. When somebody presses Play on a video, in a
conversation or where they linked to it, a page of the app’s own frames this
one (`crates/jatayu-server/src/routes/video.html`), and this one frames
YouTube’s player. It exists because YouTube plays only on a page that says
which site it is, and the app’s windows on Linux, a Mac and an iPhone have no
address YouTube accepts.

- **Every copy of the app already installed depends on it.** Its address, and
  the words after the `#` that name the video (`#youtube=<id>&start=<seconds>`),
  must go on working. Add to them; never rename or move them.
- The video is named after the `#` because that part of an address stays in the
  browser. The site is not told what anybody watches.
- It loads one script of its own and one site’s player, and its policy lets it
  load nothing else. Keep it that way: it is open inside the app’s windows.

## The Learn page

`_build/learn.mjs` writes the list of videos into `learn/index.html`, the six
on the home page into `index.html`, and the symbols into both, between comments
like `<!-- learn:videos -->`. Everything outside those comments is written by
hand, and nothing inside them should be. On Learn each group is a heading
beside its rows, and the film stands under them on a dark plate.

```sh
(cd launch/video && node scripts/lessons.mjs data)   # writes lessons/index.json
node site/_build/learn.mjs                           # puts it in the pages
node site/_build/learn.mjs --check                   # says whether the pages are up to date
```

Run it after a video’s title, promise, chapters, length or words change, or
after a symbol does in `ui/src/lib/symbols.ts`, and commit what it writes with
`lessons/index.json`. The Check workflow runs `--check` on every change, and
Pages runs it again and publishes nothing when they differ. `data` goes by the
films as they were rendered, so a transcript nobody said cannot go out. A
video’s address is `learn/#<id>`, so keep an id once it has been shared.

## The film and the videos

They are too big for git, so they live on two GitHub releases and the workflow
copies them in at deploy time (`_build/fetch.sh`). Both can be pre-releases;
they are not software releases, so do not make either “latest”.

**Put the files on the release before the page that names them reaches
`main`.** A push that touches `site/` publishes at once, and until the files
are there Learn lists videos it can’t play. What isn’t on a release is a
warning on the run. GitHub not answering is not the same thing: that is tried
three times and then stops the deploy, so the site keeps what it had.

- **`launch-film`**, with exactly these names:
  - `jatayu-film.mp4`: the main cut, H.264/AAC, 16:9 (1920x1080)
  - `jatayu-film.webm`: the same cut in VP9 or AV1 with Opus (optional, smaller)
  - `jatayu-film.vtt`: English captions for it (WebVTT)
  - `poster.jpg`: the film’s poster frame, 1920x1080
- **`learn-videos`**: `<id>.mp4`, `<id>.webm`, `<id>.vtt` and `<id>.jpg` for
  each video, as `launch/video/out/web/learn/` holds them.

The film’s length (3:24) and the sentence about what is in it are typed by hand,
in `index.html` and at the top of `_build/learn.mjs`. When the film is cut
again, change them there, and look at its `poster.jpg`: that is the largest
picture on the home page.

After changing either, run the workflow by hand on `main`: Actions, **Pages**,
**Run workflow**. Publishing a release does not redeploy by itself: a release
event runs on the tag, and the `github-pages` environment only deploys from
`main`.

Whatever is missing, the pages cope: no film, and the home page shows a picture
of Home instead; no poster, and the player shows the first frame; no video, and
Learn says so and still gives its words to read. Nothing plays by itself.

```sh
gh release create launch-film --prerelease --latest=false --title "Launch film" \
  --notes "Video files for the web page; not a software release." \
  jatayu-film.mp4 jatayu-film.webm jatayu-film.vtt poster.jpg
gh release create learn-videos --prerelease --latest=false --title "Learn videos" \
  --notes "Video files for the web page; not a software release." \
  launch/video/out/web/learn/*
gh workflow run pages.yml --ref main
# later, to replace one:
gh release upload learn-videos launch/video/out/web/learn/mail.* --clobber
gh workflow run pages.yml --ref main
```

GitHub Pages publishes at most 1 GB, so keep the two formats of all the videos
together well under that.

## Pictures and preview cards

- `node site/_build/shots.mjs` makes every picture of the app, in Paper and in
  Ink; see `assets/shots/README.md`. When a picture changes, read its `alt` in
  `index.html` again.
- `assets/og.png` and `assets/og-learn.png` are rendered from
  `_build/og-card.html` with headless Chrome (the command is at the top of that
  file).
- The phones beside 5:30 PM are drawn in HTML, from the app’s own
  `IncomingCall.svelte` and `ToolCard.svelte`. If either changes, change them.

## GitHub Pages and the domain

Settings, Pages, Build and deployment, Source: **GitHub Actions**. The
`github-pages` environment only deploys from `main`. The domain is the one line
in `CNAME`, and the same in Settings, Pages; `CNAME.example` says what its DNS
needs. Nothing in the pages assumes where they are served from.

## What the words may claim

Every claim is checked against the code and against `ui/src/help/`, and should
be again when either changes. In particular:

- “Your vault” is encrypted. The Files folder is an ordinary folder, unless you
  choose otherwise.
- “Your own AI account, or no account at all”: every kind of model can run on
  the person’s own computer. Not “everything runs offline”.
- “Speaks up on your terms”, not “only when something matters”.
- Jatayu itself never sends mail to somebody else without a yes. Another AI
  tool you connect can be allowed to send without asking, and a service you
  connect can be allowed to act without asking. The page says both.
- The privacy policy says only what the code does, and changes with it. Its
  date changes when its words do.
- Windows is alpha. The phone apps are “coming soon”.
- The table under Privacy is the everyday part of the tables in
  `ui/src/help/privacy.md`, in its words. “No server of ours that holds your
  data”, not “no server”: notifications go to a phone through a relay.
- Jatayu asks before it records a meeting, unless somebody chose Always. The
  card comes a minute before (`OFFER_LOOKAHEAD_SECS`).
- What each system needs: macOS from `minimumSystemVersion` in
  `crates/jatayu-app/tauri.conf.json`, and the file names from `release.yml`.
- The phone apps are not in the app stores yet.
