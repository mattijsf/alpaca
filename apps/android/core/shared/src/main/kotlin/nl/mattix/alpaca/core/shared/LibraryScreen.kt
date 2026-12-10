// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import java.io.Closeable
import java.io.File

/** A track the library screen asks to play: [location] plays it, as the index has it. */
data class ScreenTrack(
    val location: String,
    val title: String,
    val artist: String,
    val lengthMs: Int,
)

/**
 * A cover the library screen wants read: of the phone's track at [location], as a square of
 * [side] pixels. The rest says which of the screen's covers it is, to hand it back with.
 */
data class CoverWanted(
    val which: Int,
    val album: Long,
    val generation: Long,
    val side: Int,
    val location: String,
)

/** What the library screen asks of the view that shows it. */
sealed interface ScreenRequest {
    /** To close the screen. */
    data object Close : ScreenRequest

    /** To show the keyboard: its field was tapped. */
    data object Keyboard : ScreenRequest

    /** To play [tracks] in place of the playlist, from the one at [from], or from the start for null. */
    data class Play(
        val tracks: List<ScreenTrack>,
        val from: Int?,
    ) : ScreenRequest

    /** To add [tracks] after what the playlist has. */
    data class Enqueue(
        val tracks: List<ScreenTrack>,
    ) : ScreenRequest
}

/**
 * The Media Library's window as Alpaca's desktop apps draw it, laid out for a phone
 * (`core/android/src/screen.rs`): the view gives it its size, its touches and its keys, asks it
 * to step each frame and shows its pixels.
 *
 * Every call blocks briefly and comes from the thread that draws. After [close] a call throws
 * [IllegalStateException].
 */
class LibraryScreen private constructor(
    private var handle: Long,
) : Closeable {
    /** The view is [width] by [height] pixels, [density] pixels a unit, with [bottomInset] scroll padding. */
    fun size(
        width: Int,
        height: Int,
        density: Float,
        bottomInset: Int = 0,
    ) = ScreenNative.screenSize(open(), width, height, density, bottomInset)

    /** A finger went down at [x], [y] in pixels. */
    fun down(
        x: Float,
        y: Float,
    ) = ScreenNative.screenTouch(open(), DOWN, x, y)

    /** The finger moved to [x], [y]. */
    fun move(
        x: Float,
        y: Float,
    ) = ScreenNative.screenTouch(open(), MOVE, x, y)

    /** The finger came up at [x], [y]. */
    fun up(
        x: Float,
        y: Float,
    ) = ScreenNative.screenTouch(open(), UP, x, y)

    /** The finger is let go of with nothing done, as when the system took the gesture. */
    fun cancel() = ScreenNative.screenTouch(open(), CANCEL, 0f, 0f)

    /** A key by its name: `back`, `delete`, `return`. */
    fun key(name: String) = ScreenNative.screenKey(open(), name)

    /** Text typed on the keyboard. */
    fun text(typed: String) = ScreenNative.screenText(open(), typed)

    /** Tells the screen whether the keyboard is currently accepting input for the search field. */
    fun keyboard(open: Boolean) = ScreenNative.screenKeyboard(open(), open)

    /** Attaches live built-in [sources] and the ids of those currently [signedOut]. */
    fun sources(
        sources: List<BuiltinSource>,
        signedOut: List<String>,
    ) {
        val handles = LongArray(sources.size) { sources[it].nativeHandle() }
        val writer = PackedWriter().int(signedOut.size)
        for (id in signedOut) writer.text(id)
        ScreenNative.screenSources(open(), handles, writer.bytes())
    }

    /** Tells the screen the location (URI) of the currently playing track and whether playback is active. */
    fun playing(
        location: String?,
        active: Boolean,
    ) = ScreenNative.screenPlaying(open(), location, active)

    /**
     * Follows the index and draws where something changed; the flags [DREW], [WHOLE], [BUSY]
     * and [MOVING] say what came of it.
     */
    fun step(): Int = ScreenNative.screenStep(open())

    /** The pixels' width and height, and the part the last drawing changed: left, top, width, height. */
    fun frame(): IntArray = ScreenNative.screenFrame(open())

    /** Copies the pixels into [into], `0xAARRGGBB` row after row: those the last drawing changed, or with [whole] all. */
    fun pixels(
        into: IntArray,
        whole: Boolean,
    ) = ScreenNative.screenPixels(open(), into, whole)

    /** What the screen asked of the view since it was last asked, in order. */
    fun taken(): List<ScreenRequest> {
        val answer = PackedReader(ScreenNative.screenTaken(open()))
        return answer.list {
            val kind = int()
            val from = long()
            val tracks = list { ScreenTrack(text(), text(), text(), int()) }
            when (kind) {
                CLOSE -> ScreenRequest.Close
                KEYBOARD -> ScreenRequest.Keyboard
                PLAY -> ScreenRequest.Play(tracks, from.takeIf { it >= 0 }?.toInt())
                else -> ScreenRequest.Enqueue(tracks)
            }
        }
    }

    /** The covers the screen wants read since it was last asked; each is wanted once. */
    fun coversWanted(): List<CoverWanted> =
        PackedReader(CoverNative.screenCovers(open())).list {
            CoverWanted(which = int(), album = long(), generation = long(), side = int(), location = text())
        }

    /**
     * What was read for [wanted]: a picture of [width] by [height] [pixels], `0xAARRGGBB` row
     * after row, or null pixels for none.
     */
    fun cover(
        wanted: CoverWanted,
        pixels: IntArray?,
        width: Int,
        height: Int,
    ) {
        val found = if (pixels != null) FOUND else NONE
        CoverNative.screenCover(open(), wanted.which, wanted.album, wanted.generation, wanted.side, found, width, height, pixels)
    }

    /** [wanted] was let go unread: the screen asks for it again while it is in sight. */
    fun coverLetGo(wanted: CoverWanted) =
        CoverNative.screenCover(open(), wanted.which, wanted.album, wanted.generation, wanted.side, LET_GO, 0, 0, null)

    /** Lets go of the screen. */
    override fun close() {
        if (handle != 0L) ScreenNative.screenClose(handle)
        handle = 0
    }

    private fun open(): Long {
        check(handle != 0L) { "the screen is closed" }
        return handle
    }

    companion object {
        /** [step] drew. */
        const val DREW = 1

        /** The pixels are new or of another size: the view takes them whole. */
        const val WHOLE = 2

        /** A source is being asked, or a request waits to be taken: step again soon. */
        const val BUSY = 4

        /** A list a finger threw still moves: step again at the next frame. */
        const val MOVING = 8

        /** The search field caret is blinking: step again on a light cadence. */
        const val BLINKING = 16

        private const val DOWN = 0
        private const val MOVE = 1
        private const val UP = 2
        private const val CANCEL = 3

        private const val NONE = 0
        private const val FOUND = 1
        private const val LET_GO = 2

        private const val CLOSE = 1
        private const val KEYBOARD = 2
        private const val PLAY = 3

        /** The library's window over the index in [file], in the dark colors or the light. */
        fun open(
            file: File,
            dark: Boolean,
        ): LibraryScreen = LibraryScreen(ScreenNative.screenOpen(file.path, dark))
    }
}
