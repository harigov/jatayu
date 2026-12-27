#!/usr/bin/env node
// Render and encode the launch film.
//
//   node scripts/render.mjs [film] [social] [encode] [vtt] [--concurrency=N]
//
// film    → out/jatayu-film-master.mp4 (1920x1080, H.264 CRF 16, AAC 320k)
// social  → out/jatayu-social.mp4      (1080x1920, burned-in subtitles)
// encode  → out/web/: jatayu-film.mp4 (web, faststart), jatayu-film.webm (VP9),
//           poster.jpg, jatayu-film.vtt -- the files the site's launch-film
//           release wants; the social cut and its words too, once rendered.
//
// Uses the Remotion CLI (local), ffmpeg from PATH. Run from launch/video/.

import { execFile, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { promisify } from 'node:util'
import { build } from 'esbuild'

const args = process.argv.slice(2)
const want = (k) => args.includes(k) || !args.some((a) => ['film', 'social', 'encode', 'vtt'].includes(a))
const conc = (args.find((a) => a.startsWith('--concurrency=')) ?? '--concurrency=6').split('=')[1]
mkdirSync('out/web', { recursive: true })

function run(cmd, argv) {
  console.log('$', cmd, argv.join(' '))
  const r = spawnSync(cmd, argv, { stdio: 'inherit' })
  if (r.status !== 0) throw new Error(`${cmd} failed (${r.status})`)
}

// Timeline (TS + JSON import) → plain JS, to compute caption cues here.
async function timeline() {
  const out = 'out/.timeline.mjs'
  await build({ entryPoints: ['src/timeline.ts'], bundle: true, format: 'esm', platform: 'node', outfile: out, logLevel: 'silent' })
  return import(`../${out}?t=${Date.now()}`)
}

function vttTime(s) {
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const sec = (s % 60).toFixed(3).padStart(6, '0')
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${sec}`
}

async function vtt(specs, file) {
  const t = await timeline()
  const { default: manifest } = await import('../public/audio/manifest.json', { with: { type: 'json' } })
  const WHO = { j: 'Jatayu', s: 'Sam', p: 'Podcast' }
  const { readFileSync } = await import('node:fs')
  const cues = t.absoluteVo(t[specs]).map((c) => {
    let text = manifest.vo[c.id].text.replace(/--/g, '—')
    if (c.trim) {
      // A trimmed clip: only the words that start inside the trim (as Cut.tsx burns them in).
      const words = JSON.parse(readFileSync(`public/audio/vo/${c.id}.json`, 'utf8')).words
      const kept = words.filter((w) => w.start * 30 < c.trim - 2).map((w) => w.word)
      if (kept.length) text = kept.join(' ').replace(/[—-]+$/, '') + '—'
    }
    return { start: c.start / 30, end: c.end / 30, text: `<v ${WHO[c.id[0]]}>${text}` }
  })
  const body = ['WEBVTT', '', ...cues.flatMap((c, i) => [String(i + 1), `${vttTime(c.start)} --> ${vttTime(c.end)}`, c.text, ''])].join('\n')
  writeFileSync(file, body)
  console.log('wrote', file, cues.length, 'cues')
}

const remotion = ['npx', 'remotion']

// The score is laid to the timeline as it stands: its last chord lands on the end card.
if (want('film') || want('social')) run('node', ['scripts/music-fit.mjs', ...['film', 'social'].filter(want)])

if (want('film')) {
  run(remotion[0], [remotion[1], 'render', 'src/index.ts', 'Film', 'out/jatayu-film-master.mp4',
    '--codec=h264', '--crf=16', '--audio-codec=aac', '--audio-bitrate=320k', `--concurrency=${conc}`,
    '--pixel-format=yuv420p', '--color-space=bt709'])
}
if (want('social')) {
  run(remotion[0], [remotion[1], 'render', 'src/index.ts', 'Social', 'out/jatayu-social.mp4',
    '--codec=h264', '--crf=18', '--audio-codec=aac', '--audio-bitrate=256k', `--concurrency=${conc}`,
    '--pixel-format=yuv420p', '--color-space=bt709'])
}
if (args.includes('vtt')) {
  await vtt('FILM', 'out/web/jatayu-film.vtt')
  await vtt('SOCIAL', 'out/web/jatayu-social.vtt')
}
if (want('encode')) {
  const m = 'out/jatayu-film-master.mp4'
  if (!existsSync(m)) throw new Error('render the film first')
  // Poster: the home scene, the four screens and the computer they open, once
  // its first line is whole -- the film in one picture -- as a high-quality JPEG.
  const tl = await timeline()
  const home = tl.FILM.find((s) => s.id === 'home')
  const posterAt = (tl.starts(tl.FILM).home + home.marks.line1 + 50) / 30
  run('ffmpeg', ['-v', 'error', '-y', '-ss', posterAt.toFixed(3), '-i', m, '-frames:v', '1', '-q:v', '2', 'out/web/poster.jpg'])
  await vtt('FILM', 'out/web/jatayu-film.vtt')
  if (existsSync('out/jatayu-social.mp4')) {
    await vtt('SOCIAL', 'out/web/jatayu-social.vtt')
    run('ffmpeg', ['-v', 'error', '-y', '-i', 'out/jatayu-social.mp4', '-c', 'copy', '-movflags', '+faststart', 'out/web/jatayu-social.mp4'])
  }
  // The master is mixed for its balance, voices over score, and is quiet. It is
  // brought to -15.5 LUFS here, as loud as the players round it, with a limiter
  // that keeps the true peak under -1 dB once AAC has added its own.
  const heard = await promisify(execFile)('ffmpeg', ['-hide_banner', '-nostats', '-i', m, '-map', '0:a', '-af', 'ebur128', '-f', 'null', '-'])
  const loud = Number(heard.stderr.match(/Integrated loudness:\s+I:\s+(-[\d.]+) LUFS/)[1])
  const level = `volume=${(-15.5 - loud).toFixed(2)}dB,aresample=192000,alimiter=limit=0.72:attack=5:release=80:level=0:latency=1,aresample=48000`
  console.log(`the master is at ${loud} LUFS`)
  // The two slow ones last, side by side: H.264 (CRF 21, faststart so it streams
  // from the first byte), and VP9 for browsers that prefer it.
  await Promise.all([
    ['-c:v', 'libx264', '-preset', 'slow', '-crf', '21', '-profile:v', 'high', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
      '-c:a', 'aac', '-b:a', '192k', 'out/web/jatayu-film.mp4'],
    ['-c:v', 'libvpx-vp9', '-b:v', '0', '-crf', '32', '-row-mt', '1', '-tile-columns', '2', '-threads', '8', '-deadline', 'good',
      '-cpu-used', '3', '-c:a', 'libopus', '-b:a', '160k', 'out/web/jatayu-film.webm'],
  ].map((to) => promisify(execFile)('ffmpeg', ['-v', 'error', '-y', '-i', m, '-af', level, ...to])))
  run('ls', ['-la', 'out/web'])
}
