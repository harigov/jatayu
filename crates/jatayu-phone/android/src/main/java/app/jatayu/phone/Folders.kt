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

  /** Put `bytes` in the file called `name`, replacing one already there. */
  fun put(uri: String, name: String, bytes: ByteArray) = reach {
    val tree = Uri.parse(uri)
    find(tree, name)?.let { DocumentsContract.deleteDocument(resolver, it) }
    val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    val doc = DocumentsContract.createDocument(resolver, parent, "application/octet-stream", name)
      ?: throw IOException("The folder would not make a file called $name")
    val out = resolver.openOutputStream(doc, "wt") ?: throw IOException("The folder would not open $name for writing")
    out.use { it.write(bytes) }
  }

  /** What the file called `name` holds, or null when there is none. */
  fun get(uri: String, name: String): ByteArray? = reach {
    val tree = Uri.parse(uri)
    val doc = find(tree, name) ?: return@reach null
    val input = resolver.openInputStream(doc) ?: throw IOException("The folder would not open $name")
    input.use { it.readBytes() }
  }

  /** The names of the files that start with `prefix`. */
  fun list(uri: String, prefix: String): List<String> = reach {
    children(Uri.parse(uri)).map { it.second }.filter { it.startsWith(prefix) }
  }

  /** Remove the file called `name`; no error when there is none. */
  fun delete(uri: String, name: String) = reach {
    val tree = Uri.parse(uri)
    find(tree, name)?.let { DocumentsContract.deleteDocument(resolver, it) }
    Unit
  }

  /** Each child of the tree's root as (document id, display name). */
  private fun children(tree: Uri): List<Pair<String, String>> {
    val kids = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    val found = ArrayList<Pair<String, String>>()
    val columns = arrayOf(
      DocumentsContract.Document.COLUMN_DOCUMENT_ID,
      DocumentsContract.Document.COLUMN_DISPLAY_NAME,
    )
    resolver.query(kids, columns, null, null, null)?.use { c ->
      while (c.moveToNext()) {
        val id = c.getString(0) ?: continue
        val display = c.getString(1) ?: continue
        found.add(id to display)
      }
    }
    return found
  }

  /** The document called exactly `name` in the tree's root. */
  private fun find(tree: Uri, name: String): Uri? =
    children(tree).firstOrNull { it.second == name }
      ?.let { DocumentsContract.buildDocumentUriUsingTree(tree, it.first) }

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
