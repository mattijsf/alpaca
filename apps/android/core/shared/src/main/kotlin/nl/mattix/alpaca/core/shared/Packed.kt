// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * A question for the native core, written in one piece: numbers with their low byte first, a
 * text as its length in bytes and its UTF-8. The core reads and writes the same
 * (`core/android/src/packed.rs`).
 */
internal class PackedWriter {
    private val out = ByteArrayOutputStream()
    private val number = ByteBuffer.allocate(Long.SIZE_BYTES).order(ByteOrder.LITTLE_ENDIAN)

    fun int(value: Int): PackedWriter {
        number.clear()
        number.putInt(value)
        out.write(number.array(), 0, Int.SIZE_BYTES)
        return this
    }

    fun long(value: Long): PackedWriter {
        number.clear()
        number.putLong(value)
        out.write(number.array(), 0, Long.SIZE_BYTES)
        return this
    }

    fun flag(value: Boolean): PackedWriter = int(if (value) 1 else 0)

    fun text(value: String): PackedWriter {
        val bytes = value.toByteArray(Charsets.UTF_8)
        int(bytes.size)
        out.write(bytes, 0, bytes.size)
        return this
    }

    fun bytes(): ByteArray = out.toByteArray()
}

/** An answer of the native core, read in the order it was written. */
internal class PackedReader(
    bytes: ByteArray,
) {
    private val from = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)

    fun int(): Int = from.getInt()

    fun long(): Long = from.getLong()

    fun flag(): Boolean = int() != 0

    fun text(): String {
        val bytes = ByteArray(int())
        from.get(bytes)
        return String(bytes, Charsets.UTF_8)
    }

    /** As many of what [one] reads as the count that comes first says. */
    fun <T> list(one: PackedReader.() -> T): List<T> = List(int()) { one() }
}
