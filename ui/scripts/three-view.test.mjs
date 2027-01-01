// A closed 3D view is let go of by everything, or the browser keeps its
// context and the card's memory for as long as the program runs. What holds
// on is inside three.js, so this opens, draws and closes real renderers on a
// context that says yes to everything, and asks three.js's own table who is
// still listening. An upgrade of three.js that moves the table fails here.

import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { check, ok, finish } = makeCheck()

/** A WebGL 2 context that does nothing and succeeds at it. */
function fakeContext(canvas) {
  const answers = {
    canvas,
    drawingBufferWidth: 4,
    drawingBufferHeight: 4,
    getContextAttributes: () => ({ alpha: true }),
    getExtension: (name) =>
      name === 'WEBGL_lose_context' ? { loseContext: () => (canvas.lost = true) } : {},
    getSupportedExtensions: () => [],
    getParameter: (name) => {
      if (name === 'VERSION') return 'WebGL 2.0'
      if (name === 'SCISSOR_BOX' || name === 'VIEWPORT') return [0, 0, 4, 4]
      return 16
    },
    getShaderPrecisionFormat: () => ({ precision: 23, rangeMin: 127, rangeMax: 127 }),
    getShaderInfoLog: () => '',
    getProgramInfoLog: () => '',
    getShaderParameter: () => true,
    // The one uniform that matters here: the shared table.
    getProgramParameter: (_, name) =>
      name === 'ACTIVE_UNIFORMS' ? 1 : name === 'ACTIVE_ATTRIBUTES' ? 0 : true,
    getActiveUniform: () => ({ name: 'dfgLUT', type: 0x8b5e, size: 1 }),
    getUniformLocation: () => ({}),
    getAttribLocation: () => -1,
    checkFramebufferStatus: () => 'FRAMEBUFFER_COMPLETE',
    isContextLost: () => false,
    getError: () => 0,
  }
  // A constant is its own name; anything else is a call that makes a thing.
  return new Proxy(answers, {
    get: (target, name) =>
      name in target
        ? target[name]
        : typeof name === 'string' && /^[A-Z0-9_]+$/.test(name)
          ? name
          : () => ({}),
  })
}

function fakeCanvas() {
  const canvas = {
    width: 4,
    height: 4,
    style: {},
    lost: false,
    addEventListener() {},
    removeEventListener() {},
    setAttribute() {},
  }
  const context = fakeContext(canvas)
  canvas.getContext = () => context
  return canvas
}

globalThis.self ??= globalThis
globalThis.cancelAnimationFrame ??= () => {}

const { module, close } = await load('/src/lib/ui/three-view.ts')
const { openRenderer, roomLight, closeRenderer } = module
const three = await import('three')

/** A view with one thing in it, drawn. */
function view() {
  const canvas = fakeCanvas()
  const renderer = openRenderer(canvas)
  const light = roomLight(renderer, 64)
  const scene = new three.Scene()
  const material = new three.MeshStandardMaterial()
  scene.add(new three.Mesh(new three.BoxGeometry(), material))
  const draw = () => renderer.render(scene, new three.PerspectiveCamera())
  draw()
  const table = renderer.properties.get(material).uniforms.dfgLUT.value
  return { canvas, renderer, light, draw, table }
}
const listening = (table) => table._listeners?.dispose?.length ?? 0

const first = view()
ok('three.js keeps its table where this looks for it', first.table?.isTexture === true)
check('a view that has drawn listens to it', listening(first.table), 1)
const second = view()
ok('and the table is the same one for every view', second.table === first.table)
check('two views, two listeners', listening(first.table), 2)

closeRenderer(second.renderer, second.light)
check('closing one leaves no listener of its own', listening(first.table), 0)
ok('and gives its context back', second.canvas.lost)
check('and its picture', [second.canvas.width, second.canvas.height], [1, 1])

first.draw()
check('the one still open takes the table up again', listening(first.table), 1)
closeRenderer(first.renderer, first.light)
check('and lets go of it in its turn', listening(first.table), 0)
close()

// Nobody opens a view another way.
const src = fileURLToPath(new URL('../src', import.meta.url))
const strays = readdirSync(src, { recursive: true })
  .filter((name) => /\.(ts|svelte)$/.test(name) && !name.endsWith('three-view.ts'))
  .filter((name) =>
    /new (WebGLRenderer|PMREMGenerator|RoomEnvironment)\b/.test(
      readFileSync(join(src, name), 'utf8'),
    ),
  )
check('every 3D view is opened through three-view.ts', strays, [])

finish('three view')
