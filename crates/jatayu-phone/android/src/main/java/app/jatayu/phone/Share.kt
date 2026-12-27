package app.jatayu.phone

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.webkit.MimeTypeMap
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.io.InputStream

/**
 * Files the app wrote into `share/` in its cache folder, given out. The
 * system's share sheet has no "save to this phone", so the person is asked
 * first: share, open in another app, or save.
 */
class Share(private val activity: Activity) {
  /**
   * The files at `paths`, if every one is a file in a folder of the cache's
   * `share/`, which is all the app's file provider hands out of the cache;
   * else null.
   */
  fun files(paths: List<String>): List<File>? {
    val root = File(activity.cacheDir, "share").canonicalFile
    val files = paths.map { File(it).canonicalFile }
    val ours = files.isNotEmpty() && files.all { it.isFile && it.parentFile?.parentFile == root }
    return if (ours) files else null
  }

  /** The three choices. Exactly one of the four is called, on the main thread. */
  fun ask(
    files: List<File>,
    open: Boolean,
    send: () -> Unit,
    view: () -> Unit,
    save: () -> Unit,
    cancel: () -> Unit,
  ) {
    val choices = mutableListOf("Share…" to send)
    if (open && files.size == 1) choices.add("Open in another app" to view)
    choices.add("Save to this phone" to save)
    AlertDialog.Builder(activity)
      .setTitle(files.singleOrNull()?.name ?: "${files.size} files")
      .setItems(choices.map { it.first }.toTypedArray()) { _, which -> choices[which].second() }
      .setOnCancelListener { cancel() }
      .show()
  }

  fun send(files: List<File>) {
    val uris = files.map(::uri)
    val send = if (uris.size == 1) {
      Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uris.first())
    } else {
      Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris))
    }
    send.type = files.map(::mime).distinct().singleOrNull() ?: "*/*"
    // The clip is what carries the permission to read through the chooser.
    val clip = ClipData.newRawUri("", uris.first())
    uris.drop(1).forEach { clip.addItem(ClipData.Item(it)) }
    send.clipData = clip
    send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    activity.startActivity(Intent.createChooser(send, null))
  }

  fun view(file: File) {
    val view = Intent(Intent.ACTION_VIEW)
      .setDataAndType(uri(file), mime(file))
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    activity.startActivity(view)
  }

  /** The system's picker: a new file for one, a folder for several. */
  fun saveIntent(files: List<File>): Intent {
    val one = files.singleOrNull() ?: return Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
    return Intent(Intent.ACTION_CREATE_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType(mime(one))
      .putExtra(Intent.EXTRA_TITLE, one.name)
  }

  /** Write the one file into the document the person made. */
  fun saveTo(document: Uri, files: List<Pair<String, InputStream>>) {
    write(document, files.first().second)
  }

  /** Make a document for each in the folder the person picked. */
  fun saveInto(tree: Uri, files: List<Pair<String, InputStream>>) {
    val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    for ((name, input) in files) {
      val document = DocumentsContract.createDocument(activity.contentResolver, parent, mime(File(name)), name)
        ?: throw IOException("The folder would not make a file called $name")
      write(document, input)
    }
  }

  private fun write(document: Uri, input: InputStream) {
    val out = activity.contentResolver.openOutputStream(document, "wt")
      ?: throw IOException("That place would not open the file for writing")
    out.use { input.copyTo(it) }
  }

  fun saved() {
    Toast.makeText(activity, "Saved to this phone", Toast.LENGTH_SHORT).show()
  }

  /** Remove the files, and the folders that held only them. */
  fun remove(files: List<File>) {
    files.forEach { it.delete() }
    // Fails, as it should, while something else is in the folder.
    files.mapNotNull { it.parentFile }.distinct().forEach { it.delete() }
  }

  private fun uri(file: File): Uri =
    FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)

  private fun mime(file: File): String =
    MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())
      ?: "application/octet-stream"
}
