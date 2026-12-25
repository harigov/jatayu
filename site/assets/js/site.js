// Jatayu, the site: the few things a static page cannot do by itself.
//
// - Give the bar a hairline once the page has moved, and keep one filled
//   button on the screen: the bar's Download, when no other is in sight.
// - Offer the download for the computer in front of you.
// - Find out whether the film has been published yet (assets/film/ is filled
//   from a GitHub release at deploy time, so it may well be empty) and put
//   it at the top of the page, or leave the still of the app there.
//
// No dependencies, no network beyond this site's own files, no storage.
(() => {
  'use strict'

  // Is a file there? true; false; or null: cannot tell (file://, offline).
  const cache = new Map()
  function exists(url) {
    if (!cache.has(url)) {
      cache.set(
        url,
        fetch(url, { method: 'HEAD', cache: 'no-cache' })
          .then((r) => r.ok)
          .catch(() => null),
      )
    }
    return cache.get(url)
  }
  window.jatayu = { exists }

  // ---- The bar ----
  const bar = document.querySelector('[data-bar]')
  if (bar && 'IntersectionObserver' in window) {
    const top = document.createElement('div')
    top.setAttribute('aria-hidden', 'true')
    top.style.cssText = 'position:absolute;top:0;left:0;width:1px;height:8px;pointer-events:none'
    document.body.prepend(top)
    new IntersectionObserver(([e]) => bar.classList.toggle('scrolled', !e.isIntersecting)).observe(top)

    const button = bar.querySelector('[data-get]')
    const seen = new Set()
    const io = new IntersectionObserver((entries) => {
      for (const e of entries) e.isIntersecting ? seen.add(e.target) : seen.delete(e.target)
      button.classList.toggle('main', seen.size === 0)
    })
    if (button) document.querySelectorAll('[data-downloads]').forEach((el) => io.observe(el))
  }

  // ---- The computer in front of you ----
  function computer() {
    const said = navigator.userAgentData
    const p = `${(said && said.platform) || navigator.platform || ''} ${navigator.userAgent}`
    if ((said && said.mobile) || /android|iphone|ipad|ipod/i.test(p) || (/mac/i.test(p) && navigator.maxTouchPoints > 1)) return 'phone'
    if (/mac/i.test(p)) return 'mac'
    if (/win/i.test(p)) return 'windows'
    return /linux|x11/i.test(p) ? 'linux' : ''
  }
  const here = computer()
  for (const list of document.querySelectorAll('[data-downloads]')) {
    const mine = list.querySelector(`[data-for="${here}"]`)
    if (mine) {
      list.querySelectorAll('.main').forEach((b) => b.classList.remove('main'))
      mine.classList.add('main')
    }
    // At the top of the page, only the one that is wanted: the others are under
    // Get Jatayu, with what each needs. A phone cannot use any of them.
    if (list.classList.contains('downloads') && (mine || here === 'phone')) {
      for (const b of list.querySelectorAll('[data-for]')) b.hidden = b !== mine
    }
  }
  const phone = document.querySelector('[data-phone]')
  if (phone && here === 'phone') {
    phone.previousElementSibling.hidden = true
    phone.hidden = false
  }

  // ---- The apps' window ----
  // The list is <details>, one open at a time, and works by itself. Beside a
  // pane, though, pressing the open one again must not leave the pane empty.
  const apps = [...document.querySelectorAll('.app')]
  const wide = window.matchMedia('(min-width: 860px)')
  for (const app of apps) {
    const summary = app.querySelector('summary')
    summary.addEventListener('click', (e) => {
      if (app.open && wide.matches) e.preventDefault()
    })
    // For a browser that does not know details[name] yet.
    app.addEventListener('toggle', () => {
      if (app.open) apps.forEach((a) => a !== app && (a.open = false))
      else if (wide.matches && !apps.some((a) => a.open)) app.open = true
    })
    // Its picture is on its way before it is asked for.
    const soon = () => app.querySelectorAll('img').forEach((i) => (i.loading = 'eager'))
    summary.addEventListener('pointerenter', soon, { once: true })
    summary.addEventListener('focus', soon, { once: true })
  }

  // ---- The film, at the top of the page ----
  const FILM = 'assets/film/'
  async function film() {
    const stage = document.querySelector('[data-film]')
    const video = stage && stage.querySelector('[data-film-video]')
    if (!video) return
    const still = stage.querySelector('[data-film-still]')
    const play = stage.querySelector('[data-film-play]')
    const go = document.querySelector('[data-film-go]')
    const caption = stage.querySelector('[data-film-caption]')

    // No film: the still stays, and nothing else shows.
    const without = () => {
      video.remove()
      if (play) play.remove()
      if (go) go.remove()
      if (caption) caption.remove()
      if (still) still.hidden = false
    }

    const sources = [...video.querySelectorAll('source')]
    const found = await Promise.all(sources.map((s) => exists(s.getAttribute('src'))))
    if (found.every((f) => f === false)) return without()

    // Only what is there: no wasted requests, no broken poster frame.
    sources.forEach((s, i) => found[i] === false && s.remove())
    const poster = await exists(FILM + 'poster.jpg')
    if (poster === false) {
      video.removeAttribute('poster')
      video.preload = 'metadata' // the first frame, in the poster's place
    }
    const track = video.querySelector('track')
    if (track && (await exists(track.getAttribute('src'))) === false) track.remove()

    // Where HEAD could not tell (opened from disk), the media's own error says.
    const last = video.querySelector('source:last-of-type')
    if (last) last.addEventListener('error', without)

    video.hidden = false
    if (still) still.hidden = true
    if (caption) caption.hidden = false
    if (!play) return
    // The button stands alone on the poster; the player's own controls come
    // the moment it plays.
    video.controls = false
    play.hidden = false
    const start = () => {
      video.controls = true
      const p = video.play()
      if (p && p.catch) p.catch(() => {})
      video.focus({ preventScroll: true })
    }
    play.addEventListener('click', start)
    video.addEventListener('play', () => {
      play.hidden = true
      video.controls = true
    })
    // And by its name beside the download, where the film may be out of sight.
    if (go) {
      go.hidden = false
      if (here === 'phone') go.classList.add('main')
      go.addEventListener('click', () => {
        stage.scrollIntoView({ block: 'center' })
        start()
      })
    }
  }

  film()
})()
