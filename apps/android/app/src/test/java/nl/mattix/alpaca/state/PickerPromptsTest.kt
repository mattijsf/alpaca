// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** [PickerPrompts] wording and actions when a device has no system document or file picker. */
class PickerPromptsTest {
    private val words = EnglishWords

    @Test
    fun `without a library action the prompt is a plain notice`() {
        var done = false
        val prompt = PickerPrompts.noFilePicker(words, onDone = { done = true })

        assertEquals("No file picker", prompt.title)
        assertEquals("This device does not have a file picker that Alpaca can open.", prompt.body)
        assertEquals("OK", prompt.confirmLabel)
        assertNull(prompt.dismissLabel)

        prompt.onConfirm()
        assertTrue(done)
    }

    @Test
    fun `with a library action the prompt offers the Media Library and closes on confirm`() {
        val calls = mutableListOf<String>()
        val prompt =
            PickerPrompts.noFilePicker(
                words,
                onDone = { calls += "done" },
                openLibrary = { calls += "library" },
            )

        assertEquals("No file picker", prompt.title)
        assertEquals(
            "This device does not have a file picker that Alpaca can open. " +
                "You can browse and play your music from the Media Library instead.",
            prompt.body,
        )
        assertEquals("Open Media Library", prompt.confirmLabel)
        assertEquals("Close", prompt.dismissLabel)

        prompt.onConfirm()
        assertEquals(listOf("done", "library"), calls)
    }
}
