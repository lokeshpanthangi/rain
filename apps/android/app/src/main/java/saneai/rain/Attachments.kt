package saneai.rain

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.pdf.PdfRenderer
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.exifinterface.media.ExifInterface
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import java.io.File
import java.util.UUID
import java.util.concurrent.TimeUnit
import java.util.zip.ZipInputStream
import uniffi.rain_core.Attachment

/**
 * Files and photos for a message. Each is copied into the app's own storage
 * and read on the phone: the words in a document, the text in a photo. The
 * model gets those words; a photo itself goes only to a cloud model the
 * person picked. Call from a background thread.
 */
object Attachments {
    /** Photos are made smaller to this long side before they're kept. */
    private const val PHOTO_SIDE = 1600
    private const val MAX_TEXT = 200_000
    private const val MAX_FILE_BYTES = 100L * 1024 * 1024
    private const val MAX_PDF_PAGES = 12
    /** Still frames taken from a video, saved beside it as `<file>.frameN.jpg`. */
    private const val VIDEO_FRAMES = 4
    private const val FRAME_SIDE = 1024

    fun dir(context: Context): File = File(context.filesDir, "attachments").apply { mkdirs() }

    /** Copy and read one file the person picked or shared. Null when it can't be opened. */
    fun take(context: Context, uri: Uri): Attachment? = runCatching {
        val resolver = context.contentResolver
        val name = displayName(context, uri)
        val mime = (resolver.getType(uri) ?: guessMime(name)).lowercase()
        if (mime.startsWith("image/")) photo(context, uri, name) else file(context, uri, name, mime)
    }.getOrNull()

    /** A photo from the camera, already saved at [file]. */
    fun fromCamera(context: Context, file: File): Attachment? = runCatching {
        val att = photo(context, Uri.fromFile(file), "Photo.jpg")
        file.delete()
        att
    }.getOrNull()

    /** A file the camera can write to, inside the app's storage. */
    fun cameraFile(context: Context): File = File(dir(context), "camera-${UUID.randomUUID()}.jpg")

    private fun photo(context: Context, uri: Uri, name: String): Attachment? {
        val resolver = context.contentResolver
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        val longest = maxOf(bounds.outWidth, bounds.outHeight)
        if (longest <= 0) return null
        var sample = 1
        while (longest / (sample * 2) >= PHOTO_SIDE) sample *= 2
        val decoded = resolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample })
        } ?: return null
        val turned = rotate(decoded, orientation(context, uri))
        val scale = PHOTO_SIDE.toFloat() / maxOf(turned.width, turned.height)
        val sized = if (scale < 1f) {
            Bitmap.createScaledBitmap(turned, (turned.width * scale).toInt(), (turned.height * scale).toInt(), true)
        } else {
            turned
        }
        val out = File(dir(context), "${UUID.randomUUID()}.jpg")
        out.outputStream().use { flatten(sized).compress(Bitmap.CompressFormat.JPEG, 85, it) }
        val words = readText(sized)
        val base = name.substringBeforeLast('.').ifBlank { "Photo" }
        return Attachment("$base.jpg", "image/jpeg", out.absolutePath, words)
    }

    private fun file(context: Context, uri: Uri, name: String, mime: String): Attachment? {
        val ext = name.substringAfterLast('.', "bin").filter { it.isLetterOrDigit() }.take(8).ifEmpty { "bin" }
        val out = File(dir(context), UUID.randomUUID().toString() + "." + ext)
        // A copy can't fill the phone: past the limit it is dropped.
        val copied = context.contentResolver.openInputStream(uri)?.use { input ->
            out.outputStream().use { output ->
                val buf = ByteArray(64 * 1024)
                var total = 0L
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > MAX_FILE_BYTES) return@use false
                    output.write(buf, 0, n)
                }
                true
            }
        } ?: return null
        if (!copied) {
            out.delete()
            return null
        }
        val text = when {
            mime == "application/pdf" || name.endsWith(".pdf", true) -> pdfText(out)
            mime.contains("wordprocessingml") || name.endsWith(".docx", true) -> docxText(out)
            mime.startsWith("video/") -> videoFrames(out)
            isText(mime, name) -> out.inputStream().bufferedReader().use { r ->
                val buf = CharArray(MAX_TEXT)
                val n = r.read(buf)
                if (n > 0) String(buf, 0, n) else ""
            }
            else -> null
        }
        return Attachment(name, mime, out.absolutePath, text?.trim()?.takeIf { it.isNotEmpty() })
    }

    /** Delete the copies for attachments that never got sent. */
    fun discard(list: List<Attachment>) {
        list.forEach { item ->
            runCatching {
                val file = File(item.path)
                file.delete()
                for (n in 1..VIDEO_FRAMES) File(item.path + ".frame$n.jpg").delete()
                // Files Mira made sit one to a folder; drop the empty folder too.
                val folder = file.parentFile
                if (folder?.parentFile?.name == "made" && folder.list().isNullOrEmpty()) folder.delete()
            }
        }
    }

    /** A small picture of a photo for the chat, or null. */
    fun thumbnail(path: String, side: Int): Bitmap? = runCatching {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, bounds)
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= side) sample *= 2
        BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
    }.getOrNull()

    // --- Reading ------------------------------------------------------------

    /** The text in a picture, read on the phone. Null when there's none or the reader isn't ready. */
    private fun readText(bitmap: Bitmap): String? = runCatching {
        val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
        try {
            Tasks.await(recognizer.process(InputImage.fromBitmap(bitmap, 0)), 15, TimeUnit.SECONDS).text
        } finally {
            recognizer.close()
        }
    }.getOrNull()?.trim()?.takeIf { it.isNotEmpty() }

    /**
     * A few still frames from a video, spread over its length and saved
     * beside it for the model to look at, and what the phone reads from
     * them: how long it is and any words on screen. Its sound isn't read.
     */
    private fun videoFrames(file: File): String? = runCatching {
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(file.absolutePath)
            val ms = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
            val words = linkedSetOf<String>()
            var saved = 0
            for (i in 0 until VIDEO_FRAMES) {
                // 10%, 35%, 60%, 85% of the way in; a clip with no length gives its first frame.
                val at = if (ms > 0) ms * 1000 * (10 + 25 * i) / 100 else 0L
                val raw = retriever.getFrameAtTime(at, MediaMetadataRetriever.OPTION_CLOSEST_SYNC) ?: continue
                val scale = FRAME_SIDE.toFloat() / maxOf(raw.width, raw.height)
                val frame = if (scale < 1f) {
                    Bitmap.createScaledBitmap(raw, (raw.width * scale).toInt(), (raw.height * scale).toInt(), true)
                } else {
                    raw
                }
                saved += 1
                File(file.absolutePath + ".frame$saved.jpg").outputStream().use {
                    frame.compress(Bitmap.CompressFormat.JPEG, 80, it)
                }
                readText(frame)?.lines()?.map { it.trim() }?.filter { it.isNotEmpty() }?.let { words.addAll(it) }
                if (ms <= 0) break
            }
            buildString {
                if (ms > 0) append("Length ${ms / 60_000}:${"%02d".format((ms / 1000) % 60)}. ")
                append("$saved still frames taken.")
                if (words.isNotEmpty()) append("\nWords on screen:\n").append(words.joinToString("\n").take(4000))
            }
        } finally {
            retriever.release()
        }
    }.getOrNull()

    private fun pdfText(file: File): String? = runCatching {
        ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY).use { fd ->
            PdfRenderer(fd).use { pdf ->
                val pages = minOf(pdf.pageCount, MAX_PDF_PAGES)
                val text = StringBuilder()
                for (i in 0 until pages) {
                    pdf.openPage(i).use { page ->
                        val words = if (Build.VERSION.SDK_INT >= 35) {
                            page.textContents.joinToString("\n") { it.text }.trim()
                        } else {
                            ""
                        }
                        val got = words.ifEmpty {
                            // Older phones, or a scanned page: read the page as a picture.
                            val scale = 1400f / maxOf(page.width, page.height)
                            val bmp = Bitmap.createBitmap((page.width * scale).toInt(), (page.height * scale).toInt(), Bitmap.Config.ARGB_8888)
                            bmp.eraseColor(Color.WHITE)
                            page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                            readText(bmp).orEmpty().also { bmp.recycle() }
                        }
                        if (got.isNotBlank()) text.append("Page ${i + 1}:\n").append(got).append("\n\n")
                    }
                    if (text.length > MAX_TEXT) break
                }
                if (pdf.pageCount > pages) text.append("(Only the first $pages of ${pdf.pageCount} pages were read.)")
                text.toString()
            }
        }
    }.getOrNull()

    private fun docxText(file: File): String? = runCatching {
        ZipInputStream(file.inputStream()).use { zip ->
            generateSequence { zip.nextEntry }.firstOrNull { it.name == "word/document.xml" } ?: return null
            val xml = zip.readBytes().toString(Charsets.UTF_8)
            xml.replace(Regex("</w:p>"), "\n")
                .replace(Regex("<[^>]+>"), "")
                .replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
                .take(MAX_TEXT)
        }
    }.getOrNull()

    private fun isText(mime: String, name: String): Boolean =
        mime.startsWith("text/") || mime in setOf("application/json", "application/xml", "application/csv") ||
            name.substringAfterLast('.', "").lowercase() in setOf("txt", "md", "csv", "json", "xml", "log", "html", "htm", "yaml", "yml", "ics", "vcf")

    // --- Helpers ------------------------------------------------------------

    private fun displayName(context: Context, uri: Uri): String {
        if (uri.scheme == "file") return uri.lastPathSegment ?: "File"
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            }
        }.getOrNull()?.takeIf { it.isNotBlank() } ?: "File"
    }

    private fun guessMime(name: String): String = when (name.substringAfterLast('.', "").lowercase()) {
        "jpg", "jpeg" -> "image/jpeg"
        "png" -> "image/png"
        "webp" -> "image/webp"
        "heic" -> "image/heic"
        "pdf" -> "application/pdf"
        "txt", "md", "log" -> "text/plain"
        "csv" -> "text/csv"
        "json" -> "application/json"
        "docx" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        "mp4", "m4v" -> "video/mp4"
        "mov" -> "video/quicktime"
        "3gp" -> "video/3gpp"
        "webm" -> "video/webm"
        "mkv" -> "video/x-matroska"
        else -> "application/octet-stream"
    }

    private fun orientation(context: Context, uri: Uri): Int = runCatching {
        context.contentResolver.openInputStream(uri)?.use {
            ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        }
    }.getOrNull() ?: ExifInterface.ORIENTATION_NORMAL

    private fun rotate(bitmap: Bitmap, orientation: Int): Bitmap {
        val degrees = when (orientation) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> return bitmap
        }
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, Matrix().apply { postRotate(degrees) }, true)
    }

    /** JPEG has no see-through parts: put a PNG's clear areas on white. */
    private fun flatten(bitmap: Bitmap): Bitmap {
        if (!bitmap.hasAlpha()) return bitmap
        val out = Bitmap.createBitmap(bitmap.width, bitmap.height, Bitmap.Config.ARGB_8888)
        android.graphics.Canvas(out).apply { drawColor(Color.WHITE); drawBitmap(bitmap, 0f, 0f, null) }
        return out
    }
}
