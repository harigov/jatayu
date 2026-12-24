// The mock backend's picture models: the downloads, and one tiny PNG from
// whatever the image card has saved. Nothing here is a real model.

import type { GeneratedImage, LocalModelInfo } from '../types'
import { VaultError } from '../types'
import { str, modelSettings } from './mock-db'

const imageModels: LocalModelInfo[] = [
  {
    id: 'sdCli',
    name: 'Image engine',
    description: 'stable-diffusion.cpp, which runs the picture models on this computer.',
    languages: '—',
    bytes: 27_322_680,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'flux2KleinQ4',
    name: 'FLUX.2 Klein',
    description: 'Quantized FLUX.2 Klein 4B. Makes a picture in four steps.',
    languages: 'English',
    bytes: 4_976_410_684,
    installed: false,
    progress: null,
    error: null,
  },
  {
    id: 'zImageTurboQ4',
    name: 'Z-Image Turbo',
    description: 'Quantized Z-Image Turbo. Makes a picture in eight steps.',
    languages: 'English and Chinese',
    bytes: 6_696_835_812,
    installed: false,
    progress: null,
    error: null,
  },
]

const downloadTimers = new Map<string, ReturnType<typeof setInterval>>()

export function mockImageModels(): LocalModelInfo[] {
  return imageModels.map((m) => ({ ...m }))
}

export function mockDownloadImageModel(id: string): void {
  const model = imageModels.find((m) => m.id === id)
  if (!model || model.installed || downloadTimers.has(id)) return
  model.error = null
  model.progress = { done: 0, total: model.bytes }
  const timer = setInterval(() => {
    if (!model.progress) return
    model.progress = {
      done: Math.min(model.bytes, model.progress.done + model.bytes / 8),
      total: model.bytes,
    }
    if (model.progress.done >= model.bytes) {
      clearInterval(timer)
      downloadTimers.delete(id)
      model.installed = true
      model.progress = null
    }
  }, 300)
  downloadTimers.set(id, timer)
}

export function mockCancelImageModelDownload(id: string): void {
  const timer = downloadTimers.get(id)
  if (timer) clearInterval(timer)
  downloadTimers.delete(id)
  const model = imageModels.find((m) => m.id === id)
  if (model) model.progress = null
}

export function mockDeleteImageModel(id: string): void {
  const model = imageModels.find((m) => m.id === id)
  if (!model) return
  mockCancelImageModelDownload(id)
  model.installed = false
}

/** A 1×1 PNG, so the card can show that a picture came back. */
export function mockGenerateImage(): GeneratedImage {
  return {
    png: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  }
}

export const MOCK_IMAGE_COMMANDS: ReadonlySet<string> = new Set([
  'image_models',
  'download_image_model',
  'cancel_image_model_download',
  'delete_image_model',
  'generate_image',
])

export const MOCK_IMAGE_SHELL_COMMANDS: ReadonlySet<string> = new Set(['render_illustration'])

/** Answers the commands above, as the service would. */
export function mockImageCommands(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'image_models':
      return mockImageModels()

    case 'download_image_model':
      mockDownloadImageModel(str(args.id))
      return undefined

    case 'cancel_image_model_download':
      mockCancelImageModelDownload(str(args.id))
      return undefined

    case 'delete_image_model':
      mockDeleteImageModel(str(args.id))
      return undefined

    case 'generate_image':
      if (!str(args.prompt).trim()) {
        throw new VaultError('invalid', 'say what the picture should be')
      }
      if (!modelSettings.image) {
        throw new VaultError(
          'invalid',
          'no image model is configured; set one in Settings → Models',
        )
      }
      return mockGenerateImage()

    case 'render_illustration':
      if (!str(args.source).trim()) throw new VaultError('invalid', 'there is nothing to draw')
      return mockGenerateImage()
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}
