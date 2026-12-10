// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.R

/** Notices shown when the device has no document or file picker. */
object PickerPrompts {
    /**
     * Explains that no file picker could be opened. When [openLibrary] is given, offers the
     * Media Library instead.
     */
    fun noFilePicker(
        words: Words,
        openLibrary: (() -> Unit)? = null,
        onDone: () -> Unit,
    ): AmpPrompt =
        if (openLibrary != null) {
            AmpPrompt(
                title = words.get(R.string.picker_unavailable_title),
                body = words.get(R.string.picker_unavailable_library_body),
                confirmLabel = words.get(R.string.picker_open_library),
                dismissLabel = words.get(R.string.prompt_close),
                onConfirm = {
                    onDone()
                    openLibrary()
                },
            )
        } else {
            AmpPrompt(
                title = words.get(R.string.picker_unavailable_title),
                body = words.get(R.string.picker_unavailable_body),
                confirmLabel = words.get(R.string.prompt_ok),
                dismissLabel = null,
                onConfirm = onDone,
            )
        }
}
