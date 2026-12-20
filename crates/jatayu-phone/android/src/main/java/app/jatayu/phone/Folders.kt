package app.jatayu.phone

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import java.io.IOException

/** What went wrong reaching the folder, in words fit to show. */
class FolderException(message: String) : Exception(message)

/**
 * A folder the person picked (Google Drive, a USB stick, the phone's own
 * storage) as a place to keep backups: a document tree, reached through
 * [DocumentsContract] directly since the androidx helper is not a
 * dependency. Names are flat: the Rust side never sends a `/`.
 */
class Folders(private val context: Context) {
  private val resolver get() = context.contentResolver

  /** Keep the permission to this tree across restarts of the app and the phone. */
  fun keep(uri: Uri) {
    resolver.takePersistableUriPermission(
      uri,
      Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
    )
  }

  /** The folder's name as the person knows it. */
  fun label(uri: Uri): String {
    try {
      val root = DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
      resolver.query(root, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0)?.takeIf { it.isNotBlank() }?.let { return it }
      }
    } catch (e: Exception) {
      // Fall back to the address's own last part.
    }
    return uri.lastPathSegment ?: "Folder"
  }

  /**
   * Each tree's files, name to document id, as last listed and kept up to
   * date by what this does to them. A backup writes and reads thousands of
   * chunks one at a time; asking the provider for the whole folder before
   * each one (a network round trip on Google Drive) would make a backup's
   * cost grow with the square of its size. Something else changing the
   * folder meanwhile is met by [withFresh], which lists again once.
   */
  private val known = HashMap<String, HashMap<String, String>>()

  /**
   * Put `bytes` in the file called `name`, replacing one already there. An
   * existing file is written over in place, so there is never a moment it is
   * missing; a new one that could not be written whole is removed again.
   */
  @Synchronized
  fun put(uri: String, name: String, bytes: ByteArray) = reach {
    val tree = Uri.parse(uri)
    val existing = withFresh(tree, name) { doc ->
      val out = resolver.openOutputStream(doc, "wt") ?: throw IOException("The folder would not open $name for writing")
      out.use { it.write(bytes) }
    }
    if (existing == null) {
      val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
      val doc = DocumentsContract.createDocument(resolver, parent, "application/octet-stream", name)
        ?: throw IOException("The folder would not make a file called $name")
      try {
        val out = resolver.openOutputStream(doc, "wt") ?: throw IOException("The folder would not open $name for writing")
        out.use { it.write(bytes) }
      } catch (e: Exception) {
        try {
          DocumentsContract.deleteDocument(resolver, doc)
        } catch (ignored: Exception) {
        }
        throw e
      }
      ids(tree)[name] = DocumentsContract.getDocumentId(doc)
    }
  }

  /** What the file called `name` holds, or null when there is none. */
  @Synchronized
  fun get(uri: String, name: String): ByteArray? = reach {
    withFresh(Uri.parse(uri), name) { doc ->
      val input = resolver.openInputStream(doc) ?: throw IOException("The folder would not open $name")
      input.use { it.readBytes() }
    }
  }

  /** The names of the files that start with `prefix`. Lists the folder afresh. */
  @Synchronized
  fun list(uri: String, prefix: String): List<String> = reach {
    relist(Uri.parse(uri)).keys.filter { it.startsWith(prefix) }
  }

  /** Remove the file called `name`; no error when there is none. */
  @Synchronized
  fun delete(uri: String, name: String) = reach {
    val tree = Uri.parse(uri)
    withFresh(tree, name) { doc -> DocumentsContract.deleteDocument(resolver, doc) }
    ids(tree).remove(name)
    Unit
  }

  /**
   * Run `use` on the document called `name`, or answer null when there is
   * none. When the document this remembered has gone -- something else
   * changed the folder -- the folder is listed again and `use` tried once
   * more on what it holds now.
   */
  private fun <T> withFresh(tree: Uri, name: String, use: (Uri) -> T): T? {
    val remembered = ids(tree)[name]
    if (remembered != null) {
      try {
        return use(DocumentsContract.buildDocumentUriUsingTree(tree, remembered))
      } catch (e: java.io.FileNotFoundException) {
        // Gone since it was listed: look again.
      } catch (e: IllegalArgumentException) {
        // Some providers say "no such document" this way.
      }
    }
    // Still there under the same id after listing again, the second try
    // fails as the first did and says why.
    val id = relist(tree)[name] ?: return null
    return use(DocumentsContract.buildDocumentUriUsingTree(tree, id))
  }

  /** What this remembers of `tree`, listing it the first time. */
  private fun ids(tree: Uri): HashMap<String, String> =
    known[tree.toString()] ?: relist(tree)

  /** List `tree` and remember what it holds. */
  private fun relist(tree: Uri): HashMap<String, String> {
    val kids = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    val found = HashMap<String, String>()
    val columns = arrayOf(
      DocumentsContract.Document.COLUMN_DOCUMENT_ID,
      DocumentsContract.Document.COLUMN_DISPLAY_NAME,
    )
    resolver.query(kids, columns, null, null, null)?.use { c ->
      while (c.moveToNext()) {
        val id = c.getString(0) ?: continue
        val display = c.getString(1) ?: continue
        found[display] = id
      }
    }
    known[tree.toString()] = found
    return found
  }

  /** Run `block`, saying plainly when the permission to the folder has gone. */
  private fun <T> reach(block: () -> T): T = try {
    block()
  } catch (e: SecurityException) {
    throw FolderException(LOST)
  } catch (e: FolderException) {
    throw e
  } catch (e: Exception) {
    throw FolderException(e.message?.ifBlank { null } ?: e.javaClass.simpleName)
  }

  companion object {
    const val LOST = "Jatayu can no longer reach that folder. Choose the folder again in Settings → Backup."
  }
}
