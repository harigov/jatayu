// A three.js view, opened and closed so that nothing of it stays behind.
//
// A view that is closed has to be let go of by everything, or the browser
// keeps its graphics context, and the card's memory with it, until the
// program ends. Two things held on. The studio room a view is lit by was
// never thrown away, and three.js keeps one table for its physical materials
// that every renderer listens to and none stops listening to when it is
// disposed of (three 0.186). Health's body left over 30 MB at each visit,
// and a window open for a day held a gigabyte of the card.
//
// So every view is opened, lit and closed here, and nowhere else makes a
// renderer: `scripts/three-view.test.mjs` holds the rest of the app to it.

import {
  NeutralToneMapping,
  PMREMGenerator,
  SRGBColorSpace,
  WebGLRenderer,
  type Material,
  type Mesh,
  type Texture,
  type WebGLRenderTarget,
} from 'three'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'

/** The table every renderer shares, once one has used it. */
let shared: Texture | null = null

/**
 * A renderer on `canvas`, with nothing behind what it draws. Throws where
 * there is no WebGL: a webview with hardware acceleration switched off, a
 * context the browser refused.
 */
export function openRenderer(canvas: HTMLCanvasElement): WebGLRenderer {
  const renderer = new WebGLRenderer({
    canvas,
    alpha: true,
    antialias: true,
    powerPreference: 'low-power',
  })
  renderer.outputColorSpace = SRGBColorSpace
  // Neutral rather than filmic: a colour comes out as the colour it is, not
  // the orange a film curve would push it to.
  renderer.toneMapping = NeutralToneMapping
  renderer.setClearColor(0x000000, 0)
  return renderer
}

/**
 * A studio's soft light from every side: its `texture` is a scene's
 * `environment`. `size` is how sharp its reflections are. Handed back to
 * `closeRenderer`.
 */
export function roomLight(renderer: WebGLRenderer, size = 256): WebGLRenderTarget {
  const pmrem = new PMREMGenerator(renderer)
  const room = new RoomEnvironment()
  const light = pmrem.fromScene(room, 0.04, 0.1, 100, { size })
  room.traverse((node) => {
    const material = (node as Mesh).material as Material | undefined
    if (material) shared ??= tableOf(renderer, material)
  })
  room.dispose()
  pmrem.dispose()
  return light
}

/** The shared table, from a material this renderer has drawn. */
function tableOf(renderer: WebGLRenderer, material: Material): Texture | null {
  const drawn = renderer.properties.get(material) as {
    uniforms?: { dfgLUT?: { value: Texture | null } }
  }
  return drawn.uniforms?.dfgLUT?.value ?? null
}

/**
 * Close a view for good, and give its memory back now rather than when the
 * collector gets to it. What the view made for itself -- its geometries, its
 * materials -- is its own to dispose of, before or after.
 */
export function closeRenderer(renderer: WebGLRenderer, light: WebGLRenderTarget | null): void {
  light?.dispose()
  // Every renderer stops listening to the table. One still on screen takes it
  // up again the next time it draws.
  shared?.dispose()
  // The picture itself is the largest part, and goes at once.
  renderer.setSize(1, 1, false)
  renderer.dispose()
  // A browser allows a page a handful of live contexts.
  renderer.forceContextLoss()
}
