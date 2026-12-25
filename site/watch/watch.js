// Plays the one video named after the # in this page's address, in YouTube's
// own player: #youtube=<id>, and &start=<seconds> to begin partway in.
//
// After the # rather than the ?, because what follows a # is never sent to
// the server: this site is not told what anybody watches. The id is checked
// before it goes into an address, and nothing else on this page is made from
// what the address says.
(function () {
  'use strict'

  var asked = new URLSearchParams(location.hash.slice(1))
  var id = asked.get('youtube') || ''
  if (!/^[A-Za-z0-9_-]{11}$/.test(id)) return

  // `enablejsapi` is what lets it be paused from here, below.
  var query = 'autoplay=1&playsinline=1&rel=0&enablejsapi=1'
  var start = asked.get('start') || ''
  if (/^[1-9][0-9]{0,5}$/.test(start)) query += '&start=' + start

  var player = document.createElement('iframe')
  player.title = 'YouTube video player'
  player.referrerPolicy = 'strict-origin-when-cross-origin'
  player.allow = 'autoplay; encrypted-media; fullscreen; picture-in-picture'
  player.allowFullscreen = true
  player.src = 'https://www.youtube-nocookie.com/embed/' + id + '?' + query
  document.body.replaceChildren(player)

  // The page that framed this one may ask for quiet: somebody has begun to
  // talk to Jatayu, or started another video. Nothing else can be asked for.
  addEventListener('message', function (event) {
    if (event.source !== parent || event.data !== 'jatayu-pause') return
    var pause = JSON.stringify({ event: 'command', func: 'pauseVideo', args: [] })
    player.contentWindow.postMessage(pause, 'https://www.youtube-nocookie.com')
  })
})()
