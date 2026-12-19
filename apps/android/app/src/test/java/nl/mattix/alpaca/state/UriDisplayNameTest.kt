// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.app.Application
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class UriDisplayNameTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun `resolves the display name instead of the opaque document id`() {
        // lastPathSegment of a Downloads uri is the document id, "msf:19"
        Robolectric.buildContentProvider(FakeDocumentsProvider::class.java).create("com.fake.documents")
        val uri = Uri.parse("content://com.fake.documents/document/msf%3A19")
        assertEquals("TopazAmp1-2.wsz", app.displayNameOf(uri))
    }

    @Test
    fun `falls back to the last path segment when nothing answers the query`() {
        val uri = Uri.parse("file:///sdcard/Download/XMMS-Turquoise.wsz")
        assertEquals("XMMS-Turquoise.wsz", app.displayNameOf(uri))
    }
}
