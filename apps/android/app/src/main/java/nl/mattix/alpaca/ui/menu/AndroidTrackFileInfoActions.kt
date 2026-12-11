// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.menu

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import nl.mattix.alpaca.mobile.EditCapabilitiesVm
import nl.mattix.alpaca.mobile.FileInfoActions
import nl.mattix.alpaca.mobile.FileInfoJson
import nl.mattix.alpaca.mobile.FileInfoVm
import nl.mattix.alpaca.state.Libraries
import uniffi.alpaca_mobile_ffi.guessLocalFilenameTagsJson
import uniffi.alpaca_mobile_ffi.inspectLocalFileJson
import uniffi.alpaca_mobile_ffi.localFileArtworkBytes
import uniffi.alpaca_mobile_ffi.saveLocalFileEditJson
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream

private const val MAX_ARTWORK_RAW_BYTES = 2 * 1024 * 1024
private const val MAX_ARTWORK_DIMENSION = 1500
private const val ARTWORK_JPEG_QUALITY = 90
private val libraryRefreshScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

/** Triggers an immediate refresh of Alpaca's phone Media Library index. */
internal fun triggerPhoneLibraryRefresh(context: Context) {
    libraryRefreshScope.launch {
        runCatching {
            val phone = Libraries.phone(context)
            phone.markDirty()
            phone.refresh()
        }
    }
}

/**
 * Notifies Android's MediaStore (`MediaScannerConnection` + `ContentResolver`) that a local audio
 * file was modified, then refreshes Alpaca's own Media Library index once MediaStore finishes
 * re-indexing the updated tags and cover art.
 */
internal fun notifyTrackFileUpdated(
    context: Context,
    targetUri: Uri?,
    directFilePath: String?,
) {
    val scanPath =
        directFilePath?.takeIf { File(it).isFile }
            ?: targetUri?.let { queryMediaDataPath(context, it) }
    if (targetUri != null && targetUri.scheme == "content") {
        runCatching { context.contentResolver.notifyChange(targetUri, null) }
    }
    if (scanPath != null) {
        MediaScannerConnection.scanFile(context, arrayOf(scanPath), null) { _, _ ->
            triggerPhoneLibraryRefresh(context)
        }
    } else {
        triggerPhoneLibraryRefresh(context)
    }
}

@Suppress("DEPRECATION")
private fun queryMediaDataPath(
    context: Context,
    uri: Uri,
): String? =
    runCatching {
        context.contentResolver.query(uri, arrayOf(MediaStore.MediaColumns.DATA), null, null, null)?.use { c ->
            if (c.moveToFirst() && !c.isNull(0)) c.getString(0) else null
        }
    }.getOrNull()

internal fun resolveMediaStoreUri(
    context: Context,
    uri: Uri,
): Uri? =
    when {
        uri.authority == MediaStore.AUTHORITY -> {
            uri
        }

        Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> {
            runCatching { MediaStore.getMediaUri(context, uri) }.getOrNull()
        }

        else -> {
            null
        }
    }

internal fun readArtworkImage(
    context: Context,
    uri: Uri,
): Pair<String, ByteArray>? {
    val rawBytes =
        runCatching {
            context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
        }.getOrNull() ?: return null
    if (rawBytes.isEmpty()) return null
    val detectedMime =
        context.contentResolver
            .getType(uri)
            .orEmpty()
            .ifBlank { "image/jpeg" }
    if (rawBytes.size <= MAX_ARTWORK_RAW_BYTES) {
        return detectedMime to rawBytes
    }
    val decoded = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size) ?: return detectedMime to rawBytes
    val maxSide = maxOf(decoded.width, decoded.height)
    val scaled =
        if (maxSide > MAX_ARTWORK_DIMENSION) {
            val ratio = MAX_ARTWORK_DIMENSION.toFloat() / maxSide.toFloat()
            val w = (decoded.width * ratio).toInt().coerceAtLeast(1)
            val h = (decoded.height * ratio).toInt().coerceAtLeast(1)
            Bitmap.createScaledBitmap(decoded, w, h, true).also {
                if (it !== decoded) decoded.recycle()
            }
        } else {
            decoded
        }
    val out = ByteArrayOutputStream()
    scaled.compress(Bitmap.CompressFormat.JPEG, ARTWORK_JPEG_QUALITY, out)
    scaled.recycle()
    return "image/jpeg" to out.toByteArray()
}

/** Writes artwork bytes to `cacheDir/shared_art/` and opens the native Android Share sheet. */
internal fun shareArtwork(
    context: Context,
    suggestedName: String,
    mime: String,
    bytes: ByteArray,
) {
    runCatching {
        val dir = File(context.cacheDir, "shared_art").apply { mkdirs() }
        val safeName = suggestedName.replace(Regex("[^A-Za-z0-9._\\- ]"), "_")
        val file = File(dir, safeName)
        FileOutputStream(file).use { it.write(bytes) }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        val share =
            Intent(Intent.ACTION_SEND).apply {
                type = mime.ifBlank { "image/*" }
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        val chooser =
            Intent.createChooser(share, null).apply {
                if (context !is Activity) addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
        context.startActivity(chooser)
    }
}

/**
 * Bridges [nl.mattix.alpaca.mobile.AlpacaFileInfoDialog] to `alpaca-mobile-ffi` (`lofty` +
 * sidecar discovery) for both direct filesystem paths and Android `content://` URIs
 * (SAF / MediaStore).
 */
internal class AndroidTrackFileInfoActions(
    private val context: Context,
    private val onUnreadableChange: (Boolean) -> Unit = {},
) : FileInfoActions {
    private val lock = Any()
    private var stagedLocation: String? = null
    private var stagedFile: File? = null
    private var stagedDisplayName: String? = null
    private var stagedWriteUri: Uri? = null

    override fun inspect(location: String): FileInfoVm? {
        val resolved = resolvePath(location)
        onUnreadableChange(resolved == null)
        return resolved?.let { file ->
            runCatching { inspectLocalFileJson(file.path) }
                .mapCatching { raw -> FileInfoJson.decodeFromString(FileInfoVm.serializer(), raw) }
                .map { parsed -> adjustForDisplay(parsed, location, file) }
                .getOrNull()
        }
    }

    override fun artworkBytes(
        location: String,
        artId: String,
    ): ByteArray? {
        val resolved = resolvePath(location) ?: return null
        return runCatching { localFileArtworkBytes(resolved.path, artId) }.getOrNull()
    }

    override fun saveEdit(
        location: String,
        editJson: String,
    ): Result<FileInfoVm> =
        runCatching {
            val resolved = resolvePath(location) ?: error("File is no longer accessible")
            val targetUri = resolved.writeTargetUri
            if (resolved.isContentUri && targetUri == null) {
                error("Write permission is required to edit this file")
            }
            val updatedJson = saveLocalFileEditJson(resolved.path, editJson)
            if (resolved.isContentUri && targetUri != null) {
                writeBackContentUri(targetUri, File(resolved.path))
                notifyTrackFileUpdated(context, targetUri, directFilePath = null)
            } else {
                notifyTrackFileUpdated(context, targetUri = null, directFilePath = resolved.path)
            }
            val parsed = FileInfoJson.decodeFromString(FileInfoVm.serializer(), updatedJson)
            adjustForDisplay(parsed, location, resolved)
        }

    override fun guessFilenameTags(location: String): Map<String, String> {
        val resolved = resolvePath(location) ?: return emptyMap()
        return runCatching {
            FileInfoJson.decodeFromString<Map<String, String>>(guessLocalFilenameTagsJson(resolved.path))
        }.getOrDefault(emptyMap())
    }

    /** Re-checks write access on the staged URI right after `MediaStore.createWriteRequest` succeeds. */
    fun refreshWritability() {
        synchronized(lock) {
            val loc = stagedLocation ?: return
            stagedWriteUri = findWritableUri(Uri.parse(loc))
        }
    }

    fun cleanup() {
        synchronized(lock) {
            stagedFile?.parentFile?.deleteRecursively()
            stagedFile = null
            stagedLocation = null
            stagedDisplayName = null
            stagedWriteUri = null
        }
    }

    private fun adjustForDisplay(
        vm: FileInfoVm,
        originalLocation: String,
        resolved: ResolvedFile,
    ): FileInfoVm {
        if (!resolved.isContentUri) return vm
        val caps =
            if (resolved.writeTargetUri != null) {
                vm.capabilities
            } else {
                EditCapabilitiesVm(
                    readOnlyReason = "Read-only file (open inside app to grant write access)",
                )
            }
        return vm.copy(
            location = resolved.displayName ?: originalLocation,
            displayName = resolved.displayName?.substringBeforeLast('.') ?: vm.displayName,
            capabilities = caps,
        )
    }

    private fun resolvePath(location: String): ResolvedFile? {
        val normalized = location.removePrefix("file://")
        return when {
            normalized.startsWith("/") -> {
                val file = File(normalized)
                if (file.isFile) {
                    ResolvedFile(
                        path = file.absolutePath,
                        isContentUri = false,
                        displayName = file.name,
                        writeTargetUri = if (file.canWrite()) Uri.fromFile(file) else null,
                    )
                } else {
                    null
                }
            }

            location.startsWith("content://") -> {
                resolveContentUri(location)
            }

            else -> {
                null
            }
        }
    }

    private fun resolveContentUri(location: String): ResolvedFile? =
        synchronized(lock) {
            val existing = stagedFile
            if (stagedLocation == location && existing != null && existing.isFile) {
                ResolvedFile(
                    path = existing.absolutePath,
                    isContentUri = true,
                    displayName = stagedDisplayName,
                    writeTargetUri = stagedWriteUri,
                )
            } else {
                stageContentUri(location)
            }
        }

    private fun stageContentUri(location: String): ResolvedFile? {
        stagedFile?.parentFile?.deleteRecursively()
        stagedFile = null
        stagedLocation = null

        val uri = Uri.parse(location)
        val displayName = queryDisplayName(uri) ?: "track.audio"
        val safeName = displayName.replace(Regex("[^A-Za-z0-9._\\- ]"), "_")
        val stageDir = File(context.cacheDir, "file_info/${location.hashCode().toUInt()}")
        stageDir.mkdirs()
        val target = File(stageDir, safeName)

        val copied =
            runCatching {
                context.contentResolver.openInputStream(uri)?.use { input ->
                    FileOutputStream(target).use { output -> input.copyTo(output) }
                    true
                } ?: false
            }.getOrDefault(false)
        if (!copied || !target.isFile || target.length() == 0L) {
            stageDir.deleteRecursively()
            return null
        }

        val writeUri = findWritableUri(uri)
        stagedLocation = location
        stagedFile = target
        stagedDisplayName = displayName
        stagedWriteUri = writeUri
        return ResolvedFile(
            path = target.absolutePath,
            isContentUri = true,
            displayName = displayName,
            writeTargetUri = writeUri,
        )
    }

    private fun findWritableUri(uri: Uri): Uri? {
        if (canOpenReadWrite(uri)) return uri
        val mediaUri = resolveMediaStoreUri(context, uri)
        return if (mediaUri != null && mediaUri != uri && canOpenReadWrite(mediaUri)) mediaUri else null
    }

    private fun canOpenReadWrite(uri: Uri): Boolean =
        runCatching {
            context.contentResolver.openFileDescriptor(uri, "rw")?.use { true } ?: false
        }.getOrDefault(false)

    private fun queryDisplayName(uri: Uri): String? =
        runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst() && !c.isNull(0)) c.getString(0) else null
            }
        }.getOrNull()
            ?: uri.lastPathSegment?.substringAfterLast('/')

    private fun writeBackContentUri(
        uri: Uri,
        sourceFile: File,
    ) {
        val stream =
            context.contentResolver.openOutputStream(uri, "wt")
                ?: context.contentResolver.openOutputStream(uri, "w")
                ?: error("Could not open document for writing")
        stream.use { output ->
            sourceFile.inputStream().use { input -> input.copyTo(output) }
            output.flush()
        }
    }

    private data class ResolvedFile(
        val path: String,
        val isContentUri: Boolean,
        val displayName: String?,
        val writeTargetUri: Uri?,
    )
}
