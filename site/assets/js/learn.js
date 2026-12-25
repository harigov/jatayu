// The Learn page: one player, and the videos to put in it.
//
// The page is whole without this: the pictures link straight to the files, the
// first video has the browser's own controls, and every transcript is there
// (see the <noscript> in learn/index.html). What this adds is choosing.
//
// - #mail in the address chooses Mail, and choosing Mail puts #mail in the
//   address, so back, forward, a bookmark and "Open in browser" in the app all
//   work. Nothing ever plays but on a press.
// - The files come from a release at deploy time (assets/learn/), so any of
//   them may be missing: each is asked for before it is offered.
//
// Needs site.js first, for `jatayu.exists`.
(() => {
  'use strict'

  const watch = document.querySelector('[data-watch]')
  if (!watch) return
  const { exists } = window.jatayu
  const stage = watch.querySelector('[data-stage]')
  const cover = stage.querySelector('[data-cover]')
  const play = stage.querySelector('[data-play]')
  const say = watch.querySelector('[data-say]')
  const lessons = new Map([...watch.querySelectorAll('[data-lesson]')].map((el) => [el.dataset.lesson, el]))
  const tiles = new Map([...document.querySelectorAll('[data-videos] [data-to]')].map((el) => [el.dataset.to, el]))
  const first = lessons.keys().next().value
  const title = document.title

  let id = null
  let video = null
  let captions = false
  // After a video fails: puts it back to be tried again, from where it stopped.
  let again = null

  const clock = (s) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`

  // ---- The player ----

  /** A new <video> for each choice: nothing of the last one can stay behind. */
  function put(files, posterUrl, has, title) {
    const v = document.createElement('video')
    v.preload = 'none'
    v.playsInline = true
    v.setAttribute('aria-label', title)
    if (has.poster) v.poster = posterUrl
    for (const [ext, type] of [['webm', 'video/webm'], ['mp4', 'video/mp4']]) {
      if (has[ext] === false) continue
      const s = document.createElement('source')
      s.src = `${files}.${ext}`
      s.type = type
      v.append(s)
    }
    if (has.vtt !== false) {
      const t = document.createElement('track')
      Object.assign(t, { kind: 'captions', src: `${files}.vtt`, srclang: 'en', label: 'English' })
      v.append(t)
      t.track.mode = captions ? 'showing' : 'disabled'
    }
    // The last file tried has failed too, or the one that played has stopped.
    const lost = () => {
      if (v !== video) return
      const at = v.currentTime
      failed(() => {
        put(files, posterUrl, has, title)
        return at
      })
    }
    ;[...v.querySelectorAll('source')].at(-1).addEventListener('error', lost)
    v.addEventListener('error', lost)
    // The player has a captions control of its own. They say the same.
    v.textTracks.addEventListener('change', () => {
      if (v !== video || !v.textTracks[0]) return
      captions = v.textTracks[0].mode === 'showing'
      lessons.get(id).querySelector('[data-captions]')?.setAttribute('aria-pressed', String(captions))
    })
    v.addEventListener('play', started)
    v.addEventListener('timeupdate', () => v === video && marks())
    v.addEventListener('seeking', () => v === video && marks())
    video?.remove()
    video = v
    again = null
    cover.after(v)
  }

  function started() {
    stage.classList.add('playing')
    play.hidden = true
    video.controls = true
  }

  /** Play, from `at` seconds if that is said. Only ever from a press. */
  function start(at) {
    if (again) {
      const stopped = again()
      if (at === undefined && stopped > 0) at = stopped
      tell('')
    }
    if (!video) return
    started()
    if (at !== undefined) {
      if (video.readyState > 0) video.currentTime = at
      else video.addEventListener('loadedmetadata', () => (video.currentTime = at), { once: true })
    }
    video.play().catch(() => {})
  }

  /** A line on the card, and read out. None when there is nothing to say. */
  function tell(what) {
    let note = cover.querySelector('em')
    if (!what) note?.remove()
    else if (!note) cover.append((note = document.createElement('em')))
    if (what) note.textContent = what
    say.textContent = what
  }

  /** What the button on the card says. */
  function offer(word) {
    const lesson = lessons.get(id)
    const name = lesson.querySelector('h2').textContent
    play.querySelector('[data-word]').textContent = word
    const length = play.querySelector('[data-length]')
    length.textContent = clock(+lesson.dataset.seconds)
    length.hidden = word !== 'Play'
    play.setAttribute('aria-label', word === 'Play' ? `Play ${name}, ${lesson.dataset.said}` : `${word}: ${name}`)
  }

  /** It would not play, which may pass: the card is back, with a button. */
  function failed(retry) {
    const here = stage.contains(document.activeElement)
    video.remove()
    video = null
    again = retry
    stage.classList.remove('playing')
    offer('Try again')
    play.hidden = false
    tell('This video won’t play here. Check your connection and try again.')
    if (here) play.focus({ preventScroll: true })
  }

  /** Nothing to play: the card stays, says so, and offers no button. */
  function missing(why) {
    play.hidden = true
    tell(why)
    const lesson = lessons.get(id)
    lesson.querySelectorAll('[data-at]').forEach((a) => a.removeAttribute('href'))
    const cc = lesson.querySelector('[data-captions]')
    if (cc) cc.hidden = true
    waiting = false
  }

  /** The part it is in, marked in the list. */
  function marks() {
    const parts = [...lessons.get(id).querySelectorAll('[data-at]')]
    const now = parts.filter((a) => +a.dataset.at <= video.currentTime + 0.25).at(-1)
    parts.forEach((a) => (a === now ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current')))
  }

  // ---- Choosing ----

  async function choose(next) {
    if (next === id) return
    const lesson = lessons.get(next)
    lessons.get(id)?.classList.remove('on')
    lessons.get(id)?.querySelectorAll('[aria-current]').forEach((a) => a.removeAttribute('aria-current'))
    tiles.get(id)?.removeAttribute('aria-current')
    id = next
    lesson.classList.add('on')
    const tile = tiles.get(id)
    tile.setAttribute('aria-current', 'true')

    const name = lesson.querySelector('h2').textContent
    document.title = id === first && !location.hash ? title : `${name}, on Learn Jatayu`
    say.textContent = ''
    again = null

    // The card, drawn: what is seen until its own picture has come.
    video?.remove()
    video = null
    stage.classList.remove('playing')
    stage.style.setProperty('--hue', tile.style.getPropertyValue('--hue'))
    cover.replaceChildren(tile.querySelector('.sym, img').cloneNode(true))
    const words = document.createElement('strong')
    words.textContent = name
    const promise = document.createElement('span')
    promise.textContent = lesson.dataset.promise
    cover.append(words, promise)
    play.hidden = true
    offer('Play')

    const { files } = lesson.dataset
    const posterUrl = lesson.dataset.poster ?? `${files}.jpg`
    const [mp4, webm, vtt, poster] = await Promise.all([`${files}.mp4`, `${files}.webm`, `${files}.vtt`, posterUrl].map(exists))
    if (id !== next) return
    if (mp4 === false && webm === false) return missing(lesson.querySelector('.fold') ? 'This video isn’t up yet. Its transcript is below.' : 'This video isn’t up yet.')
    put(files, posterUrl, { mp4, webm, vtt, poster }, name)
    const cc = lesson.querySelector('[data-captions]')
    if (cc) {
      cc.hidden = vtt === false
      cc.setAttribute('aria-pressed', String(captions))
    }
    play.hidden = false
    if (waiting) {
      waiting = false
      play.focus({ preventScroll: true })
    }
  }

  /** The one the address names, the first when it names none. An address that is
   *  for something else, as "Skip to content" is, keeps what was chosen, and
   *  remembers it for when somebody comes back to it. */
  const named = () => {
    const hash = location.hash.slice(1)
    if (!hash || lessons.has(hash)) return hash || first
    if (!lessons.has(history.state?.video)) history.replaceState({ video: id ?? first }, '')
    return history.state.video
  }

  // Somebody chose with a press, so the player comes into sight and has the
  // keyboard. Back, forward and a new address change what is in it, and only
  // bring it into sight when it is out of it.
  let waiting = false
  function arrive() {
    const next = named()
    const pressed = waiting
    if (next === id) waiting = false
    void choose(next)
    if (!pressed) {
      // Once back and forward have put the page where it was.
      requestAnimationFrame(() => requestAnimationFrame(() => {
        if (stage.getBoundingClientRect().bottom < 160) watch.scrollIntoView({ block: 'start' })
      }))
      return
    }
    watch.scrollIntoView({ block: 'start' })
    if (play.hidden) lessons.get(next).querySelector('h2').focus({ preventScroll: true })
    else {
      waiting = false
      play.focus({ preventScroll: true })
    }
  }

  for (const a of document.querySelectorAll('[data-to]')) {
    a.href = `#${a.dataset.to}`
    a.addEventListener('click', (e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.button) return
      waiting = true
      // Already in the address: no change will be told of.
      if (location.hash === `#${a.dataset.to}`) arrive()
    })
  }
  window.addEventListener('hashchange', arrive)

  play.addEventListener('click', () => {
    start()
    video?.focus({ preventScroll: true })
  })

  for (const [name, lesson] of lessons) {
    for (const a of lesson.querySelectorAll('[data-at]')) {
      a.addEventListener('click', (e) => {
        if (e.ctrlKey || e.metaKey || e.shiftKey || e.button) return
        e.preventDefault()
        start(+a.dataset.at)
        stage.scrollIntoView({ block: 'nearest' })
      })
    }

    const cc = lesson.querySelector('[data-captions]')
    cc?.addEventListener('click', () => {
      captions = !captions
      cc.setAttribute('aria-pressed', String(captions))
      const track = video?.textTracks[0]
      if (track) track.mode = captions ? 'showing' : 'disabled'
    })

    const copy = lesson.querySelector('[data-copy]')
    if (!copy || !navigator.clipboard) continue
    copy.hidden = false
    const label = copy.querySelector('span')
    copy.addEventListener('click', async () => {
      const done = await navigator.clipboard.writeText(`${location.href.split('#')[0]}#${name}`).then(() => true, () => false)
      label.textContent = done ? 'Copied' : 'Can’t copy'
      say.textContent = done ? 'Link copied.' : 'Can’t copy the link.'
      setTimeout(() => (label.textContent = 'Copy link'), 2000)
    })
  }

  // The film's own picture, where it has one.
  const reel = document.querySelector('[data-reel]')
  if (reel) {
    void exists(reel.dataset.reel).then((there) => {
      if (there === false) return
      const picture = new Image()
      picture.alt = ''
      picture.loading = 'lazy'
      picture.className = 'reel-poster'
      picture.addEventListener('error', () => picture.remove())
      picture.src = reel.dataset.reel
      reel.append(picture)
    })
  }

  // The static player gives way to this one.
  stage.querySelector('[data-video]')?.remove()
  lessons.get(first).classList.remove('on')
  void choose(named())
})()
