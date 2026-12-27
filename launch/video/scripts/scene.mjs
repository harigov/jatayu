#!/usr/bin/env node
// Look at one scene of the film by itself, or walk through the whole cut.
//
//   node scripts/scene.mjs <scene> [social] sheet [120 300 760 | every=30]
//   node scripts/scene.mjs <scene> [social] video [concurrency=4]
//   node scripts/scene.mjs all [social] sheet [120 300 760 | every=60 per=9]
//
// The whole film cannot be bundled until every group has shot its screens,
// because the scenes import their sidecars. For one scene this writes an entry
// that holds only it (out/entry/, not committed) and bundles that, so a scene
// can be built as soon as its own screens are on disk. `all` is the finished
// cut, crossfades and subtitles and all, in frames of the whole film.
//
// sheet → out/scene/<scene>[-social]/<frame>.jpeg, and contact sheets beside
//         the folder, `per` stills on each (every 30 frames unless told which)
// video → out/scene/<scene>[-social].mp4, with its voice and effects, no music

import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { bundle } from '@remotion/bundler'
import { openBrowser, renderMedia, renderStill, selectComposition } from '@remotion/renderer'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const [id, ...rest] = process.argv.slice(2)
const social = rest.includes('social')
const video = rest.includes('video')
const flag = (k, d) => Number(rest.find((a) => a.startsWith(`${k}=`))?.split('=')[1] ?? d)
const all = id === 'all'
const File = id ? id[0].toUpperCase() + id.slice(1) : ''
if (!id || (!all && !existsSync(join(ROOT, 'src/scenes', `${File}.tsx`)))) throw new Error('scene.mjs <all|open|roll|turn|sunday|monday|browser|tablet|health|keyboard|thursday|friday|home|close> [social] sheet|video')
if (all && video) throw new Error('the whole film is rendered by scripts/render.mjs')

const name = id + (social ? '-social' : '')
const entry = all ? join(ROOT, 'src/index.ts') : join(ROOT, 'out/entry', `${name}.tsx`)
mkdirSync(join(ROOT, 'out/entry'), { recursive: true })
if (!all) writeFileSync(
  entry,
  `import React from 'react'
import { AbsoluteFill, Composition, registerRoot } from 'remotion'
import { SceneVo } from '../../src/components/SceneVo'
import { loadFonts } from '../../src/fonts'
import { LayoutProvider } from '../../src/lib/layout'
import { ${File} } from '../../src/scenes/${File}'
import { ${social ? 'SOCIAL' : 'FILM'} as SPECS } from '../../src/timeline'

loadFonts()
const spec = SPECS.find((s) => s.id === '${id}')!
const W = ${social ? 1080 : 1920}
const H = ${social ? 1920 : 1080}
const One: React.FC = () => (
  <LayoutProvider value={{ tall: ${social}, W, H, cut: '${social ? 'social' : 'film'}' }}>
    <AbsoluteFill style={{ backgroundColor: '#05061a' }}>
      <${File} spec={spec} />
      <SceneVo spec={spec} />
    </AbsoluteFill>
  </LayoutProvider>
)
registerRoot(() => <Composition id="One" component={One} durationInFrames={spec.duration} fps={30} width={W} height={H} />)
`,
)

const out = join(ROOT, 'out/scene')
mkdirSync(out, { recursive: true })
const serveUrl = await bundle({ entryPoint: entry, symlinkPublicDir: true, onProgress: () => {} })
try {
  const composition = await selectComposition({ serveUrl, id: !all ? 'One' : social ? 'Social' : 'Film', logLevel: 'error' })
  const total = composition.durationInFrames
  if (video) {
    const file = join(out, `${name}.mp4`)
    await renderMedia({ serveUrl, composition, codec: 'h264', crf: 18, outputLocation: file, concurrency: flag('concurrency', 4), logLevel: 'error', overwrite: true })
    console.log(file)
  } else {
    const every = flag('every', all ? 60 : 30)
    const given = rest.filter((a) => /^\d+$/.test(a)).map(Number)
    const frames = (given.length ? given : Array.from({ length: Math.ceil(total / every) }, (_, i) => i * every)).filter((f) => f < total)
    const dir = join(out, name)
    rmSync(dir, { recursive: true, force: true })
    mkdirSync(dir, { recursive: true })
    // A few tabs of one browser: a still is mostly waiting for its pictures.
    const files = frames.map((frame) => join(dir, `${String(frame).padStart(4, '0')}.jpeg`))
    const puppeteerInstance = await openBrowser('chrome', { logLevel: 'error' })
    let next = 0
    await Promise.all(
      Array.from({ length: Math.min(flag('concurrency', 3), frames.length) }, async () => {
        while (next < frames.length) {
          const i = next++
          await renderStill({ serveUrl, composition, frame: frames[i], output: files[i], imageFormat: 'jpeg', jpegQuality: 90, puppeteerInstance, logLevel: 'error' })
        }
      }),
    )
    await puppeteerInstance.close({ silent: true })
    const cols = social ? 6 : all ? 3 : 4
    const per = flag('per', all ? (social ? 12 : 9) : files.length)
    for (let i = 0; i < files.length; i += per) {
      const part = files.slice(i, i + per)
      const sheet = join(out, `${name}${files.length > per ? `-${i / per + 1}` : ''}.jpg`)
      execFileSync('ffmpeg', ['-v', 'error', '-y', ...part.flatMap((f) => ['-i', f]), '-filter_complex',
        `${part.map((_, k) => `[${k}]scale=${social ? 320 : 640}:-2,setsar=1[s${k}]`).join(';')};${part.map((_, k) => `[s${k}]`).join('')}concat=n=${part.length}:v=1,tile=${Math.min(cols, part.length)}x${Math.ceil(part.length / cols)}:padding=6`,
        '-frames:v', '1', '-q:v', '3', sheet])
      console.log(sheet, `frames ${frames.slice(i, i + per).join(' ')} of ${total}`)
    }
  }
} finally {
  // The bundle is a folder of its own in the temporary directory, every time.
  rmSync(serveUrl, { recursive: true, force: true })
}
