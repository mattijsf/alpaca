// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class TrackRatingTest {
    @Test
    fun reloadAndClearKeepPersonalScoresSeparateFromTagsAndSources() =
        runBlocking {
            val app = ApplicationProvider.getApplicationContext<Application>()
            val location = "source:example/track:2"
            val first = TrackRatings()
            first.load(app)
            first.rate(location, 80)
            first.rate("file:///song.wav", 40)
            val next = TrackRatings()
            next.load(app)
            assertEquals(80, next.rating("example:track:2"))
            assertNull(next.rating("other:track:2"))
            next.rememberTag("file:///song.wav", 100)
            assertEquals(40, next.rating("file:///song.wav"))
            next.rate(location, 0)
            val last = TrackRatings()
            last.load(app)
            last.rememberTag(location, 60)
            assertEquals(0, last.rating(location))
        }
}
