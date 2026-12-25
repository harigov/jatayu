export type Rect = { x: number; y: number; w: number; h: number }
export type Layer = { surface: string; at: number; fade: number; src?: string; dir?: string; frames?: number; fps?: number }
export type Cam = { at: number; rect: Rect | null; pad: number; max: number }
export type CursorKey = { at: number; x: number; y: number; click?: boolean; hide?: boolean; show?: boolean; line?: boolean; down?: boolean }
export type Timeline = {
  id: string
  fps: number
  frames: number
  title: string
  promise: string
  app: string
  hue: number
  symbol?: { back?: string; front: string; cut?: string; mark?: string }
  surfaces: Record<string, { kind: 'window' | 'phone' | 'desk'; touch?: boolean; w: number; h: number; dpr: number }>
  vo: { src: string; at: number; frames: number }[]
  layers: Layer[]
  cams: Record<string, Cam[]>
  cursors: Record<string, CursorKey[]>
  marks: { surface: string; at: number; until: number; rect: Rect; pad: number }[]
  keys: { at: number; keys: string[]; label: string | null }[]
  words: { at: number; until: number; text: string }[]
  switches: { at: number; surface: string }[]
  chapters: { at: number; title: string }[]
  sfx: { src: string; at: number; vol: number; frames?: number }[]
  cues: { from: number; to: number; text: string }[]
  recap: { at: number; lines: { text: string; at: number }[]; next: string | null } | null
}
