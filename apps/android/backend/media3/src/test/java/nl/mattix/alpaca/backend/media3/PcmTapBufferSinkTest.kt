// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.backend.media3

import androidx.media3.common.C
import nl.mattix.alpaca.core.playback.PcmRingBuffer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

class PcmTapBufferSinkTest {
    @Test
    fun `16-bit stereo downmixes to mono floats`() {
        val ring = PcmRingBuffer(capacity = 16)
        val sink = PcmTapBufferSink(ring)
        sink.flush(44100, 2, C.ENCODING_PCM_16BIT)

        // two frames: (L=16384, R=0) and (L=-32768, R=-32768)
        val buffer =
            ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).apply {
                putShort(16384)
                putShort(0)
                putShort(Short.MIN_VALUE)
                putShort(Short.MIN_VALUE)
                flip()
            }
        sink.handleBuffer(buffer)

        val out = FloatArray(2)
        assertTrue(ring.readLatest(out))
        assertArrayEquals(floatArrayOf(0.25f, -1f), out, 0.001f)
        assertEquals(44100, ring.sampleRateHz)
        assertTrue(ring.readSideAt(2, out))
        assertArrayEquals(floatArrayOf(-0.25f, 0f), out, 0.001f)
    }

    @Test
    fun oppositeChannelsRemainVisibleEvenWhenTheirMonoMixCancels() {
        val ring = PcmRingBuffer(capacity = 16)
        val sink = PcmTapBufferSink(ring)
        sink.flush(48000, 2, C.ENCODING_PCM_FLOAT)
        val bytes =
            ByteBuffer
                .allocate(8)
                .order(ByteOrder.LITTLE_ENDIAN)
                .putFloat(0.75f)
                .putFloat(-0.75f)
        bytes.flip()
        sink.handleBuffer(bytes)
        val out = FloatArray(1)
        assertTrue(ring.readLatest(out))
        assertEquals(0f, out[0], 0f)
        assertTrue(ring.readSideAt(1, out))
        assertEquals(-0.75f, out[0], 0f)
        sink.flush(48000, 1, C.ENCODING_PCM_FLOAT)
        sink.handleBuffer(bytes)
        assertTrue(!ring.readSideAt(3, out))
    }

    @Test
    fun `unsupported encodings are ignored instead of corrupting the ring`() {
        val ring = PcmRingBuffer(capacity = 16)
        val sink = PcmTapBufferSink(ring)
        sink.flush(44100, 2, C.ENCODING_PCM_24BIT)
        sink.handleBuffer(ByteBuffer.allocate(12))
        assertTrue(!ring.readLatest(FloatArray(1)))
    }
}
