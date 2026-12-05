// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.window

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.text.InputType
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import nl.mattix.alpaca.core.shared.LibraryScreen
import nl.mattix.alpaca.core.shared.ScreenRequest

/**
 * Shows a [LibraryScreen]: steps it on every draw and shows its pixels, hands it the
 * touches and the keyboard's text, and reads the covers it wants ([PhoneCovers]).
 *
 * The screen is laid out clear of the system bars and the keyboard, as [inset] tells them, where
 * they lie over the view; what lies under them is filled with the color of the screen's top row
 * and of its bottom row. What the screen asks of
 * the app goes to [answer]. Every call to the screen is on the main thread.
 */
@SuppressLint("ViewConstructor") // made from code only, with the screen it shows
class CoreLibraryView(
    context: Context,
    private val screen: LibraryScreen,
    private val answer: (ScreenRequest) -> Unit,
) : View(context) {
    private var bitmap: Bitmap? = null
    private var pixels = IntArray(0)

    /** What the system bars and the keyboard take of the window, as it was last told. */
    private val bars = Rect()

    /** Extra bottom scroll padding (in pixels) when content extends behind the gesture bar. */
    private var bottomPad = 0

    /** What they take of this view: none where a parent keeps the view clear of them. */
    private val insets = Rect()
    private val fill = Paint()

    /** Reads the covers the screen wants; what it read is handed over on the main thread. */
    private val covers =
        PhoneCovers(
            context,
            done = { wanted, picture ->
                val (w, h) = (picture?.width ?: 0) to (picture?.height ?: 0)
                val pixels = picture?.let { IntArray(w * h).also { into -> it.getPixels(into, 0, w, 0, 0, w, h) } }
                post { if (isAttachedToWindow) screen.cover(wanted, pixels, w, h).also { invalidate() } }
            },
            letGo = { wanted -> post { if (isAttachedToWindow) screen.coverLetGo(wanted) } },
        )

    /** The text the keyboard is composing, sent to the screen already; replaced as it changes. */
    private var composing = ""

    /** Whether the soft keyboard is currently open over this view. */
    private var imeOpen = false

    /** Location (URI) of the currently playing track last sent to the screen. */
    private var playingUri: String? = null

    /** Whether playback was actively running (animating the playing indicator). */
    private var playingActive = false

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    /** The system bars and the keyboard take [left], [top], [right] and [bottom] pixels of the window. */
    fun inset(
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
        bottomScrollPad: Int = 0,
    ) {
        val next = Rect(left, top, right, bottom)
        if (next == bars && bottomPad == bottomScrollPad) return
        bars.set(next)
        bottomPad = bottomScrollPad
        resize()
    }

    /** Tracks whether the soft keyboard is open so the search caret only blinks while accepting input. */
    fun keyboardOpen(open: Boolean) {
        if (imeOpen == open) return
        imeOpen = open
        screen.keyboard(open)
        invalidate()
    }

    /** Highlights the currently playing track and animates its indicator while actively playing. */
    fun playing(
        location: String?,
        active: Boolean,
    ) {
        if (playingUri == location && playingActive == active) return
        playingUri = location
        playingActive = active
        screen.playing(location, active)
        invalidate()
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (!hasWindowFocus) {
            screen.keyboard(false)
            invalidate()
        }
    }

    override fun onLayout(
        changed: Boolean,
        left: Int,
        top: Int,
        right: Int,
        bottom: Int,
    ) {
        super.onLayout(changed, left, top, right, bottom)
        if (changed) resize()
    }

    override fun onSizeChanged(
        w: Int,
        h: Int,
        oldw: Int,
        oldh: Int,
    ) = resize()

    private fun resize() {
        // the part of the bars over this view, by where it is in the window
        val at = IntArray(2).also(::getLocationInWindow)
        val (windowW, windowH) = rootView.width to rootView.height
        insets.set(
            (bars.left - at[0]).coerceAtLeast(0),
            (bars.top - at[1]).coerceAtLeast(0),
            (at[0] + width - (windowW - bars.right)).coerceAtLeast(0),
            (at[1] + height - (windowH - bars.bottom)).coerceAtLeast(0),
        )
        val w = (width - insets.left - insets.right).coerceAtLeast(0)
        val h = (height - insets.top - insets.bottom).coerceAtLeast(0)
        if (w > 0 && h > 0) screen.size(w, h, resources.displayMetrics.density, bottomPad)
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val flags = screen.step()
        if (flags and LibraryScreen.DREW != 0) take(whole = flags and LibraryScreen.WHOLE != 0)
        val shown = bitmap
        if (shown != null) {
            // the bars over the screen's edges, and the pixel or two the screen's whole units
            // leave, in the colors of its first and last rows
            canvas.drawColor(shown.getPixel(0, 0))
            fill.color = shown.getPixel(0, shown.height - 1)
            canvas.drawRect(0f, (insets.top + shown.height).toFloat(), width.toFloat(), height.toFloat(), fill)
            canvas.drawBitmap(shown, insets.left.toFloat(), insets.top.toFloat(), null)
        }
        screen.taken().forEach(::asked)
        covers.want(screen.coversWanted())
        if (flags and LibraryScreen.MOVING != 0) {
            postInvalidateOnAnimation()
        } else if (flags and LibraryScreen.BUSY != 0) {
            postInvalidateDelayed(BUSY_MS)
        } else if (flags and LibraryScreen.BLINKING != 0) {
            postInvalidateDelayed(BLINK_MS)
        }
    }

    /** Copies what the screen drew into the bitmap: the part it changed, or [whole]. */
    private fun take(whole: Boolean) {
        val frame = screen.frame()
        val (w, h) = frame[0] to frame[1]
        val (partLeft, partTop) = frame[2] to frame[3]
        val (partW, partH) = frame[4] to frame[5]
        if (w <= 0 || h <= 0) return
        var all = whole
        if (bitmap?.width != w || bitmap?.height != h) {
            bitmap?.recycle()
            bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            pixels = IntArray(w * h)
            all = true
        }
        val into = bitmap ?: return
        screen.pixels(pixels, all)
        if (all) {
            into.setPixels(pixels, 0, w, 0, 0, w, h)
        } else if (partW > 0 && partH > 0) {
            into.setPixels(pixels, partTop * w + partLeft, w, partLeft, partTop, partW, partH)
        }
    }

    private fun asked(request: ScreenRequest) {
        when (request) {
            ScreenRequest.Keyboard -> {
                requestFocus()
                keyboard()?.showSoftInput(this, 0)
            }

            ScreenRequest.Close -> {
                keyboard()?.hideSoftInputFromWindow(windowToken, 0)
                answer(request)
            }

            else -> {
                answer(request)
            }
        }
    }

    @SuppressLint("ClickableViewAccessibility") // a tap is the screen's to read, not a click
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val (x, y) = event.x - insets.left to event.y - insets.top
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> screen.down(x, y)
            MotionEvent.ACTION_MOVE -> screen.move(x, y)
            MotionEvent.ACTION_UP -> screen.up(x, y)
            MotionEvent.ACTION_CANCEL -> screen.cancel()
            else -> return false
        }
        invalidate()
        return true
    }

    /** Back goes a list back, and closes the library from the first. */
    fun back() {
        screen.key("back")
        invalidate()
    }

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT
        outAttrs.imeOptions =
            EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        composing = ""
        return Typing()
    }

    /**
     * The keyboard's text as the screen's field takes it: composed text is typed as it grows
     * and taken back as it changes, so the search follows every letter.
     */
    private inner class Typing : BaseInputConnection(this, false) {
        override fun setComposingText(
            text: CharSequence,
            newCursorPosition: Int,
        ): Boolean {
            compose(text.toString())
            return true
        }

        override fun finishComposingText(): Boolean {
            composing = ""
            return true
        }

        override fun commitText(
            text: CharSequence,
            newCursorPosition: Int,
        ): Boolean {
            compose(text.toString())
            composing = ""
            return true
        }

        override fun deleteSurroundingText(
            beforeLength: Int,
            afterLength: Int,
        ): Boolean {
            repeat(beforeLength) { screen.key("delete") }
            invalidate()
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (event.action != KeyEvent.ACTION_DOWN) return true
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> screen.key("delete")
                KeyEvent.KEYCODE_ENTER -> done()
                else -> event.unicodeChar.takeIf { it > 0 }?.let { screen.text(String(Character.toChars(it))) }
            }
            invalidate()
            return true
        }

        override fun performEditorAction(editorAction: Int): Boolean {
            done()
            return true
        }

        /** Replaces what was composed with [text]: only where they differ is typed again. */
        private fun compose(text: String) {
            val same = composing.commonPrefixWith(text).length
            val gone = composing.substring(same)
            repeat(gone.codePointCount(0, gone.length)) { screen.key("delete") }
            if (text.length > same) screen.text(text.substring(same))
            composing = text
            invalidate()
        }

        /** The search is typed: the keyboard goes, the results stay. */
        private fun done() {
            composing = ""
            screen.keyboard(false)
            keyboard()?.hideSoftInputFromWindow(windowToken, 0)
            invalidate()
        }
    }

    private fun keyboard() = context.getSystemService(InputMethodManager::class.java)

    /** The view is done with: covers are read no more. */
    fun release() = covers.close()

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        bitmap?.recycle()
        bitmap = null
    }

    private companion object {
        /** How soon a busy screen is stepped again. */
        const val BUSY_MS = 50L

        /** How often a blinking search caret is checked for its next toggle. */
        const val BLINK_MS = 100L
    }
}
