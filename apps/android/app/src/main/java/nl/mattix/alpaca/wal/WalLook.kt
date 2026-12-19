// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.wal

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.IntState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.sync.Mutex
import nl.mattix.walkit.AlbumArt
import nl.mattix.walkit.ClassicSwitches
import nl.mattix.walkit.Player
import nl.mattix.walkit.Rect
import nl.mattix.walkit.RowMarks
import nl.mattix.walkit.SkinFiles
import nl.mattix.walkit.SkinMenu
import nl.mattix.walkit.SkinOptions
import nl.mattix.walkit.SkinRuntime
import nl.mattix.walkit.TouchControl
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A worn modern skin, as the player screen sees it ([WalSurface]): its engine, its files and the
 * player its controls drive. SkinOps keeps one for the modern skin on screen, and one parked under
 * a music source's classic skin.
 *
 * Making one is cheap: nothing is read and no thread starts until the first [fit] from a player
 * surface, or [startAndAwait] for an import. The engine thread is named after [id]. Before the skin
 * loads it is readied as [WalPrepare] readies it, with what it kept last time ([WalSettings]); once
 * loaded it puts back the color theme it wore. The box of the first fit reaches it before its first
 * frame (see [WalEngine.fit]), and so does [awake] when it was set before. Each call the listener
 * makes on the skin sets [lastInputAt].
 *
 * What it keeps between runs is saved [SAVE_DELAY_MS] after a change, when [save] or [park] asks,
 * and when it is let go with a save. Where the listener moved its stack is kept as it is moved.
 *
 * A start that fails after a fit, and a skin that stops working, are told to [onFailed] on the main
 * thread.
 */
@Suppress("TooManyFunctions", "LongParameterList") // WalSurface's calls; what the app tells the skin, apart
internal class WalLook(
    /** The skin's id in the library. */
    val id: String,
    /** The skin's file. */
    val file: File,
    /** The name the listener knows the skin by, which its scripts read; empty takes the name its skininfo gives. */
    private val name: String,
    /** The library's other modern skins it may read from, as [WalFiles.open] takes them. */
    private val siblings: Map<String, File>,
    private val cacheDir: File,
    /** Where it keeps its settings between runs; null keeps nothing. */
    private val settings: WalSettings?,
    /** The player its controls drive. */
    private val player: Player,
    /** Whether a window the app shows in place of the skin's is open; see [WalHost]. */
    private val windowOpen: (kind: String) -> Boolean? = WalPrepare.windowOpen(),
    /** How the listener asked a classic playlist to look; see [WalFitting]. */
    private val listStyle: () -> WalListStyle = { WalListStyle() },
    /** What [wakeKey] gives. */
    private val wake: () -> Any = { Unit },
    /** The time it has to start; see [WalEngine.start]. */
    private val budgetMs: Long = WalBuild.START_BUDGET_MS,
    /** Runs a task on the main thread. */
    private val toMain: (Runnable) -> Unit = mainPoster(),
) : WalSurface {
    private val frameCount = mutableIntStateOf(0)

    override val frames: IntState get() = frameCount

    override val classic: Boolean = file.name.endsWith(".wsz", ignoreCase = true)

    override var layout: WalLayout? by mutableStateOf(null)
        private set

    override var menu: SkinMenu? by mutableStateOf(null)
        private set

    override val turn = Mutex()

    override var sink: WalSink? = null

    /** Handed to the engine as it is set, and to an engine that starts later as it starts. */
    @Volatile
    override var awake = false
        set(value) {
            synchronized(startLock) {
                field = value
                engine?.awake = value
            }
        }

    override var lastInputAt by mutableLongStateOf(0L)
        private set

    /**
     * Told on the main thread when the skin did not start after a [fit] (false) or stopped working
     * (true). Not told after [release], nor for a failure [startAndAwait] reports itself.
     */
    var onFailed: ((stoppedWorking: Boolean) -> Unit)? = null

    /** The name the skin loaded under: [name], or its skininfo name when that is empty; empty before it loads. */
    @Volatile
    var loadedName = ""
        private set

    /** [release] was called. */
    @Volatile
    var released = false
        private set

    /** The engine once started, null before that and after [release]; tests run work on its thread. */
    @Volatile
    internal var engine: WalEngine? = null
        private set

    /** How often [trimDrawing] let go of drawing caches; for tests. */
    internal var trims = 0
        private set

    /** The engine's host once started, null before that and after [release]; tests open menus through it. */
    @Volatile
    internal var host: WalHost? = null
        private set

    /** The skin's files once started, null before that and after [release]; guarded by [startLock]. */
    private var files: OpenedOnRead? = null

    /** Guards the start against a release on another thread. */
    private val startLock = Any()

    /** What the start reported: null when the skin is on, else why it is not. */
    private val started = CompletableFuture<Throwable?>()

    /** The start is [startAndAwait]'s, whose caller hears a failure in place of [onFailed]. */
    @Volatile
    private var awaited = false

    // the main thread's
    private var lastFit: WalFit? = null
    private var lastSeq = 0
    private var drawFailing = false

    /** The frame drawn last; the main thread's, as [WalRender.hold] keeps drawing it. Read by tests. */
    internal var shown: WalFrame? = null
        private set

    /** A frame or menu change already waits for its main post, which takes the latest. */
    private val updateWaiting = AtomicBoolean(false)

    /** The settings version last saved or scheduled; the engine thread's. */
    private var keptVersion = -1

    /** Guards [savesClosed]: after a release that keeps nothing, no save lands. */
    private val saveLock = Any()
    private var savesClosed = false

    /** What the delayed save waits under on the engine thread. */
    private val saveToken = Any()

    /** Where the listener moved the stack, as [settings] kept it; after a release without a save, no place is kept either. */
    override val places =
        WalPlaces(settings?.place(id, sideways = false), settings?.place(id, sideways = true)) { sideways, move ->
            synchronized(saveLock) { if (!savesClosed) settings?.keepPlace(id, sideways, move) }
        }

    override fun draw(
        scope: DrawScope,
        layers: WalLayers,
    ) {
        val engine = engine ?: return
        val latest = engine.frame ?: return
        // while the hold switch is on, the frame drawn last stays
        val frame = if (WalRender.hold) shown ?: latest else latest
        shown = frame
        val at = frame.layout ?: return
        val host = host ?: return
        scope.drawWalStackLayered(frame.stack, frame.plans, host, at.scale, layers, frame.themeKey)
        // only the first frame drawn after failed ones is reported, not every frame
        if (drawFailing) {
            drawFailing = false
            engine.drawWorked()
        }
    }

    override fun drawFailed(error: Throwable) {
        drawFailing = true
        engine?.drawFailed(error)
    }

    override fun fit(fit: WalFit) {
        if (fit.widthPx <= 0 || fit.heightPx <= 0) return
        if (released || fit == lastFit) return
        lastFit = fit
        start(IntSize(fit.widthPx, fit.heightPx), fit)
    }

    override fun requestTick(
        cause: WalCause,
        showAt: Long?,
    ) {
        engine?.requestTick(cause, showAt)
    }

    override fun setCover(art: AlbumArt?) {
        val target = player as? WalPlayer ?: return
        if (target.albumArt === art) return
        target.albumArt = art
        requestTick()
    }

    override fun wakeKey(): Any = wake()

    override fun metadataChanged() {
        engine?.post { it.displayCommand("alpaca.metadata.changed") }
    }

    override fun pointerDown(
        x: Int,
        y: Int,
    ): Int {
        lastInputAt = SystemClock.uptimeMillis()
        val seq = ++lastSeq
        engine?.pointerDown(x, y, seq)
        return seq
    }

    override fun pointerMove(
        x: Int,
        y: Int,
    ) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.pointerMove(x, y)
    }

    override fun pointerUp(
        x: Int,
        y: Int,
    ) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.pointerUp(x, y)
    }

    override fun pointerCancel() {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.pointerCancel()
    }

    override fun doubleTap(
        x: Int,
        y: Int,
    ): Int {
        lastInputAt = SystemClock.uptimeMillis()
        val seq = ++lastSeq
        engine?.doubleTap(x, y, seq)
        return seq
    }

    override fun pointerModifiers(
        ctrl: Boolean,
        shift: Boolean,
    ) {
        engine?.pointerModifiers(ctrl, shift)
    }

    override fun pointerPrecise() {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.pointerPrecise()
    }

    override fun pressControls(onControls: (List<TouchControl>) -> Unit) {
        engine?.pressControls(onControls)
    }

    override fun drawMagnified(
        scope: DrawScope,
        zoom: Float,
    ) {
        val frame = shown ?: engine?.frame ?: return
        val host = host ?: return
        host.drawing.begin(frame.themeKey)
        try {
            // hard edges: each screen pixel shows the one skin pixel its center falls on
            scope.drawWindowsAt(frame.stack, host, zoom, hard = true)
        } finally {
            host.drawing.end()
        }
    }

    override fun rightClick(seq: Int) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.rightClick(seq)
    }

    fun routeVisualizer(
        open: Boolean,
        result: (Boolean) -> Unit,
    ) {
        val active = engine
        if (active == null || layout == null) {
            result(false)
            return
        }
        active.post { rt ->
            val embedded = rt.routeVisualizer(open)
            toMain(Runnable { if (!released) result(embedded) })
        }
    }

    override fun visualizerWindowClosed() {
        engine?.post(cause = WalCause.TOUCH) { it.visualizerWindowClosed() }
    }

    override fun answerMenu(
        menu: SkinMenu,
        id: Int,
    ) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.answerMenu(menu, id)
    }

    override fun dismissMenu() {
        engine?.dismissMenu()
    }

    /**
     * Puts on the color theme [name] on the engine thread, which publishes the recolored frame; the
     * change is saved as one from the skin's theme list is ([keepLater]). Dropped before the engine
     * has started and after [release].
     */
    override fun pickTheme(name: String) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.post { it.selectColorTheme(name) }
    }

    /**
     * Flips a skin option on the engine thread; the next frame carries the options as they then
     * stand, and the change is saved as the skin's other settings are ([keepLater]). Dropped before
     * the engine has started and after [release].
     */
    override fun toggleSkinOption(key: SkinOptions.Key) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.post { it.toggleSkinOption(key) }
    }

    /** Opens or closes the window on the engine thread, which publishes the frame that shows it; see [WalSurface]. */
    override fun showClassicWindow(
        container: String,
        open: Boolean,
    ) {
        lastInputAt = SystemClock.uptimeMillis()
        engine?.post { if (open) it.openWindow(container) else it.closeWindow(container) }
    }

    /** The app's settings for a classic skin's switches, put on as it loads and at each change. */
    @Volatile
    private var wantedSwitches: ClassicSwitches? = null

    /** The app's playlist selection, put on as a classic skin loads and at each change. */
    @Volatile
    private var wantedSelection: Set<Int> = emptySet()

    override fun setClassicSwitches(switches: ClassicSwitches) {
        if (!classic) return
        wantedSwitches = switches
        engine?.setClassicSwitches(switches)
    }

    override fun setClassicSelection(rows: Set<Int>) {
        if (!classic) return
        wantedSelection = rows
        engine?.post { it.setClassicPlaylistSelection(rows) }
    }

    /** Whether the app lets a classic skin's windows shade, put on as it loads and at each change. */
    @Volatile
    private var wantedShades = true

    /** The app's marks on a classic playlist's rows, put on as it loads and at each change. */
    @Volatile
    private var wantedMarks = RowMarks.NONE

    override fun setClassicShades(on: Boolean) {
        if (!classic) return
        wantedShades = on
        engine?.post { it.setClassicShades(on) }
    }

    override fun setClassicRowMarks(marks: RowMarks) {
        if (!classic) return
        wantedMarks = marks
        engine?.post { it.setClassicRowMarks(marks) }
    }

    /** The classic windows the app keeps open, put on as the skin loads and at each change; null before the app said. */
    @Volatile
    private var wantedWindows: Set<String>? = null

    override fun setClassicWindows(open: Set<String>) {
        if (!classic) return
        wantedWindows = open
        engine?.post { it.showClassicWindows(open) }
    }

    override fun save() {
        engine?.post(publish = false, task = ::keep)
    }

    /**
     * Starts the skin with no box yet and waits for it to load, for an import: called off the main
     * thread, and waits at most the start's time. A menu its scripts open while it loads is answered
     * at once with nothing picked; once it is on, the player surface answers them. Returns
     * [loadedName]. Throws why it did not start: what its load threw, or a [TimeoutException].
     * [onFailed] is not told; the caller lets the look go.
     */
    fun startAndAwait(): String {
        check(!released) { "$id was let go" }
        awaited = true
        start(box = null, fit = null)
        val failure =
            try {
                started.get(budgetMs + AWAIT_GRACE_MS, TimeUnit.MILLISECONDS)
            } catch (_: TimeoutException) {
                TimeoutException("took longer than $budgetMs ms to start")
            }
        if (failure != null) throw failure as? Exception ?: IllegalStateException("did not start", failure)
        return loadedName
    }

    /** Put away under a music source's classic skin: a menu waiting closes, and what the skin keeps is saved. */
    fun park() {
        dismissMenu()
        save()
    }

    /**
     * Lets the skin go: a menu waiting closes, what it keeps is saved when [save] says so, and the
     * engine thread ends once the work before it is done, closing the archives of the skins it read
     * from last. After a release without a save, no save lands, so the skin's settings can be
     * forgotten at once. Later calls do nothing. Called on the main thread, or by an import whose
     * skin did not start.
     */
    fun release(save: Boolean) {
        val (stopping, opened) =
            synchronized(startLock) {
                if (released) return
                released = true
                WalApart.unwatch(apartChanged)
                WalFilled.unwatch(apartChanged)
                (engine to files).also {
                    engine = null
                    host = null
                    files = null
                }
            }
        // nothing more to draw; an import that let its look go calls this off the main thread
        val clear =
            Runnable {
                layout = null
                menu = null
            }
        if (Looper.myLooper() == Looper.getMainLooper()) clear.run() else toMain(clear)
        if (!save) synchronized(saveLock) { savesClosed = true }
        if (stopping == null) return
        stopping.cancel(saveToken)
        stopping.dismissMenu()
        if (save) stopping.post(publish = false, task = ::keep)
        // the archives of the skins it read from close once the work before is done
        if (opened != null) stopping.postAlways { opened.close() }
        stopping.close()
    }

    /**
     * Lets go of what was made for drawing the skin (see [WalHost.trimDrawing]), while it is off
     * screen. A look a player surface holds the [turn] of keeps it. On the main thread.
     */
    fun trimDrawing() {
        if (turn.isLocked) return
        val host = host ?: return
        host.trimDrawing()
        trims++
    }

    /**
     * Starts the engine, once, with [fit] as the first box it goes in and [box] its size for the
     * start's checks; after that, passes [fit] on. Nothing starts after [release].
     */
    private fun start(
        box: IntSize?,
        fit: WalFit?,
    ) {
        synchronized(startLock) {
            if (released) return
            engine?.let { running ->
                fit?.let(running::fit)
                return
            }
            val files = OpenedOnRead { WalFiles.open(file, siblings) }
            // an import has no player surface to show a menu its scripts open as the skin loads:
            // such a menu is answered at once with nothing picked
            // a classic skin's windows move one by one, as in Winamp, unless D has it fill the
            // screen (the library keeps it as .wsz); its text is drawn as Windows draws it
            val host =
                WalHost(files, cacheDir, windowOpen, actions = ::hostAction).apply {
                    menus.unattended = awaited
                    if (classic) crispText = WalCrispText(::crispFontBytes)
                }
            val engine =
                WalEngine(
                    id,
                    host,
                    classic = classic,
                    listStyle = listStyle,
                    currentSong = {
                        if (player.tracks.isEmpty()) null else (player.playlistVersion ?: 0L) to player.trackIndex
                    },
                    onFrame = ::frameChanged,
                )
            engine.onBroken = { toMain(Runnable { failed(stoppedWorking = true) }) }
            engine.onTask = ::keepLater
            engine.placer = ::placeWindows
            engine.onApart = ::keepSpots
            WalApart.watch(apartChanged)
            WalFilled.watch(apartChanged)
            // what the screen said before the engine started reaches it before the first fit
            engine.awake = awake
            this.host = host
            this.engine = engine
            this.files = files
            fit?.let(engine::fit)
            engine.start(budgetMs, box, onStart = { failure -> startReported(failure, host) }) { build(files, host) }
        }
    }

    /** Makes the runtime and loads the skin, on the engine thread. */
    private fun build(
        files: SkinFiles,
        host: WalHost,
    ): SkinRuntime =
        SkinRuntime(files, host, player, WalPrepare.setup(name)).apply {
            settings?.restoreBeforeLoad(id, this)
            load()
            if (!classic && objectInfo("alpaca.scope.inline") != null) displayCommand("alpaca.scope.ready")
            if (classic) {
                wantedSwitches?.let { classicSwitches = it }
                setClassicPlaylistSelection(wantedSelection)
                setClassicShades(wantedShades)
                setClassicRowMarks(wantedMarks)
                wantedWindows?.let { showClassicWindows(it) }
            }
            settings?.restoreTheme(id, this)
            // putting back the theme it wore is no change to save
            keptVersion = settingsVersion
            loadedName = skinName
        }

    private fun startReported(
        failure: Throwable?,
        host: WalHost,
    ) {
        // from here on the player surface shows the skin's menus and answers them
        if (failure == null) host.menus.unattended = false
        started.complete(failure)
        if (failure != null && !awaited) toMain(Runnable { failed(stoppedWorking = false) })
    }

    /** Tells [onFailed], unless the look was let go meanwhile. On the main thread. */
    private fun failed(stoppedWorking: Boolean) {
        if (!released) onFailed?.invoke(stoppedWorking)
    }

    /** A button's host action, from the engine thread: to the sink on main, dropped while there is none. */
    private fun hostAction(
        action: String,
        param: String?,
        from: nl.mattix.walkit.ActionFrom?,
    ) {
        toMain(Runnable { if (!released) sink?.hostAction(action, param, from) })
    }

    /** A new frame, or a menu opened or closed, on the engine thread: one main post takes them all. */
    private fun frameChanged() {
        if (updateWaiting.compareAndSet(false, true)) toMain(Runnable { update() })
    }

    /** Takes the engine's latest frame and menu into [layout], [menu] and [frames]. On the main thread. */
    private fun update() {
        updateWaiting.set(false)
        val engine = engine ?: return
        layout = engine.frame?.layout
        layout?.let { places.skinPlaced(it.edgePlacements) }
        menu = engine.menu
        frameCount.intValue++
    }

    /** The windows apart switch changed: the next tick sets the windows out again (see [WalFitting.refit]). */
    private val apartChanged: () -> Unit = { engine?.requestTick(WalCause.KEY) }

    /** Where the windows sat apart, as last kept; the engine thread's. */
    private var keptSpots: Map<String, Rect>? = null

    /** Puts [rt]'s windows where [settings] kept them apart. On the engine thread, as apart comes on. */
    private fun placeWindows(rt: SkinRuntime) {
        val spots = keptSpots ?: settings?.windowSpots(id).orEmpty().also { keptSpots = it }
        for ((container, r) in spots) {
            val window = rt.windowOf(container) ?: continue
            if (window != rt.mainWindow) rt.resizeWindow(window, r.width, r.height)
            rt.placeWindow(window, r.left, r.top)
        }
    }

    /** Keeps where the windows sit apart when it changed; on the engine thread, after a frame. */
    private fun keepSpots(spots: Map<String, Rect>) {
        if (spots == keptSpots) return
        val merged = keptSpots.orEmpty() + spots
        keptSpots = merged
        synchronized(saveLock) { if (!savesClosed) settings?.keepWindowSpots(id, merged) }
    }

    /** After each engine task: a change to what the skin keeps is saved once changes rest for [SAVE_DELAY_MS]. */
    private fun keepLater(rt: SkinRuntime) {
        if (rt.settingsVersion == keptVersion) return
        keptVersion = rt.settingsVersion
        engine?.postLater(saveToken, SAVE_DELAY_MS, ::keep)
    }

    /** Saves what the skin keeps between runs, unless a release without a save came first. On the engine thread. */
    private fun keep(rt: SkinRuntime) {
        val settings = settings ?: return
        val text = settings.snapshot(id, rt) ?: return
        synchronized(saveLock) { if (!savesClosed) settings.keep(id, text) }
    }

    /** A skin's files, opened by [open] at the first read: on the engine thread, as the skin loads. */
    private class OpenedOnRead(
        open: () -> WalFiles.Opened,
    ) : SkinFiles {
        private val opening = lazy(open)
        private val files by opening

        override fun read(path: String): ByteArray? = files.read(path)

        override fun exists(path: String): Boolean = files.exists(path)

        override fun names(): List<String> = files.names()

        /** Closes the siblings opened, if the files were opened; see [WalFiles.Opened]. */
        fun close() {
            if (opening.isInitialized()) files.close()
        }
    }

    companion object {
        /**
         * The classic windows besides the main one that the app opens and closes, in the order
         * they open: the stack shows them in that order, as Winamp's does, so the playlist comes
         * last and stretches to the bottom of a stack filling the screen.
         */
        val CLASSIC_WINDOWS = listOf("equalizer", "pledit")

        /** Opens the classic windows in [open] and closes the others; on the engine thread. */
        private fun SkinRuntime.showClassicWindows(open: Set<String>) {
            for (container in CLASSIC_WINDOWS) if (container in open) openWindow(container) else closeWindow(container)
        }

        /** How long changes to what a skin keeps rest before they are saved. */
        const val SAVE_DELAY_MS = 1_000L

        /** How much longer than its start's time [startAndAwait] waits for the report, which may come from the main thread. */
        private const val AWAIT_GRACE_MS = 1_000L

        private fun mainPoster(): (Runnable) -> Unit {
            val main = Handler(Looper.getMainLooper())
            return { main.post(it) }
        }
    }
}
