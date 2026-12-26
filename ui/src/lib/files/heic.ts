// A photo in the format an iPhone keeps them in (HEIC), as a JPEG, where this
// webview can read one: Safari's can, and the others can't. Where it can't, the file
// goes as it is, and the vault makes what it can of it.

/** The longest side worth sending: more than any model is shown. */
const LONGEST = 2400

export const isHeic = (file: File): boolean =>
  /^image\/hei[cf]/i.test(file.type) || /\.hei[cf]$/i.test(file.name)

/** `file` as a JPEG if it is a HEIC that can be read here, and otherwise itself. */
export async function asJpeg(file: File): Promise<File> {
  if (!isHeic(file)) return file
  let bitmap: ImageBitmap | null = null
  try {
    bitmap = await createImageBitmap(file)
    const scale = Math.min(1, LONGEST / Math.max(bitmap.width, bitmap.height))
    const canvas = document.createElement('canvas')
    canvas.width = Math.round(bitmap.width * scale)
    canvas.height = Math.round(bitmap.height * scale)
    canvas.getContext('2d')?.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.9))
    if (!blob) return file
    const name = file.name.replace(/\.hei[cf]$/i, '') || 'photo'
    return new File([blob], `${name}.jpg`, { type: 'image/jpeg', lastModified: file.lastModified })
  } catch {
    return file
  } finally {
    bitmap?.close()
  }
}
