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
 * dependency. What this writes is flat, one file a name. A name with a `/` is
 * a path through folders a computer made, and is only ever read or listed.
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

  /** The folders in each folder listed, name to document id, kept the same way. */
  private val folders = HashMap<String, HashMap<String, String>>()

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
    val tree = Uri.parse(uri)
    val read = { doc: Uri ->
      val input = resolver.openInputStream(doc) ?: throw IOException("The folder would not open $name")
      input.use { it.readBytes() }
    }
    if ('/' !in name) {
      withFresh(tree, name, read)
    } else {
      val dir = walk(tree, name.substringBeforeLast('/'))
      val file = name.substringAfterLast('/')
      val id = dir?.let { known["$tree $it"]?.get(file) ?: relist(tree, dir = it)[file] }
      id?.let { read(DocumentsContract.buildDocumentUriUsingTree(tree, it)) }
    }
  }

  /**
   * The names of the files that start with `prefix`, each with its length
   * when the provider says. Lists the folder afresh.
   */
  @Synchronized
  fun list(uri: String, prefix: String): List<Pair<String, Long?>> = reach {
    val tree = Uri.parse(uri)
    val sizes = HashMap<String, Long>()
    val names = if ('/' !in prefix) {
      relist(tree, sizes).keys.filter { it.startsWith(prefix) }
    } else {
      val path = prefix.substringBeforeLast('/')
      val found = ArrayList<String>()
      walk(tree, path)?.let { below(tree, it, path, found, sizes, DEPTH) }
      found.filter { it.startsWith(prefix) }
    }
    // Some providers answer 0 or -1 for a length they do not know. An empty
    // file is only empty where others have a length.
    val told = sizes.values.any { it > 0 }
    names.map { name -> name to sizes[name]?.takeIf { told && it >= 0 } }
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

  /** The id of the folder at `path` under `tree`, or null when there is none. */
  private fun walk(tree: Uri, path: String): String? {
    var dir = DocumentsContract.getTreeDocumentId(tree)
    for (part in path.split('/')) {
      if (part.isEmpty() || part == "." || part == "..") return null
      var next = folders["$tree $dir"]?.get(part)
      if (next == null) {
        relist(tree, dir = dir)
        next = folders["$tree $dir"]?.get(part)
      }
      dir = next ?: return null
    }
    return dir
  }

  /** Add every file in the folder `dir`, called `path`, and in those below it. */
  private fun below(
    tree: Uri,
    dir: String,
    path: String,
    found: MutableList<String>,
    sizes: MutableMap<String, Long>,
    depth: Int,
  ) {
    val here = HashMap<String, Long>()
    for (name in relist(tree, here, dir).keys) {
      found.add("$path/$name")
      here[name]?.let { sizes["$path/$name"] = it }
    }
    if (depth == 0) return
    for ((name, id) in folders["$tree $dir"].orEmpty()) {
      below(tree, id, "$path/$name", found, sizes, depth - 1)
    }
  }

  /** What this remembers of `tree`, listing it the first time. */
  private fun ids(tree: Uri): HashMap<String, String> =
    known["$tree ${DocumentsContract.getTreeDocumentId(tree)}"] ?: relist(tree)

  /**
   * List the folder `dir` of `tree` -- the tree's own unless said -- and
   * remember what it holds, answering its files and filling `sizes` with the
   * lengths the provider gives. A listing is whole or it fails: no answer, or one
   * still being fetched, must not read as a folder with nothing (or less) in
   * it, since a backup would then take what is there for gone.
   */
  private fun relist(
    tree: Uri,
    sizes: MutableMap<String, Long>? = null,
    dir: String = DocumentsContract.getTreeDocumentId(tree),
  ): HashMap<String, String> {
    val kids = DocumentsContract.buildChildDocumentsUriUsingTree(tree, dir)
    val columns = arrayOf(
      DocumentsContract.Document.COLUMN_DOCUMENT_ID,
      DocumentsContract.Document.COLUMN_DISPLAY_NAME,
      DocumentsContract.Document.COLUMN_SIZE,
      DocumentsContract.Document.COLUMN_MIME_TYPE,
    )
    for (attempt in 1..LIST_TRIES) {
      val found = HashMap<String, String>()
      val inside = HashMap<String, String>()
      sizes?.clear()
      val whole = resolver.query(kids, columns, null, null, null)?.use { c ->
        c.extras?.getString(DocumentsContract.EXTRA_ERROR)?.let { throw IOException(it) }
        if (c.extras?.getBoolean(DocumentsContract.EXTRA_LOADING, false) == true) {
          false
        } else {
          while (c.moveToNext()) {
            val id = c.getString(0) ?: continue
            val display = c.getString(1) ?: continue
            if (c.getString(3) == DocumentsContract.Document.MIME_TYPE_DIR) {
              inside[display] = id
              continue
            }
            found[display] = id
            if (!c.isNull(2)) sizes?.put(display, c.getLong(2))
          }
          true
        }
      } ?: false
      if (whole) {
        known["$tree $dir"] = found
        folders["$tree $dir"] = inside
        return found
      }
      if (attempt < LIST_TRIES) Thread.sleep(LIST_WAIT_MS)
    }
    throw IOException("The folder’s list of files didn’t load. Check the connection, then try again.")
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
    /** How often, and how far apart, a listing still loading is asked for. */
    private const val LIST_TRIES = 30
    private const val LIST_WAIT_MS = 1000L

    /** How far below a listed folder is looked: `chunks/3f/…` is one down. */
    private const val DEPTH = 2

    const val LOST = "Jatayu can no longer reach that folder. Choose the folder again in Settings → Backup."
  }
}
