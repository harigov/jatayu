// The 3D body: one MakeHuman mesh with shape targets baked on the CPU, muscle
// regions read from a per-vertex attribute and looked up in a 32×1 tint
// texture, drawn as frosted glass with each muscle group outlined. Loaded on
// demand, like `companion-scene.ts`, so three.js is only paid for by views
// that draw the body.
//
// Coordinates: the mesh is in metres, +y up, +z the person's front, and +x
// the person's **left**. That last sign is what picking uses: a hit with
// x >= 0 is the person's left side.

import {
  BufferAttribute,
  BufferGeometry,
  Color,
  DataTexture,
  DirectionalLight,
  Float32BufferAttribute,
  FrontSide,
  Group,
  HemisphereLight,
  LessEqualDepth,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MeshBasicMaterial,
  MeshPhysicalMaterial,
  NearestFilter,
  NeutralToneMapping,
  PerspectiveCamera,
  PMREMGenerator,
  RGBAFormat,
  Raycaster,
  Scene,
  SphereGeometry,
  SRGBColorSpace,
  Vector2,
  Vector3,
  WebGLRenderer,
  type Box3,
} from 'three'
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'
import { phone } from '../phone/phone.svelte'
import { BODY_REGIONS } from './health'
import {
  morphInfluences,
  NEUTRAL_SHAPE,
  type BodyMeta,
  type BodyShape,
  type RegionTint,
} from './body'
import type { BodyRegion, Side } from '../types'

export interface BodyScene {
  setShape(shape: BodyShape): void
  /** A second, faint outline baked at another shape; null removes it. */
  setGhost(shape: BodyShape | null): void
  setRegionTints(tints: Partial<Record<BodyRegion, RegionTint>>): void
  setMarkers(markers: { region: BodyRegion; side: Side; size: number; label: string }[]): void
  anchors(): Record<string, { x: number; y: number; visible: boolean }>
  snap(view: 'front' | 'back' | 'left' | 'right'): void
  /** Closer (above 1) or further (below 1), within the zoom's limits. */
  zoomBy(factor: number): void
  onPick(cb: (hit: { region: BodyRegion; side: Side } | null) => void): void
  resize(): void
  dispose(): void
}

// The look: frosted glass on a deep stage (the stage is the page's; see
// `HealthBody.svelte`). Nearly clear face on, gathering toward its edges,
// every muscle group outlined, a worked muscle glowing inside it.
const GLASS = {
  colour: '#6f8fbf',
  roughness: 0.25,
  clearcoat: 0.5,
  /** The studio's image light, for the clear coat. */
  env: 0.8,
  hemi: ['#dbe8ff', '#1a2840', 0.5],
  key: ['#ffffff', 0.6],
  /** Behind and to the side: the edge light that lifts the figure off its stage. */
  rim: ['#9fd0ff', 1.4],
  /** A muscle's glow at full strength. Its strength is raised to `curve`,
   *  so a faint tint stays faint; the glow fades in from the muscle's edge
   *  over `feather` metres, from `edgeFloor` of itself. */
  glow: 3.0,
  curve: 1.25,
  feather: 0.05,
  edgeFloor: 0.2,
  /** The bright edge where the surface turns away: colour, strength, falloff. */
  fresnel: ['#cfe6ff', 1.3, 2.2],
  /** Opacity face on. */
  clear: 0.03,
  /** The muscle outlines: colour and opacity. */
  outline: ['#bfe0ff', 0.2],
} as const

const GLB_URL = () => new URL('/body/body.glb', document.baseURI).href
const META_URL = () => new URL('/body/body.json', document.baseURI).href
const MAX_TILT = (20 * Math.PI) / 180
const MIN_ZOOM = 0.62
const MAX_ZOOM = 2.4

function clamp(value: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, value))
}

function normalisedScale(attr: { normalized?: boolean; array: ArrayLike<number> }): number {
  if (!attr.normalized) return 1
  const array = attr.array
  if (array instanceof Int16Array) return 1 / 32767
  if (array instanceof Uint16Array) return 1 / 65535
  if (array instanceof Int8Array) return 1 / 127
  if (array instanceof Uint8Array) return 1 / 255
  return 1
}

interface Pointer {
  x: number
  y: number
}

/**
 * Build the scene and load the mesh. Rejects when WebGL or the assets are not
 * available, so the component can fall back to its region list.
 */
export async function createBodyScene(canvas: HTMLCanvasElement): Promise<BodyScene> {
  let renderer: WebGLRenderer
  try {
    renderer = new WebGLRenderer({
      canvas,
      alpha: true,
      antialias: true,
      powerPreference: 'low-power',
    })
  } catch (error) {
    throw new Error(`WebGL is not available (${String(error)})`)
  }
  renderer.outputColorSpace = SRGBColorSpace
  renderer.toneMapping = NeutralToneMapping
  renderer.setClearColor(0x000000, 0)

  const scene = new Scene()
  // A studio's light from every side, for the clear coat.
  const pmrem = new PMREMGenerator(renderer)
  const studio = pmrem.fromScene(new RoomEnvironment(), 0.04).texture
  scene.environment = studio
  scene.environmentIntensity = GLASS.env
  scene.add(new HemisphereLight(GLASS.hemi[0], GLASS.hemi[1], GLASS.hemi[2]))
  const key = new DirectionalLight(GLASS.key[0], GLASS.key[1])
  key.position.set(-1.6, 2.6, 2.8)
  scene.add(key)
  const rim = new DirectionalLight(GLASS.rim[0], GLASS.rim[1])
  rim.position.set(2.4, 1.6, -2.6)
  scene.add(rim)

  const camera = new PerspectiveCamera(28, 1, 0.05, 30)
  const root = new Group()
  scene.add(root)

  const [gltf, metaResponse] = await Promise.all([
    new GLTFLoader().loadAsync(GLB_URL()),
    fetch(META_URL()),
  ])
  if (!metaResponse.ok) throw new Error('The body metadata could not be loaded.')
  const meta = (await metaResponse.json()) as BodyMeta

  const meshes: Mesh[] = []
  const lineNodes: LineSegments[] = []
  gltf.scene.traverse((node) => {
    const candidate = node as Mesh
    if (candidate.isMesh) meshes.push(candidate)
    else if ((node as LineSegments).isLineSegments) lineNodes.push(node as LineSegments)
  })
  const foundMesh = meshes[0]
  if (!foundMesh) throw new Error('The body mesh is missing.')
  const bodyMesh: Mesh = foundMesh
  bodyMesh.removeFromParent()
  root.add(bodyMesh)
  const geometry = bodyMesh.geometry
  const position = geometry.getAttribute('position') as BufferAttribute
  const count = position.count
  const baseScale = normalisedScale(position)
  const baseQ = new Float32Array(count * 3)
  for (let i = 0; i < count * 3; i++) {
    baseQ[i] = Number(position.array[i]) * baseScale
  }

  const targetNames = meta.targetNames
  const morphAttrs = geometry.morphAttributes.position ?? []
  const deltas = new Map<string, Float32Array>()
  for (let t = 0; t < targetNames.length; t++) {
    const attr = morphAttrs[t] as BufferAttribute | undefined
    if (!attr) continue
    const qScale = normalisedScale(attr)
    const delta = new Float32Array(count * 3)
    for (let i = 0; i < count * 3; i++) {
      delta[i] = Number(attr.array[i]) * qScale
    }
    deltas.set(targetNames[t]!, delta)
  }
  // Three's morph renderer reads morph attributes raw (without normalised
  // dequantisation), and this scene bakes them on the CPU anyway.
  geometry.morphAttributes = {}
  bodyMesh.updateMorphTargets()

  // The muscle outlines: a second mesh of lines with the same targets.
  const contourLines = lineNodes[0] ?? null
  const contourDeltas = new Map<string, Float32Array>()
  let contourBaseQ = new Float32Array(0)
  if (contourLines) {
    contourLines.removeFromParent()
    root.add(contourLines)
    const linePos = contourLines.geometry.getAttribute('position') as BufferAttribute
    const lineScale = normalisedScale(linePos)
    contourBaseQ = new Float32Array(linePos.count * 3)
    for (let i = 0; i < contourBaseQ.length; i++) {
      contourBaseQ[i] = Number(linePos.array[i]) * lineScale
    }
    const lineMorphs = contourLines.geometry.morphAttributes.position ?? []
    for (let t = 0; t < targetNames.length; t++) {
      const attr = lineMorphs[t] as BufferAttribute | undefined
      if (!attr) continue
      const qScale = normalisedScale(attr)
      const delta = new Float32Array(attr.count * 3)
      for (let i = 0; i < delta.length; i++) delta[i] = Number(attr.array[i]) * qScale
      contourDeltas.set(targetNames[t]!, delta)
    }
    contourLines.geometry.morphAttributes = {}
    contourLines.updateMorphTargets()
  }

  const regionAttr = geometry.getAttribute('_region') as BufferAttribute | undefined
  if (!regionAttr) throw new Error('The body mesh has no _REGION attribute.')
  const regionIds = new Uint8Array(count)
  for (let i = 0; i < count; i++) regionIds[i] = Number(regionAttr.array[i] ?? 255)

  // Region vertex lists, for markers and callouts.
  const regionVertices: number[][] = Array.from({ length: 32 }, () => [])
  for (let i = 0; i < count; i++) {
    const id = regionIds[i]!
    if (id < 32) regionVertices[id]!.push(i)
  }

  const origin = bodyMesh.position.clone()
  const nodeScale = bodyMesh.scale.x

  // ── Theme colours ──────────────────────────────────────────────────────

  const VAR_FALLBACK: Record<string, string> = {
    '--danger': '#c0392b',
    '--warning': '#b7791f',
    '--success': '#2f855a',
    '--fg': '#222222',
    '--fg-subtle': '#666666',
    '--card': '#ffffff',
    '--app-health': '#3b82f6',
    '--accent': '#d0782f',
  }

  // Any CSS colour -- a token, `var(--a, var(--b))`, `color-mix()`, oklch --
  // resolved the way the page resolves it: set on a probe beside the canvas,
  // then painted into one pixel so three.js is handed plain sRGB bytes.
  const probe = document.createElement('span')
  probe.style.display = 'none'
  const pixel = document.createElement('canvas').getContext('2d', { willReadFrequently: true })

  function resolveColour(value: string, fallback = '#888888'): Color {
    const host = canvas.parentElement ?? document.body
    host.appendChild(probe)
    probe.style.color = ''
    probe.style.color = value.trim()
    let computed = probe.style.color ? getComputedStyle(probe).color : ''
    probe.remove()
    if (!computed) {
      const name = /^var\(\s*(--[\w-]+)/.exec(value.trim())?.[1]
      computed = (name && VAR_FALLBACK[name]) || fallback
    }
    const colour = new Color(fallback)
    if (!pixel) return colour
    pixel.clearRect(0, 0, 1, 1)
    pixel.fillStyle = fallback
    pixel.fillStyle = computed
    pixel.fillRect(0, 0, 1, 1)
    const [r = 0, g = 0, b = 0] = pixel.getImageData(0, 0, 1, 1).data
    return colour.setRGB(r / 255, g / 255, b / 255, SRGBColorSpace)
  }

  // ── Material with the region tint texture ──────────────────────────────

  const tintData = new Uint8Array(32 * 4)
  const tintTexture = new DataTexture(tintData, 32, 1, RGBAFormat)
  tintTexture.minFilter = NearestFilter
  tintTexture.magFilter = NearestFilter
  tintTexture.needsUpdate = true

  let rawTints: Partial<Record<BodyRegion, RegionTint>> = {}
  const markerColour = resolveColour('var(--danger)')

  function writeTints() {
    for (let i = 0; i < 32; i++) {
      let r = 0
      let g = 0
      let b = 0
      let a = 0
      if (i < BODY_REGIONS.length) {
        const spec = rawTints[BODY_REGIONS[i]!]
        if (spec && spec.strength > 0) {
          // Premultiplied, so a tint fading into an untinted neighbour
          // fades in strength rather than darkening toward black.
          const colour = resolveColour(spec.color)
          const strength = clamp(spec.strength, 0, 1)
          r = Math.round(colour.r * strength * 255)
          g = Math.round(colour.g * strength * 255)
          b = Math.round(colour.b * strength * 255)
          a = Math.round(strength * 255)
        }
      }
      tintData[i * 4] = r
      tintData[i * 4 + 1] = g
      tintData[i * 4 + 2] = b
      tintData[i * 4 + 3] = a
    }
    tintTexture.needsUpdate = true
  }

  const edgeCap = meta.edgeCapM ?? 0.06
  const hasEdge = !!geometry.getAttribute('_edge')
  const material = new MeshPhysicalMaterial({
    color: GLASS.colour,
    roughness: GLASS.roughness,
    metalness: 0,
    clearcoat: GLASS.clearcoat,
    clearcoatRoughness: 0.35,
    side: FrontSide,
    transparent: true,
    // Drawn over its own depth (below), so only the nearest surface shows
    // and nothing inside the body does.
    depthWrite: false,
    depthFunc: LessEqualDepth,
    // Pushed back a hair so the outlines drawn on the surface always win.
    polygonOffset: true,
    polygonOffsetFactor: 1,
    polygonOffsetUnits: 1,
  })
  material.onBeforeCompile = (shader) => {
    shader.uniforms.uTintMap = { value: tintTexture }
    shader.uniforms.uGlow = { value: GLASS.glow }
    shader.uniforms.uCurve = { value: GLASS.curve }
    shader.uniforms.uFeather = { value: hasEdge ? GLASS.feather : 0 }
    shader.uniforms.uEdgeFloor = { value: GLASS.edgeFloor }
    shader.uniforms.uEdgeCap = { value: edgeCap }
    shader.uniforms.uFresnelColour = { value: new Color(GLASS.fresnel[0]) }
    shader.uniforms.uFresnel = { value: new Vector2(GLASS.fresnel[1], GLASS.fresnel[2]) }
    shader.uniforms.uClear = { value: GLASS.clear }
    shader.vertexShader = shader.vertexShader
      .replace(
        '#include <common>',
        `#include <common>
        attribute float _region;
        ${hasEdge ? 'attribute float _edge;' : ''}
        uniform sampler2D uTintMap;
        varying vec4 vRegionTint;
        varying float vEdge;`,
      )
      .replace(
        '#include <begin_vertex>',
        `#include <begin_vertex>
        float regionId = clamp(_region, 0.0, 31.0);
        vRegionTint = texture2D(uTintMap, vec2((regionId + 0.5) / 32.0, 0.5));
        vEdge = ${hasEdge ? '_edge' : '1.0'};`,
      )
    shader.fragmentShader = shader.fragmentShader
      .replace(
        '#include <common>',
        `#include <common>
        uniform float uGlow;
        uniform float uCurve;
        uniform float uFeather;
        uniform float uEdgeFloor;
        uniform float uEdgeCap;
        uniform vec3 uFresnelColour;
        uniform vec2 uFresnel;
        uniform float uClear;
        varying vec4 vRegionTint;
        varying float vEdge;`,
      )
      .replace(
        '#include <emissivemap_fragment>',
        `#include <emissivemap_fragment>
        // The tint is looked up per vertex so it blends across a region's
        // edge, then faded in from that edge so a muscle reads as a shape,
        // not a patch. Clamped: at a triangle's rim, multisampling can read
        // a varying a hair outside its range, and pow() of a negative is not
        // a number.
        float tintAlpha = clamp(vRegionTint.a, 0.0, 1.0);
        vec3 tintColour = clamp(vRegionTint.rgb / max(vRegionTint.a, 0.004), 0.0, 1.0);
        float feather = uFeather > 0.0 ? smoothstep(0.0, uFeather, vEdge * uEdgeCap) : 1.0;
        float tintAmount = pow(tintAlpha, uCurve) * mix(uEdgeFloor, 1.0, feather);
        float facing = clamp(dot(normalize(normal), normalize(vViewPosition)), 0.0, 1.0);
        float rimLight = pow(1.0 - facing, uFresnel.y);
        totalEmissiveRadiance += uFresnelColour * rimLight * uFresnel.x;
        totalEmissiveRadiance += tintColour * tintAmount * uGlow;`,
      )
      .replace(
        '#include <opaque_fragment>',
        `// Nearly clear face on, more solid toward the edges and where a
        // muscle glows.
        diffuseColor.a = clamp(uClear + rimLight * 0.75 + tintAmount * 0.6, 0.0, 1.0);
        #include <opaque_fragment>`,
      )
  }
  material.customProgramCacheKey = () => `jatayu-body-glass-${hasEdge}`

  // The glass draws its depth first, so its own far side and the inside of
  // the body never show through.
  const depthMaterial = new MeshBasicMaterial({
    colorWrite: false,
    polygonOffset: true,
    polygonOffsetFactor: 1,
    polygonOffsetUnits: 1,
  })
  const depthOnly = new Mesh(geometry, depthMaterial)
  depthOnly.renderOrder = -2
  bodyMesh.add(depthOnly)
  bodyMesh.renderOrder = 1

  // The outlines, drawn over the glass.
  const contourMaterial = new LineBasicMaterial({
    color: GLASS.outline[0],
    transparent: true,
    opacity: GLASS.outline[1],
    depthWrite: false,
  })
  if (contourLines) {
    contourLines.material = contourMaterial
    contourLines.renderOrder = 2
  }
  // A faint outline at an earlier shape (the Growth lens's ghost). It is
  // depth-tested against the glass like the main outline, so the far side
  // never shows through: what shows is where the earlier body stood outside
  // today's -- a waist that has since come in -- and where they agree it
  // sits under the main outline.
  const ghostMaterial = new LineBasicMaterial({
    color: 0xdcebff,
    transparent: true,
    opacity: 0.45,
    depthWrite: false,
  })
  let ghostLines: LineSegments | null = null
  let ghostGeometry: BufferGeometry | null = null
  let ghostShape: BodyShape | null = null

  bodyMesh.material = material
  writeTints()

  // ── Markers ────────────────────────────────────────────────────────────

  const markerGroup = new Group()
  root.add(markerGroup)
  const markerGeometry = new SphereGeometry(1, 16, 12)
  const markerMaterial = new MeshBasicMaterial({
    color: markerColour,
    transparent: true,
    opacity: 0.92,
  })
  let markerList: { region: BodyRegion; side: Side; size: number; label: string }[] = []

  // ── Shape baking ───────────────────────────────────────────────────────

  let uniformScale = 1
  let bakedQ = new Float32Array(baseQ)
  const boundsMin = new Vector3()
  const boundsMax = new Vector3()

  function regionCentreAndNormal(region: BodyRegion, side: Side): { at: Vector3; normal: Vector3 } {
    const id = BODY_REGIONS.indexOf(region)
    const verts = id >= 0 ? regionVertices[id]! : []
    const normalAttr = geometry.getAttribute('normal') as BufferAttribute
    let sx = 0
    let sy = 0
    let sz = 0
    let nx = 0
    let ny = 0
    let nz = 0
    let n = 0
    for (const vi of verts) {
      if (side === 'left' && bakedQ[vi * 3]! < 0) continue
      if (side === 'right' && bakedQ[vi * 3]! >= 0) continue
      sx += bakedQ[vi * 3]!
      sy += bakedQ[vi * 3 + 1]!
      sz += bakedQ[vi * 3 + 2]!
      nx += normalAttr.getX(vi)
      ny += normalAttr.getY(vi)
      nz += normalAttr.getZ(vi)
      n++
    }
    if (n === 0) {
      const entry = meta.regions.find((item) => item.region === region)
      const base = entry ? entry.centre : [0, 0, 0]
      const normal = entry ? entry.normal : [0, 0, 1]
      return {
        at: new Vector3(
          origin.x + uniformScale * (base[0]! - origin.x),
          origin.y + uniformScale * (base[1]! - origin.y),
          origin.z + uniformScale * (base[2]! - origin.z),
        ),
        normal: new Vector3(normal[0], normal[1], normal[2]).normalize(),
      }
    }
    const scale = nodeScale * uniformScale
    const at = new Vector3(
      origin.x + scale * (sx / n),
      origin.y + scale * (sy / n),
      origin.z + scale * (sz / n),
    )
    const normal = new Vector3(nx, ny, nz)
    if (normal.lengthSq() < 1e-9) normal.set(0, 0, 1)
    else normal.normalize()
    return { at, normal }
  }

  function layoutMarkers() {
    for (const child of [...markerGroup.children]) {
      markerGroup.remove(child)
    }
    if (markerList.length === 0) return
    for (const marker of markerList) {
      const { at, normal } = regionCentreAndNormal(marker.region, marker.side)
      const point = new Mesh(markerGeometry, markerMaterial)
      point.position.copy(at).addScaledVector(normal, 0.025)
      point.scale.setScalar(Math.max(0.004, marker.size))
      point.userData.label = marker.label
      markerGroup.add(point)
    }
  }

  function applyShape(shape: BodyShape) {
    const { influences, scale } = morphInfluences(shape, meta.heights)
    uniformScale = scale
    bakedQ = new Float32Array(baseQ)
    for (const [name, delta] of deltas) {
      const weight = influences[name] ?? 0
      if (weight === 0) continue
      for (let i = 0; i < bakedQ.length; i++) bakedQ[i]! += weight * delta[i]!
    }
    geometry.setAttribute('position', new Float32BufferAttribute(bakedQ, 3))
    geometry.boundingBox = null
    geometry.boundingSphere = null
    geometry.computeVertexNormals()
    geometry.computeBoundingBox()
    geometry.computeBoundingSphere()
    bodyMesh.scale.setScalar(nodeScale * uniformScale)
    if (contourLines) {
      const baked = new Float32Array(contourBaseQ)
      for (const [name, delta] of contourDeltas) {
        const weight = influences[name] ?? 0
        if (weight === 0) continue
        for (let i = 0; i < baked.length; i++) baked[i]! += weight * delta[i]!
      }
      contourLines.geometry.setAttribute('position', new Float32BufferAttribute(baked, 3))
      contourLines.geometry.computeBoundingSphere()
      contourLines.scale.setScalar(nodeScale * uniformScale)
    }
    const meshScale = nodeScale * uniformScale
    const box = geometry.boundingBox as Box3 | null
    if (box) {
      boundsMin.set(
        origin.x + meshScale * box.min.x,
        origin.y + meshScale * box.min.y,
        origin.z + meshScale * box.min.z,
      )
      boundsMax.set(
        origin.x + meshScale * box.max.x,
        origin.y + meshScale * box.max.y,
        origin.z + meshScale * box.max.z,
      )
    }
    layoutMarkers()
    updateCamera()
    render()
  }

  function bakeGhost() {
    if (!ghostLines || !ghostGeometry || !ghostShape) return
    const { influences, scale } = morphInfluences(ghostShape, meta.heights)
    const baked = new Float32Array(contourBaseQ)
    for (const [name, delta] of contourDeltas) {
      const weight = influences[name] ?? 0
      if (weight === 0) continue
      for (let i = 0; i < baked.length; i++) baked[i]! += weight * delta[i]!
    }
    ghostGeometry.setAttribute('position', new Float32BufferAttribute(baked, 3))
    ghostGeometry.computeBoundingSphere()
    ghostLines.scale.setScalar(nodeScale * scale)
  }

  // ── Camera ─────────────────────────────────────────────────────────────

  let width = 1
  let height = 1
  let zoom = 1
  let targetY = origin.y

  function updateCamera() {
    const aspect = Math.max(width / Math.max(height, 1), 0.1)
    const bodyHeight = Math.max(boundsMax.y - boundsMin.y, 0.2)
    const halfWidth = Math.max(
      Math.abs(boundsMin.x),
      Math.abs(boundsMax.x),
      Math.abs(boundsMin.z),
      Math.abs(boundsMax.z),
      0.2,
    )
    targetY = (boundsMin.y + boundsMax.y) / 2
    const halfFov = (camera.fov * Math.PI) / 360
    const needH = (bodyHeight / 2) * 1.12
    const needW = halfWidth * 1.08
    const distanceH = needH / Math.tan(halfFov)
    const distanceW = needW / (Math.tan(halfFov) * aspect)
    const baseDistance = Math.max(distanceH, distanceW, 1.2)
    const distance = baseDistance / zoom
    camera.aspect = aspect
    camera.near = Math.max(0.03, distance * 0.04)
    camera.far = distance * 8 + 4
    camera.position.set(0, targetY + bodyHeight * 0.02, distance)
    camera.lookAt(0, targetY, 0)
    camera.updateProjectionMatrix()
    camera.updateMatrixWorld()
  }

  // ── Rotation, tweening and rendering ───────────────────────────────────

  let yaw = 0
  let pitch = 0
  let tweenFrame = 0
  const stillMotion = window.matchMedia('(prefers-reduced-motion: reduce)')

  function applyRotation() {
    root.rotation.order = 'YXZ'
    root.rotation.set(pitch, yaw, 0)
    root.updateMatrixWorld(true)
  }

  function render() {
    applyRotation()
    renderer.render(scene, camera)
  }

  function cancelTween() {
    if (tweenFrame) cancelAnimationFrame(tweenFrame)
    tweenFrame = 0
  }

  function snapTo(nextYaw: number, nextPitch: number) {
    cancelTween()
    if (stillMotion.matches) {
      yaw = nextYaw
      pitch = nextPitch
      render()
      return
    }
    // Shortest turn to the target yaw.
    let delta = nextYaw - yaw
    while (delta > Math.PI) delta -= Math.PI * 2
    while (delta < -Math.PI) delta += Math.PI * 2
    const fromYaw = yaw
    const fromPitch = pitch
    const start = performance.now()
    const DURATION = 250
    const step = (now: number) => {
      const t = clamp((now - start) / DURATION, 0, 1)
      const eased = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2
      yaw = fromYaw + delta * eased
      pitch = fromPitch + (nextPitch - fromPitch) * eased
      render()
      if (t < 1) tweenFrame = requestAnimationFrame(step)
      else tweenFrame = 0
    }
    tweenFrame = requestAnimationFrame(step)
  }

  // ── Picking and pointer input ──────────────────────────────────────────

  const raycaster = new Raycaster()
  const pointerVec = new Vector2()
  let onPickCb: ((hit: { region: BodyRegion; side: Side } | null) => void) | null = null
  const pointers = new Map<number, Pointer>()
  let dragId: number | null = null
  let dragLastX = 0
  let dragLastY = 0
  let dragStartX = 0
  let dragStartY = 0
  let dragged = false
  let pinchDistance = 0

  function eventNdc(clientX: number, clientY: number): Vector2 | null {
    const rect = canvas.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return null
    pointerVec.set(
      ((clientX - rect.left) / rect.width) * 2 - 1,
      -((clientY - rect.top) / rect.height) * 2 + 1,
    )
    return pointerVec
  }

  function pick(clientX: number, clientY: number): { region: BodyRegion; side: Side } | null {
    const ndc = eventNdc(clientX, clientY)
    if (!ndc) return null
    raycaster.setFromCamera(ndc, camera)
    const hits = raycaster.intersectObject(bodyMesh, false)
    const hit = hits[0]
    if (!hit || !hit.face) return null
    const vertex = hit.face.a
    const id = regionIds[vertex] ?? 255
    if (id >= BODY_REGIONS.length) return null
    const local = bodyMesh.worldToLocal(hit.point.clone())
    // local.x is in quantised space; the sign matches model x because the
    // node's scale is positive and the centre is on the midline.
    const modelX = origin.x + nodeScale * local.x
    return { region: BODY_REGIONS[id]!, side: modelX >= 0 ? 'left' : 'right' }
  }

  function onPointerDown(event: PointerEvent) {
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
    try {
      canvas.setPointerCapture(event.pointerId)
    } catch {
      /* a pointer already gone */
    }
    if (pointers.size === 1) {
      dragId = event.pointerId
      dragLastX = dragStartX = event.clientX
      dragLastY = dragStartY = event.clientY
      dragged = false
      cancelTween()
    } else if (pointers.size === 2) {
      const [a, b] = [...pointers.values()]
      pinchDistance = a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0
      dragId = null
      cancelTween()
    }
  }

  function onPointerMove(event: PointerEvent) {
    if (!pointers.has(event.pointerId)) {
      if (pick(event.clientX, event.clientY)) canvas.style.cursor = 'pointer'
      else canvas.style.cursor = ''
      return
    }
    pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
    if (pointers.size >= 2) {
      const [a, b] = [...pointers.values()]
      const distance = a && b ? Math.hypot(a.x - b.x, a.y - b.y) : 0
      if (pinchDistance > 0 && distance > 0) {
        zoom = clamp(zoom * (distance / pinchDistance), MIN_ZOOM, MAX_ZOOM)
        updateCamera()
        render()
      }
      pinchDistance = distance
      return
    }
    if (event.pointerId !== dragId) return
    const dx = event.clientX - dragLastX
    const dy = event.clientY - dragLastY
    dragLastX = event.clientX
    dragLastY = event.clientY
    if (Math.hypot(event.clientX - dragStartX, event.clientY - dragStartY) > 4) dragged = true
    yaw += dx * 0.008
    // On a phone a finger going up or down is the page's, which scrolls: one
    // finger only turns the figure.
    if (!(phone.on && event.pointerType === 'touch')) {
      pitch = clamp(pitch + dy * 0.008, -MAX_TILT, MAX_TILT)
    }
    render()
  }

  function onPointerUp(event: PointerEvent) {
    if (!pointers.has(event.pointerId)) return
    pointers.delete(event.pointerId)
    if (pointers.size < 2) pinchDistance = 0
    if (event.pointerId === dragId) {
      const wasDragged = dragged
      dragId = null
      if (!wasDragged) {
        onPickCb?.(pick(event.clientX, event.clientY))
      }
    }
    try {
      canvas.releasePointerCapture(event.pointerId)
    } catch {
      /* not captured */
    }
  }

  /** The browser took the touch, to scroll by: nothing was picked. */
  function onPointerCancel(event: PointerEvent) {
    if (!pointers.delete(event.pointerId)) return
    if (pointers.size < 2) pinchDistance = 0
    if (event.pointerId === dragId) dragId = null
  }

  // No wheel: one wheel listener anywhere slows every pane's scrolling on
  // WebKitGTK (see `lib/ui/wheel.ts`), and on a scrolling dashboard it would turn
  // the page's scroll into a zoom. Pinch on a touch screen, and the view's
  // zoom buttons elsewhere.

  canvas.addEventListener('pointerdown', onPointerDown)
  canvas.addEventListener('pointermove', onPointerMove)
  canvas.addEventListener('pointerup', onPointerUp)
  canvas.addEventListener('pointercancel', onPointerCancel)

  // ── Theme changes ──────────────────────────────────────────────────────

  function refreshTheme() {
    markerColour.copy(resolveColour('var(--danger)'))
    markerMaterial.color.copy(markerColour)
    // Re-run the tint lookup with the new CSS variables.
    writeTints()
    render()
  }

  const themeObserver = new MutationObserver(refreshTheme)
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-theme', 'class', 'style'],
  })

  // ── Initial bake and public API ────────────────────────────────────────

  writeTints()
  applyShape(NEUTRAL_SHAPE)

  return {
    setShape(shape) {
      applyShape(shape)
    },
    setGhost(shape) {
      if (!contourLines) return
      if (!shape) {
        if (ghostLines?.parent) ghostLines.parent.remove(ghostLines)
        ghostShape = null
        render()
        return
      }
      if (!ghostLines) {
        ghostGeometry = contourLines.geometry.clone()
        ghostGeometry.setAttribute(
          'position',
          new Float32BufferAttribute(new Float32Array(contourBaseQ), 3),
        )
        ghostLines = new LineSegments(ghostGeometry, ghostMaterial)
        ghostLines.position.copy(contourLines.position)
        // After the glass (1) and before the main outline (2).
        ghostLines.renderOrder = 1.5
      }
      if (!ghostLines.parent) root.add(ghostLines)
      ghostShape = shape
      bakeGhost()
      render()
    },
    setRegionTints(tints) {
      rawTints = { ...tints }
      writeTints()
      render()
    },
    setMarkers(markers) {
      markerList = markers.slice()
      layoutMarkers()
      render()
    },
    anchors() {
      root.updateMatrixWorld(true)
      camera.updateMatrixWorld()
      const out: Record<string, { x: number; y: number; visible: boolean }> = {}
      const forward = new Vector3(0, 0, 1).applyQuaternion(root.quaternion)
      for (const [name, point] of Object.entries(meta.anchors)) {
        const local = new Vector3(
          origin.x + uniformScale * (point[0] - origin.x),
          origin.y + uniformScale * (point[1] - origin.y),
          origin.z + uniformScale * (point[2] - origin.z),
        )
        const world = root.localToWorld(local.clone())
        const projected = world.clone().project(camera)
        const x = (projected.x * 0.5 + 0.5) * width
        const y = (-projected.y * 0.5 + 0.5) * height
        const toCamera = camera.position.clone().sub(world).normalize()
        const visible =
          projected.z > -1 &&
          projected.z < 1 &&
          x >= 0 &&
          x <= width &&
          y >= 0 &&
          y <= height &&
          forward.dot(toCamera) > 0.12
        out[name] = { x, y, visible }
      }
      return out
    },
    snap(view) {
      if (view === 'front') snapTo(0, 0)
      else if (view === 'back') snapTo(Math.PI, 0)
      else if (view === 'left') snapTo(-Math.PI / 2, 0)
      else snapTo(Math.PI / 2, 0)
    },
    zoomBy(factor) {
      if (!Number.isFinite(factor) || factor <= 0) return
      cancelTween()
      zoom = clamp(zoom * factor, MIN_ZOOM, MAX_ZOOM)
      updateCamera()
      render()
    },
    onPick(cb) {
      onPickCb = cb
    },
    resize() {
      const rect = canvas.getBoundingClientRect()
      width = Math.max(1, Math.round(rect.width || canvas.clientWidth || 300))
      height = Math.max(1, Math.round(rect.height || canvas.clientHeight || 320))
      renderer.setPixelRatio(Math.min(2, Math.max(1, window.devicePixelRatio || 1)))
      renderer.setSize(width, height, false)
      updateCamera()
      render()
    },
    dispose() {
      cancelTween()
      themeObserver.disconnect()
      canvas.removeEventListener('pointerdown', onPointerDown)
      canvas.removeEventListener('pointermove', onPointerMove)
      canvas.removeEventListener('pointerup', onPointerUp)
      canvas.removeEventListener('pointercancel', onPointerCancel)
      markerGroup.clear()
      markerGeometry.dispose()
      markerMaterial.dispose()
      tintTexture.dispose()
      geometry.dispose()
      material.dispose()
      depthMaterial.dispose()
      contourLines?.geometry.dispose()
      contourMaterial.dispose()
      ghostGeometry?.dispose()
      ghostMaterial.dispose()
      studio.dispose()
      pmrem.dispose()
      renderer.dispose()
      renderer.forceContextLoss()
    },
  }
}
