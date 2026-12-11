// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.backend.media3

import android.content.Context
import android.os.Looper
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.Player
import androidx.media3.datasource.TransferListener
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.drm.DrmSessionEventListener
import androidx.media3.exoplayer.drm.DrmSessionManager
import androidx.media3.exoplayer.drm.DrmSessionManagerProvider
import androidx.media3.exoplayer.source.MediaPeriod
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.MediaSourceEventListener
import androidx.media3.exoplayer.source.ShuffleOrder
import androidx.media3.exoplayer.source.SinglePeriodTimeline
import androidx.media3.exoplayer.source.TrackGroupArray
import androidx.media3.exoplayer.upstream.Allocator
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.test.utils.FakeMediaPeriod
import androidx.media3.test.utils.FakeMediaSource
import androidx.media3.test.utils.robolectric.RobolectricUtil
import androidx.media3.test.utils.robolectric.TestPlayerRunHelper
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.Transport
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.FileNotFoundException

/**
 * Verifies [Media3Backend] skips past unplayable tracks automatically like Winamp,
 * respects shuffle order, wraps when starting on a dead tail track, and stops cleanly
 * without looping when nothing in the playlist can play.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class UnplayableSkipTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private var backend: Media3Backend? = null
    private var player: ExoPlayer? = null

    private fun tracks(count: Int): List<Track> = (0 until count).map { i -> Track("t$i", "Artist $i", "Title $i", 10_000L) }

    private fun backend(
        sources: MediaSource.Factory,
        count: Int,
    ): Media3Backend {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val exo =
            ExoPlayer
                .Builder(context)
                .setMediaSourceFactory(sources)
                .build()
        player = exo
        return Media3Backend(tracks(count), scope, exo).also {
            backend = it
            idle()
        }
    }

    private fun idle() = shadowOf(Looper.getMainLooper()).idle()

    @After
    fun tearDown() {
        backend?.release()
        scope.cancel()
        idle()
    }

    /** Sources whose listed media IDs fail on prepare while all other rows play cleanly. */
    private class SelectiveFailSources(
        private val failingIds: Set<String>,
    ) : MediaSource.Factory {
        val attempted = mutableListOf<String>()

        override fun setDrmSessionManagerProvider(provider: DrmSessionManagerProvider) = this

        override fun setLoadErrorHandlingPolicy(policy: LoadErrorHandlingPolicy) = this

        override fun getSupportedTypes() = intArrayOf(C.CONTENT_TYPE_OTHER)

        override fun createMediaSource(mediaItem: MediaItem): MediaSource {
            val id = mediaItem.mediaId
            val format = Format.Builder().setSampleMimeType(MimeTypes.AUDIO_RAW).build()
            val timeline = SinglePeriodTimeline(10_000_000L, true, false, false, null, mediaItem)
            return object : FakeMediaSource(timeline, format) {
                override fun createMediaPeriod(
                    periodId: MediaSource.MediaPeriodId,
                    trackGroupArray: TrackGroupArray,
                    allocator: Allocator,
                    mediaSourceEventDispatcher: MediaSourceEventListener.EventDispatcher,
                    drmSessionManager: DrmSessionManager,
                    drmEventDispatcher: DrmSessionEventListener.EventDispatcher,
                    transferListener: TransferListener?,
                ): MediaPeriod {
                    attempted += id
                    if (id !in failingIds) {
                        return super.createMediaPeriod(
                            periodId,
                            trackGroupArray,
                            allocator,
                            mediaSourceEventDispatcher,
                            drmSessionManager,
                            drmEventDispatcher,
                            transferListener,
                        )
                    }
                    return object : FakeMediaPeriod(
                        trackGroupArray,
                        allocator,
                        0L,
                        mediaSourceEventDispatcher,
                        drmSessionManager,
                        drmEventDispatcher,
                        true,
                    ) {
                        override fun maybeThrowPrepareError() = throw FileNotFoundException("missing $id")
                    }
                }
            }
        }
    }

    @Test
    fun `pressing play on an unplayable track skips consecutive dead tracks to the next playable one`() {
        val sources = SelectiveFailSources(setOf("t0", "t1", "t2", "t3", "t4"))
        val subject = backend(sources, count = 6)

        subject.play()
        RobolectricUtil.runMainLooperUntil { player!!.playbackState == Player.STATE_READY }
        idle()

        assertEquals(5, subject.state.value.currentIndex)
        assertEquals(Transport.Playing, subject.state.value.transport)
        assertEquals(listOf("t0", "t1", "t2", "t3", "t4", "t5"), sources.attempted.distinct())
    }

    @Test
    fun `pressing play on a dead last track wraps to find a playable track`() {
        val sources = SelectiveFailSources(setOf("t2"))
        val subject = backend(sources, count = 3)

        subject.playAt(2)
        RobolectricUtil.runMainLooperUntil { player!!.playbackState == Player.STATE_READY }
        idle()

        assertEquals(0, subject.state.value.currentIndex)
        assertEquals(Transport.Playing, subject.state.value.transport)
    }

    @Test
    fun `unplayable track under shuffle skips along the shuffle order`() {
        val sources = SelectiveFailSources(setOf("t0", "t3"))
        val subject = backend(sources, count = 4)
        subject.setShuffle(true)
        player!!.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(intArrayOf(0, 3, 2, 1), 0L))
        idle()

        subject.play()
        RobolectricUtil.runMainLooperUntil { player!!.playbackState == Player.STATE_READY }
        idle()

        assertEquals(2, subject.state.value.currentIndex)
        assertEquals(Transport.Playing, subject.state.value.transport)
    }

    @Test
    fun `when every track in the queue is unplayable playback stops cleanly after one pass`() {
        val sources = SelectiveFailSources(setOf("t0", "t1", "t2"))
        val subject = backend(sources, count = 3)
        subject.setRepeat(true)

        subject.play()
        repeat(6) {
            if (player!!.playbackState != Player.STATE_IDLE || player!!.playWhenReady) {
                TestPlayerRunHelper.run(player!!).untilPlayerError()
                idle()
            }
        }
        idle()

        assertEquals(Transport.Stopped, subject.state.value.transport)
        assertEquals(false, player!!.playWhenReady)
        assertEquals(setOf("t0", "t1", "t2"), sources.attempted.toSet())
    }

    @Test
    fun `an unplayable track prepared while stopped does not auto-skip or start playing`() {
        val sources = SelectiveFailSources(setOf("t0"))
        val subject = backend(sources, count = 2)
        idle()

        assertEquals(Transport.Stopped, subject.state.value.transport)
        assertEquals(0, subject.state.value.currentIndex)
    }
}
