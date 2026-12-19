// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.model.Transport
import nl.mattix.alpaca.core.playback.AudioTap
import nl.mattix.alpaca.skinplayer.WinampFiveUnits
import nl.mattix.alpaca.state.TrackRelease
import nl.mattix.alpaca.state.WinampState
import nl.mattix.walkit.Player
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * What a modern skin reads from the app's player and what its writes do: the place in the song,
 * the unit maps, the held writes that keep a slider from jumping back while the backend catches
 * up, the spectrum, the waveform and the wake.
 */
class WalPlayerTest {
    private val songs = List(3) { song(it) }
    private val state =
        WinampState().apply {
            playlist = songs
            currentIndex = 0
            transport = Transport.Playing
            volume = 78
        }
    private val controls = DeferredControls(state)
    private val posted = ArrayDeque<Runnable>()
    private val opened = ArrayList<Boolean>()
    private var tap: AudioTap? = null

    private val player =
        WalPlayer(
            controls = controls,
            state = state,
            tapOf = { tap },
            positionMs = { controls.reportedMs },
            openFile = { opened += it },
            post = { posted += it },
            clock = { controls.now },
        )

    /** Runs what the player posted to main, as the main thread would. */
    private fun drain() {
        while (posted.isNotEmpty()) posted.removeFirst().run()
    }

    /** Moves the clock on in 16 ms frames, reading the place each frame as the engine's tick does; the last place read. */
    private fun frames(ms: Int): Int {
        var place = player.positionMs
        repeat(ms / FRAME_MS) {
            controls.advance(FRAME_MS.toLong())
            place = player.positionMs
        }
        return place
    }

    @Test
    fun releaseTagsFollowTheExactTrackWhenAnAnswerArrivesLate() {
        val before = player.watched()
        state.playingRelease = checkNotNull(songs[0].uri) to TrackRelease("Live in Utrecht", 2007)
        assertNotEquals(before, player.watched())
        assertEquals("Live in Utrecht", player.tags["album"])
        assertEquals("2007", player.tags["year"])
        state.currentIndex = 1
        assertEquals(null, player.tags["album"])
        state.playingRelease = checkNotNull(songs[0].uri) to TrackRelease("Late reply")
        assertEquals(null, player.tags["album"])
        state.currentIndex = 0
        assertEquals("Late reply", player.tags["album"])
    }

    @Test
    fun ratingFollowsTheTrackAtTapEvenIfPlaybackAdvancesBeforeThePost() {
        val before = player.watched()
        player.setRating(4)
        state.currentIndex = 1
        drain()
        assertEquals(0, player.rating)
        state.currentIndex = 0
        assertEquals(4, player.rating)
        assertTrue(before != player.watched())
        assertEquals(80, state.ratings.rating(checkNotNull(songs[0].uri)))
        player.setRating(0)
        drain()
        assertEquals(0, player.rating)
    }

    // ---- reads ---------------------------------------------------------------------------------

    @Test
    fun `the transport reads as the skin's status`() {
        state.transport = Transport.Stopped
        assertEquals(Player.Status.STOPPED, player.status)
        state.transport = Transport.Playing
        assertEquals(Player.Status.PLAYING, player.status)
        state.transport = Transport.Paused
        assertEquals(Player.Status.PAUSED, player.status)
    }

    @Test
    fun `a station and a song of unknown length have no length`() {
        assertEquals(200_000, player.lengthMs)
        state.playlist = listOf(song(0).copy(isStream = true))
        assertEquals(0, player.lengthMs)
        state.playlist = listOf(song(0).copy(durationMs = 0))
        assertEquals(0, player.lengthMs)
    }

    @Test
    fun `the playlist's version holds while its entries do and moves when they change`() {
        val before = player.playlistVersion
        assertEquals(before, player.playlistVersion)
        assertSame(player.tracks, player.tracks)
        state.playlist = state.playlist + song(9)
        assertNotEquals(before, player.playlistVersion)
        assertEquals(player.playlistVersion, player.playlistVersion)
    }

    @Test
    fun `an index past the playlist reads safely`() {
        state.currentIndex = 7

        assertEquals("", player.title)
        assertEquals(0, player.lengthMs)
        assertEquals(0, player.positionMs)
        assertEquals(emptyMap<String, String>(), player.tags)
        assertEquals(2, player.trackIndex)
        assertEquals(3, player.tracks.size)

        state.playlist = emptyList()
        assertEquals(0, player.trackIndex)
        assertTrue(player.tracks.isEmpty())
    }

    @Test
    fun `expose exact Hz only when the tap agrees with the current stream`() {
        tap = SineTap(1_000.0)
        assertEquals("44100", player.tags["alpaca.sample_rate_hz"])
        assertEquals(44, player.sampleRateKhz)
        state.streamSampleRateKhz = 48
        assertTrue("alpaca.sample_rate_hz" !in player.tags)
        state.streamSampleRateKhz = 44
        state.transport = Transport.Stopped
        assertTrue("alpaca.sample_rate_hz" !in player.tags)
    }

    @Test
    fun `the title is the row's text and the tags hold its artist and title`() {
        assertEquals("Artist 0 - Song 0", player.title)
        assertEquals(mapOf("artist" to "Artist 0", "title" to "Song 0"), player.tags)
        assertEquals(128, player.bitrateKbps)
        assertEquals(44, player.sampleRateKhz)
        assertEquals("stereo when the backend does not say", 2, player.channels)
        state.streamChannels = 1
        assertEquals(1, player.channels)

        state.playlist = listOf(song(0).copy(isStream = true))
        state.connecting = true
        assertEquals("[Connecting] file:///music/0.mp3", player.title)
        assertEquals("[Connecting] file:///music/0.mp3", player.tracks[0].title)
    }

    @Test
    fun `the rows are the same list until the playlist changes`() {
        val rows = player.tracks
        assertEquals(listOf("Artist 0 - Song 0", "Artist 1 - Song 1", "Artist 2 - Song 2"), rows.map { it.title })
        assertEquals(200_000, rows[0].lengthMs)

        state.currentIndex = 1
        state.volume = 40
        assertSame(rows, player.tracks)
        assertEquals(1, player.trackIndex)

        state.playlist = songs.reversed()
        assertNotSame(rows, player.tracks)
        assertEquals("Artist 2 - Song 2", player.tracks[0].title)
    }

    @Test
    fun `the skin reads the ends and the center on Winamp 5's scale`() {
        state.volume = 100
        state.eqBands[0] = 0
        state.eqBands[9] = 63
        state.preamp = 32
        assertEquals(255, player.volume)
        assertEquals(0, player.eqBands[0])
        assertEquals(128, player.eqBands[5])
        assertEquals(255, player.eqBands[9])
        assertEquals(128, player.eqPreamp)
    }

    // ---- writes --------------------------------------------------------------------------------

    @Test
    fun `nothing reaches the player before main runs, and the order is kept`() {
        player.play()
        player.seekTo(30_000)
        player.next()
        player.playTrack(2)
        player.pause()
        player.stop()

        assertTrue(controls.calls.isEmpty())
        drain()
        assertEquals(
            listOf("play", "seekTo(${30_000 / 200_000f})", "next", "playTrack(2)", "pause", "stop"),
            controls.calls,
        )
    }

    @Test
    fun `ten volume writes become one with the last value`() {
        for (v in 101..110) player.volume = v

        assertEquals("one task on main", 1, posted.size)
        drain()

        // the player takes whole percents
        assertEquals(listOf("setVolume(${WinampFiveUnits.toPercent(110) / 100f})"), controls.calls)
    }

    @Test
    fun `a written volume reads as written while the state shows what it became`() {
        player.volume = 200
        assertEquals("before main runs", 200, player.volume)
        drain()
        assertEquals(200, player.volume)
        controls.apply()
        assertEquals(78, state.volume)
        assertEquals("after the state shows 78", 200, player.volume)
        controls.advance(5_000)
        assertEquals("five seconds later", 200, player.volume)

        // the volume keys
        state.volume = 50
        assertEquals("a change from elsewhere reads at once", WinampFiveUnits.fromPercent(50), player.volume)
    }

    @Test
    fun `a write the backend never answers gives way after a second`() {
        player.volume = 100
        drain()

        controls.advance(999)
        assertEquals(100, player.volume)
        controls.advance(1)
        assertEquals(WinampFiveUnits.fromPercent(78), player.volume)
    }

    @Test
    fun `volume up twice before main runs adds twenty`() {
        val start = player.volume

        // what the VOLUME_UP action does
        repeat(2) { player.volume = (player.volume + 10).coerceAtMost(255) }

        assertEquals(start + 20, player.volume)
        drain()
        assertEquals(listOf("setVolume(${WinampFiveUnits.toPercent(start + 20) / 100f})"), controls.calls)
        controls.apply()
        assertEquals(start + 20, player.volume)
    }

    @Test
    fun `values the state passes through on the way stay held`() {
        // a drag: each write reaches main and the backend before the next, and the state lags one behind
        player.volume = 100
        drain()
        player.volume = 120
        controls.apply()
        assertEquals("the first write arrives while the second is held", 120, player.volume)
        drain()
        controls.apply()
        assertEquals(120, player.volume)
    }

    @Test
    fun `a write back to the state's value holds while an earlier write is still on its way`() {
        player.volume = 100
        drain()
        // the backend has the first write and has not answered; 199 is what the state shows, 78
        player.volume = 199
        assertEquals(199, player.volume)

        controls.apply()
        assertEquals("the first write's answer", WinampFiveUnits.toPercent(100), state.volume)
        assertEquals(199, player.volume)

        drain()
        controls.apply()
        assertEquals(78, state.volume)
        assertEquals(199, player.volume)
        controls.advance(5_000)
        assertEquals(199, player.volume)
    }

    @Test
    fun `on the phone's volume steps a drag reads as written, and a key press after it at once`() {
        for (steps in listOf(15, 25)) {
            controls.volumeSteps = steps
            var step = (76 * steps / 100f).roundToInt()
            state.volume = (step * 100f / steps).roundToInt()

            // each write reaches the backend before the next, and the state lags one behind
            for (v in listOf(196, 200, 202, 230, 150)) {
                player.volume = v
                controls.apply()
                assertEquals("$steps steps, while $v is set", v, player.volume)
                drain()
            }
            controls.apply()
            step = (150 * steps / 255f).roundToInt()
            assertEquals((step * 100f / steps).roundToInt(), state.volume)
            assertEquals("$steps steps, landed on its step", 150, player.volume)
            controls.advance(5_000)
            assertEquals("$steps steps, five seconds later", 150, player.volume)

            // the volume keys, one step down
            state.volume = ((step - 1) * 100f / steps).roundToInt()
            assertEquals("$steps steps, a key press", WinampFiveUnits.fromPercent(state.volume), player.volume)
            controls.advance(5_000)
        }
    }

    @Test
    fun `on the phone's volume steps a write that keeps the step it was on reads as written for good`() {
        controls.volumeSteps = 25
        state.volume = 76
        player.volume = 196
        drain()
        controls.apply()
        assertEquals("the phone stays on its step", 76, state.volume)

        controls.advance(999)
        assertEquals(196, player.volume)
        controls.advance(1)
        assertEquals(196, player.volume)
        controls.advance(5_000)
        assertEquals(196, player.volume)

        // the volume keys, one step up
        state.volume = 80
        assertEquals(WinampFiveUnits.fromPercent(80), player.volume)
    }

    @Test
    fun `shuffle on, off and on before main runs ends on`() {
        player.shuffle = true
        player.shuffle = false
        player.shuffle = true
        assertTrue(player.shuffle)

        drain()
        controls.apply()

        assertEquals(listOf("shuffle(true)"), controls.calls)
        assertTrue(state.shuffle)
        assertTrue(player.shuffle)
    }

    @Test
    fun `a switch already as asked is not pressed`() {
        state.repeat = true
        player.repeat = true
        player.eqEnabled = state.eqOn

        drain()

        assertTrue(controls.calls.isEmpty())
    }

    @Test
    fun `immediate EQ positions stay at the finger while the DSP receives its discrete steps`() {
        player.setEqBand(1, 81)
        player.eqPreamp = 61
        assertEquals(81, player.eqBands[1])
        assertEquals(61, player.eqPreamp)
        drain()
        controls.apply()
        assertEquals(20, state.eqBands[1])
        assertEquals(15, state.preamp)
    }

    @Test
    fun `equalizer writes reach the player on its scale`() {
        player.setEqBand(2, 255)
        player.setEqBand(2, 0)
        player.eqPreamp = 128
        player.setEqBand(12, 40)

        assertEquals(0, player.eqBands[2])
        drain()
        assertEquals(listOf("setBand(2, 0)", "setPreamp(32)"), controls.calls)
    }

    @Test
    fun `a seek holds its place until the backend is within a second of it`() {
        frames(10_000)
        player.seekTo(100_000)
        assertEquals(100_000, player.positionMs)

        drain()
        assertEquals("the backend is still where the song was", 100_000, frames(192))

        controls.apply()
        assertTrue("landed: ${player.positionMs}", player.positionMs in 100_000..100_001)
        val place = frames(496)
        assertTrue("and plays on from there: $place", place in 100_496 - 20..100_496)
    }

    @Test
    fun `a seek back by less than a second holds its place until the backend gets there`() {
        frames(10_000)
        player.seekTo(9_500)
        drain()
        assertEquals("the backend is still where the song was", 9_500, frames(192))

        controls.apply()
        var last = player.positionMs
        repeat(31) {
            controls.advance(FRAME_MS.toLong())
            val now = player.positionMs
            assertTrue("on from the seek, never back: $last then $now", now - last in 0..32)
            last = now
        }
        assertTrue("and plays on from there: $last", last in 9_996 - 20..9_996)
    }

    @Test
    fun `a seek that lands a little short while paused does not step back`() {
        frames(10_000)
        state.transport = Transport.Paused
        player.seekTo(100_000)
        drain()

        controls.place(99_990)

        assertEquals(100_000, frames(320))
    }

    @Test
    fun `a seek the backend does not answer gives way after a second`() {
        frames(10_000)
        player.seekTo(100_000)
        drain()

        val place = frames(1_008)

        assertTrue("back on the song's place: $place", place in 11_008 - 20..11_008)
    }

    @Test
    fun `a backend that lands elsewhere is followed at once`() {
        frames(10_000)
        player.seekTo(100_000)
        drain()

        controls.place(60_000)

        assertEquals(60_000, player.positionMs)
    }

    @Test
    fun `a seek that reaches main after the song changed is dropped`() {
        frames(1_000)
        player.seekTo(100_000)
        state.currentIndex = 1

        drain()

        assertTrue(controls.calls.isEmpty())
    }

    @Test
    fun `a station, a song of unknown length and a stopped player do not seek`() {
        state.playlist = listOf(song(0).copy(isStream = true))
        player.seekTo(5_000)
        state.playlist = listOf(song(0).copy(durationMs = 0))
        player.seekTo(5_000)
        state.playlist = songs
        state.transport = Transport.Stopped
        player.seekTo(5_000)

        drain()

        assertTrue(controls.calls.isEmpty())
        assertEquals(0, player.positionMs)
    }

    @Test
    fun `a row that moved before main runs is the row that plays`() {
        player.tracks
        player.playTrack(1)
        state.playlist = listOf(songs[0], songs[2], songs[1])

        drain()

        assertEquals(listOf("playTrack(2)"), controls.calls)
    }

    @Test
    fun `a song queued twice plays the copy picked`() {
        state.playlist = listOf(songs[0], songs[1], songs[0])
        player.tracks
        player.playTrack(2)

        drain()

        assertEquals(listOf("playTrack(2)"), controls.calls)
    }

    @Test
    fun `when a song queued twice moved before main runs, the copy nearest the pick plays`() {
        state.playlist = listOf(songs[0], songs[1], songs[2], songs[0])
        player.tracks
        player.playTrack(3)
        state.playlist = listOf(songs[0], songs[1], songs[0])

        drain()

        assertEquals(listOf("playTrack(2)"), controls.calls)
    }

    @Test
    fun `play on an empty playlist opens the file picker, and eject always does`() {
        state.playlist = emptyList()
        player.play()
        player.eject()

        drain()

        assertEquals(listOf(true, false), opened)
        assertTrue(controls.calls.isEmpty())
    }

    // ---- the spectrum ----------------------------------------------------------------------------

    @Test
    fun `the spectrum has 75 levels from 0 to 1`() {
        tap = SineTap(1_000.0)

        val levels = player.spectrum()

        assertEquals(75, levels.size)
        assertTrue(levels.all { it in 0f..1f })
        assertEquals("a loud tone fills its band", 1f, levels.max())
        assertTrue("and leaves the far ones", levels[0] < 1f && levels[74] < 1f)
    }

    @Test
    fun `within 16 ms the spectrum is the same array and the tap is not read`() {
        val sine = SineTap(1_000.0)
        tap = sine
        val first = player.spectrum()
        val reads = sine.reads

        controls.advance(10)
        assertSame(first, player.spectrum())
        player.vu()
        assertEquals(reads, sine.reads)

        controls.advance(6)
        player.spectrum()
        assertEquals(reads + 1, sine.reads)
    }

    @Test
    fun `the tap is read with the time that went by`() {
        val moving = MovingTap()
        tap = moving
        player.spectrum()

        controls.advance(40)
        player.spectrum()

        val ends = moving.ends
        assertEquals("40 ms of audio on", 44_100L * 40 / 1000, ends[1] - ends[0])
    }

    @Test
    fun `nothing playing or no tap gives an empty spectrum and a still meter`() {
        player.spectrum()
        assertEquals("no tap", 0, player.spectrum().size)
        assertEquals(0 to 0, player.vu())

        tap = SineTap(1_000.0)
        assertEquals("a tap that comes later is taken", 75, player.spectrum().size)

        state.transport = Transport.Stopped
        assertEquals(0, player.spectrum().size)
        assertEquals(0 to 0, player.vu())
        state.transport = Transport.Paused
        assertEquals(0, player.spectrum().size)
    }

    @Test
    fun `the skin's visualizers rest while the visualizer shows, and the song plays on`() {
        tap = SineTap(1_000.0)
        assertEquals(1f, player.spectrum().max())

        state.milkdropOn = true
        controls.advance(FRAME_MS.toLong())
        val levels = player.spectrum()
        assertEquals(75, levels.size)
        assertTrue("its window: flat, as Winamp's analyzer", levels.all { it == 0f })
        val wave = player.waveform()
        assertEquals(576, wave.size)
        assertTrue(wave.all { it == 0f })
        assertEquals(Player.Status.PLAYING, player.status)

        state.milkdropOn = false
        state.visInSkin = true
        assertTrue("in the skin too", player.spectrum().all { it == 0f })

        state.visInSkin = false
        controls.advance(FRAME_MS.toLong())
        assertEquals("gone again: the tone shows", 1f, player.spectrum().max())
    }

    @Test
    fun `the meter is the window's peak, the same on both sides`() {
        tap = SineTap(1_000.0, amplitude = 0.5)
        val (left, right) = player.vu()
        assertEquals(left, right)
        assertTrue("half scale: $left", left in 125..128)
    }

    @Test
    fun `silence leaves the meter at zero`() {
        tap = SineTap(1_000.0, amplitude = 0.0)
        assertEquals(0 to 0, player.vu())
        assertTrue(player.spectrum().all { it == 0f })
    }

    @Test
    fun `samples that are not numbers read as silence`() {
        tap = NotANumberTap()

        assertTrue(player.spectrum().all { it == 0f })
        assertEquals(0 to 0, player.vu())
        assertEquals(List(576) { 0f }, player.waveform().toList())
    }

    // ---- the waveform ----------------------------------------------------------------------------

    @Test
    fun `the waveform is the newest 576 samples of the window heard`() {
        tap = RampTap()

        val wave = player.waveform()

        assertEquals(576, wave.size)
        // the window read is 1024 samples long, so the waveform starts at its sample 448
        for (i in wave.indices) assertEquals("sample $i", RampTap.sample(448 + i), wave[i], 0f)
    }

    @Test
    fun `the waveform is read with the spectrum, once in 16 ms`() {
        val sine = SineTap(1_000.0)
        tap = sine
        val first = player.waveform()
        player.spectrum()
        player.vu()
        assertEquals(1, sine.reads)

        controls.advance(10)
        assertSame(first, player.waveform())
        assertEquals(1, sine.reads)

        controls.advance(6)
        player.waveform()
        assertEquals(2, sine.reads)
    }

    @Test
    fun `nothing playing or no tap gives an empty waveform`() {
        assertEquals("no tap", 0, player.waveform().size)

        tap = SineTap(1_000.0)
        assertEquals("a tap that comes later is taken", 576, player.waveform().size)

        state.transport = Transport.Paused
        assertEquals(0, player.waveform().size)
        state.transport = Transport.Stopped
        assertEquals(0, player.waveform().size)
    }

    @Test
    fun `a sample past full scale is clipped to it`() {
        tap = SineTap(1_000.0, amplitude = 1.5)

        val wave = player.waveform()

        assertEquals(1f, wave.max())
        assertEquals(-1f, wave.min())
    }

    @Test
    fun `while the tap has nothing to give the waveform is silence`() {
        val ramp = RampTap()
        tap = ramp
        assertTrue(player.waveform().any { it != 0f })

        ramp.empty = true
        controls.advance(16)
        val wave = player.waveform()

        assertEquals(576, wave.size)
        assertTrue(wave.all { it == 0f })
    }

    // ---- the wake --------------------------------------------------------------------------------

    @Test
    fun `what the skin watches changes with the volume, the track and the equalizer only`() {
        val before = player.watched()
        state.pressedWidget = "main.play"
        state.marqueeStep = 4
        assertEquals("a field no getter reads", before, player.watched())

        state.volume = 50
        assertNotEquals(before, player.watched())
        state.volume = 78
        assertEquals(before, player.watched())

        state.currentIndex = 1
        assertNotEquals(before, player.watched())
        state.currentIndex = 0

        state.eqBands[3] = 40
        assertNotEquals(before, player.watched())
    }

    /** A steady tone, already well written. */
    private class SineTap(
        private val freqHz: Double,
        private val amplitude: Double = 0.8,
    ) : AudioTap {
        override val sampleRateHz = RATE
        override val writtenSamples = 10_000_000L
        var reads = 0

        override fun readAt(
            endSample: Long,
            out: FloatArray,
        ): Boolean {
            reads++
            for (i in out.indices) out[i] = (amplitude * sin(2.0 * PI * freqHz * i / RATE)).toFloat()
            return true
        }
    }

    /** A tap whose write head moves with the test's clock, recording where each read ended. */
    private inner class MovingTap : AudioTap {
        override val sampleRateHz = RATE
        override val writtenSamples: Long get() = 1_000_000L + controls.now * RATE / 1000
        val ends = ArrayList<Long>()

        override fun readAt(
            endSample: Long,
            out: FloatArray,
        ): Boolean {
            ends += endSample
            out.fill(0.1f)
            return true
        }
    }

    /** A tap whose every window holds the same ramp, [sample] at each place; [empty] makes it give nothing. */
    private class RampTap : AudioTap {
        override val sampleRateHz = RATE
        override val writtenSamples = 10_000_000L
        var empty = false

        override fun readAt(
            endSample: Long,
            out: FloatArray,
        ): Boolean {
            if (empty) return false
            for (i in out.indices) out[i] = sample(i)
            return true
        }

        companion object {
            fun sample(i: Int) = (i % 100 - 50) / 100f
        }
    }

    /** A tap whose samples are all not a number. */
    private class NotANumberTap : AudioTap {
        override val sampleRateHz = RATE
        override val writtenSamples = 10_000_000L

        override fun readAt(
            endSample: Long,
            out: FloatArray,
        ): Boolean {
            out.fill(Float.NaN)
            return true
        }
    }

    private companion object {
        const val RATE = 44_100
        const val FRAME_MS = 16

        fun song(n: Int) =
            Track(
                id = "song-$n",
                artist = "Artist $n",
                title = "Song $n",
                durationMs = 200_000,
                bitrateKbps = 128,
                sampleRateKhz = 44,
                uri = "file:///music/$n.mp3",
            )
    }
}
