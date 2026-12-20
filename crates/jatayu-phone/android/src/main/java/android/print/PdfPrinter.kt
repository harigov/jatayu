package android.print

import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import java.io.File

/**
 * Writes what a [PrintDocumentAdapter] lays out to a PDF file, with no print
 * dialog. It lives in package `android.print` because the two callbacks the
 * adapter reports to ([PrintDocumentAdapter.LayoutResultCallback] and
 * [PrintDocumentAdapter.WriteResultCallback]) have constructors only that
 * package can reach.
 */
class PdfPrinter(private val attributes: PrintAttributes) {
  /**
   * Lay out and write every page of `adapter` to `file`, then call `done`
   * once: `(true, null)` when the file is complete, `(false, why)` when not.
   * The adapter is finished (`onFinish`) either way.
   */
  fun print(adapter: PrintDocumentAdapter, file: File, done: (Boolean, String?) -> Unit) {
    var over = false
    fun end(ok: Boolean, why: String?) {
      if (over) return
      over = true
      try {
        adapter.onFinish()
      } catch (e: Exception) {
        // The adapter is being let go of; nothing to do if it objects.
      }
      done(ok, why)
    }

    try {
      adapter.onStart()
      adapter.onLayout(
        null,
        attributes,
        null,
        object : PrintDocumentAdapter.LayoutResultCallback() {
          override fun onLayoutFinished(info: PrintDocumentInfo?, changed: Boolean) {
            val target = try {
              ParcelFileDescriptor.open(
                file,
                ParcelFileDescriptor.MODE_READ_WRITE or
                  ParcelFileDescriptor.MODE_CREATE or
                  ParcelFileDescriptor.MODE_TRUNCATE,
              )
            } catch (e: Exception) {
              end(false, "The PDF file could not be opened: ${e.message ?: e.javaClass.simpleName}")
              return
            }
            try {
              adapter.onWrite(
                arrayOf(PageRange.ALL_PAGES),
                target,
                CancellationSignal(),
                object : PrintDocumentAdapter.WriteResultCallback() {
                  override fun onWriteFinished(pages: Array<out PageRange>?) {
                    closeQuietly(target)
                    end(true, null)
                  }

                  override fun onWriteFailed(error: CharSequence?) {
                    closeQuietly(target)
                    end(false, error?.toString() ?: "The page could not be written as a PDF")
                  }

                  override fun onWriteCancelled() {
                    closeQuietly(target)
                    end(false, "Writing the PDF was cancelled")
                  }
                },
              )
            } catch (e: Exception) {
              closeQuietly(target)
              end(false, "The page could not be written as a PDF: ${e.message ?: e.javaClass.simpleName}")
            }
          }

          override fun onLayoutFailed(error: CharSequence?) {
            end(false, error?.toString() ?: "The page could not be laid out for a PDF")
          }
        },
        null,
      )
    } catch (e: Exception) {
      end(false, "The page could not be printed: ${e.message ?: e.javaClass.simpleName}")
    }
  }

  private fun closeQuietly(target: ParcelFileDescriptor) {
    try {
      target.close()
    } catch (e: Exception) {
      // Already closed.
    }
  }
}
