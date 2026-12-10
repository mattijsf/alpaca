// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import nl.mattix.alpaca.state.PickerPrompts
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.state.displayNameOf

/**
 * Imports a `.zip` of `.milk` presets when something asks for one.
 *
 * A launcher belongs to the composition that created it, so whatever offers the import sets
 * `presetPickRequested` and this composable, which the screen always composes, launches.
 *
 * `application/octet-stream` is in the filter because some providers give a `.zip` no type
 * of its own.
 */
@Composable
fun PresetPicker(vm: WinampViewModel) {
    val context = LocalContext.current
    val picker =
        rememberDocumentPicker(
            onUnavailable = {
                vm.state.prompt = PickerPrompts.noFilePicker(vm.words) { vm.state.prompt = null }
            },
        ) { uri ->
            if (uri == null) return@rememberDocumentPicker
            context.contentResolver.openInputStream(uri)?.let { stream ->
                vm.presetOps.import(stream, context.displayNameOf(uri)?.removeSuffix(".zip") ?: "presets")
            }
        }
    LaunchedEffect(vm.state.presetPickRequested) {
        if (!vm.state.presetPickRequested) return@LaunchedEffect
        vm.state.presetPickRequested = false
        picker(arrayOf("application/zip", "application/octet-stream"))
    }
}
