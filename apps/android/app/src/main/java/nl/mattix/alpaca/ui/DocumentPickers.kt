// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui

import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState

private const val ANY_MIME = "*/*"

/**
 * Runs [launch] and returns false when no activity on the device handles the intent.
 * Automotive headunits and stripped builds often disable or omit `DocumentsUI`.
 */
internal fun tryStart(launch: () -> Unit): Boolean =
    try {
        launch()
        true
    } catch (_: ActivityNotFoundException) {
        false
    }

/**
 * Tries [open] (`ACTION_OPEN_DOCUMENT`), then falls back to [getContent] (`ACTION_GET_CONTENT`,
 * which OEM file managers often still answer). Calls [onUnavailable] when neither exists.
 */
internal fun launchDocumentPicker(
    mimeTypes: Array<String>,
    open: (Array<String>) -> Unit,
    getContent: (String) -> Unit,
    onUnavailable: () -> Unit,
): Boolean {
    if (tryStart { open(mimeTypes) }) return true
    val fallbackType = mimeTypes.singleOrNull() ?: ANY_MIME
    if (tryStart { getContent(fallbackType) }) return true
    onUnavailable()
    return false
}

/**
 * A document picker that falls back from `ACTION_OPEN_DOCUMENT` to `ACTION_GET_CONTENT`,
 * calling [onUnavailable] when neither exists on the device.
 */
@Composable
internal fun rememberDocumentPicker(
    onUnavailable: () -> Unit,
    onPicked: (Uri?) -> Unit,
): (Array<String>) -> Unit {
    val primary = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), onPicked)
    val fallback = rememberLauncherForActivityResult(ActivityResultContracts.GetContent(), onPicked)
    val unavailable by rememberUpdatedState(onUnavailable)
    return remember(primary, fallback) {
        { mimeTypes ->
            launchDocumentPicker(
                mimeTypes = mimeTypes,
                open = primary::launch,
                getContent = fallback::launch,
                onUnavailable = { unavailable() },
            )
        }
    }
}

/** A folder picker (`ACTION_OPEN_DOCUMENT_TREE`) that calls [onUnavailable] if none is installed. */
@Composable
internal fun rememberFolderPicker(
    onUnavailable: () -> Unit,
    onPicked: (Uri?) -> Unit,
): (Uri?) -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree(), onPicked)
    val unavailable by rememberUpdatedState(onUnavailable)
    return remember(launcher) {
        { initialLocation ->
            if (!tryStart { launcher.launch(initialLocation) }) unavailable()
        }
    }
}

/** A document creator (`ACTION_CREATE_DOCUMENT`) that calls [onUnavailable] if no picker is installed. */
@Composable
internal fun rememberDocumentCreator(
    mimeType: String,
    onUnavailable: () -> Unit,
    onCreated: (Uri?) -> Unit,
): (String) -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument(mimeType), onCreated)
    val unavailable by rememberUpdatedState(onUnavailable)
    return remember(launcher) {
        { fileName ->
            if (!tryStart { launcher.launch(fileName) }) unavailable()
        }
    }
}

/** [rememberDocumentPicker] for an activity's `onCreate`. */
internal fun ComponentActivity.registerDocumentPicker(
    onUnavailable: () -> Unit,
    onPicked: (Uri?) -> Unit,
): (Array<String>) -> Unit {
    val primary = registerForActivityResult(ActivityResultContracts.OpenDocument(), onPicked)
    val fallback = registerForActivityResult(ActivityResultContracts.GetContent(), onPicked)
    return { mimeTypes ->
        launchDocumentPicker(
            mimeTypes = mimeTypes,
            open = primary::launch,
            getContent = fallback::launch,
            onUnavailable = onUnavailable,
        )
    }
}

/** [rememberFolderPicker] for an activity's `onCreate`. */
internal fun ComponentActivity.registerFolderPicker(
    onUnavailable: () -> Unit,
    onPicked: (Uri?) -> Unit,
): (Uri?) -> Unit {
    val launcher = registerForActivityResult(ActivityResultContracts.OpenDocumentTree(), onPicked)
    return { initialLocation ->
        if (!tryStart { launcher.launch(initialLocation) }) onUnavailable()
    }
}
