// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import java.io.Closeable
import java.io.IOException
import java.util.concurrent.atomic.AtomicLong

/** One built-in music source compiled into the shared Rust core. */
data class BuiltinDescriptor(
    val id: String,
    val name: String,
)

/** How the listener stands with a source's account. */
sealed interface SourceAccount {
    data object None : SourceAccount

    data object Out : SourceAccount

    data class In(
        val who: String,
    ) : SourceAccount
}

/** One field of a form-based sign-in. */
data class SourceField(
    val id: String,
    val label: String,
    val placeholder: String,
    val secret: Boolean,
    val value: String,
)

/** One step emitted during interactive sign-in. */
sealed interface SourceSignInStep {
    data class Open(
        val url: String,
    ) : SourceSignInStep

    data class Say(
        val text: String,
    ) : SourceSignInStep
}

/** One choice option of a [SourceSettingValue.Choice]. */
data class SourceOption(
    val id: String,
    val label: String,
)

/** The typed value of one [SourceSetting]. */
sealed interface SourceSettingValue {
    data class Toggle(
        val on: Boolean,
    ) : SourceSettingValue

    data class Choice(
        val value: String,
        val options: List<SourceOption>,
    ) : SourceSettingValue

    data class Text(
        val text: String,
    ) : SourceSettingValue
}

/** One setting row exposed by a source. */
data class SourceSetting(
    val id: String,
    val label: String,
    val value: SourceSettingValue,
)

/** Kind of a [SourceGroup]. */
enum class SourceGroupKind {
    ARTIST,
    ALBUM,
    PLAYLIST,
    FOLDER,
    GENRE,
    UNSAID,
}

/** One track answered by a built-in source. */
data class SourceTrack(
    val id: String,
    val title: String,
    val artist: String,
    val album: String,
    val lengthMs: Int,
    val number: Int,
    val disc: Int,
    val year: Int,
    val genre: String,
    val albumArtist: String,
)

/** One group (artist, album, playlist, folder, genre) answered by a built-in source. */
data class SourceGroup(
    val id: String,
    val name: String,
    val detail: String,
    val kind: SourceGroupKind,
)

/** One page answered by [BuiltinSource.ask]. */
data class SourceAnswer(
    val tracks: List<SourceTrack>,
    val groups: List<SourceGroup>,
    val stamp: String,
    val more: Boolean,
    val unknown: Boolean,
)

/** HTTP stream address handed over by [BuiltinSource.sound] for the player to decode. */
data class SourceStream(
    val url: String,
    val extension: String,
    val sought: Boolean,
    val headers: Map<String, String>,
)

/** A question asked of a [BuiltinSource]. */
sealed interface SourceQuestion {
    data class Tracks(
        val of: String = "",
    ) : SourceQuestion

    data class Albums(
        val of: String = "",
    ) : SourceQuestion

    data object Artists : SourceQuestion

    data object Playlists : SourceQuestion

    data object Folders : SourceQuestion

    data object Genres : SourceQuestion

    data class Search(
        val words: String,
    ) : SourceQuestion

    data class Track(
        val id: String,
    ) : SourceQuestion

    data object Stamp : SourceQuestion
}

/** Cancellation handle for an interactive [BuiltinSource.signIn] call. */
class SignInCancellation : Closeable {
    private val handle = AtomicLong(SourceAuthNative.signInStopNew())

    internal fun raw(): Long = handle.get()

    /** Signals the in-flight sign-in to stop. Safe to call from any thread. */
    fun cancel() {
        val h = handle.get()
        if (h != 0L) SourceAuthNative.signInStopSet(h)
    }

    override fun close() {
        val h = handle.getAndSet(0L)
        if (h != 0L) SourceAuthNative.signInStopClose(h)
    }
}

/** Entry point for the music sources built into the shared Rust core. */
object BuiltinSources {
    /** Every built-in music source enabled in this build, in a stable order. */
    fun available(): List<BuiltinDescriptor> {
        val reader = PackedReader(SourcesNative.available())
        return reader.list { BuiltinDescriptor(id = text(), name = text()) }
    }

    /** Opens the built-in source [id], keeping its credentials and settings in [dataDir]. */
    @Throws(IOException::class)
    fun open(
        id: String,
        dataDir: String,
    ): BuiltinSource = BuiltinSource(id, SourcesNative.open(id, dataDir))
}

/**
 * One open built-in music source backed by the shared Rust crate. Always [close] when no
 * longer needed.
 */
class BuiltinSource internal constructor(
    val id: String,
    initialHandle: Long,
) : Closeable {
    private val handle = AtomicLong(initialHandle)

    /** Native handle for attaching this live source to a [LibraryScreen]; 0 if closed. */
    fun nativeHandle(): Long = handle.get()

    private fun raw(): Long {
        val h = handle.get()
        check(h != 0L) { "BuiltinSource($id) is closed" }
        return h
    }

    @Throws(IOException::class)
    fun account(): SourceAccount {
        val r = PackedReader(SourceAuthNative.account(raw()))
        return decodeAccount(r)
    }

    @Throws(IOException::class)
    fun signInFields(): List<SourceField> {
        val r = PackedReader(SourceAuthNative.signInFields(raw()))
        return r.list {
            SourceField(
                id = text(),
                label = text(),
                placeholder = text(),
                secret = flag(),
                value = text(),
            )
        }
    }

    @Throws(IOException::class)
    fun signInWith(values: List<Pair<String, String>>) {
        val w = PackedWriter().int(values.size)
        for ((k, v) in values) {
            w.text(k).text(v)
        }
        SourceAuthNative.signInWith(raw(), w.bytes())
    }

    @Throws(IOException::class)
    fun signIn(
        cancellation: SignInCancellation,
        onStep: (SourceSignInStep) -> Unit,
    ) {
        SourceAuthNative.signIn(raw(), cancellation.raw()) { kind, text ->
            onStep(decodeStep(kind, text))
        }
    }

    @Throws(IOException::class)
    fun signOut() {
        SourceAuthNative.signOut(raw())
    }

    @Throws(IOException::class)
    fun settings(): List<SourceSetting> {
        val r = PackedReader(SourcesNative.settings(raw()))
        return r.list {
            val sid = text()
            val label = text()
            SourceSetting(sid, label, decodeSettingValue(this))
        }
    }

    @Throws(IOException::class)
    fun set(
        settingId: String,
        value: String,
    ) {
        SourcesNative.set(raw(), settingId, value)
    }

    @Throws(IOException::class)
    fun ask(
        question: SourceQuestion,
        page: Int = 0,
    ): SourceAnswer {
        val w = packQuestion(question)
        val r = PackedReader(SourcesNative.ask(raw(), w.bytes(), page))
        val tracks =
            r.list {
                SourceTrack(
                    id = text(),
                    title = text(),
                    artist = text(),
                    album = text(),
                    lengthMs = int(),
                    number = int(),
                    disc = int(),
                    year = int(),
                    genre = text(),
                    albumArtist = text(),
                )
            }
        val groups =
            r.list {
                SourceGroup(
                    id = text(),
                    name = text(),
                    detail = text(),
                    kind = groupKind(int()),
                )
            }
        return SourceAnswer(
            tracks = tracks,
            groups = groups,
            stamp = r.text(),
            more = r.flag(),
            unknown = r.flag(),
        )
    }

    @Throws(IOException::class)
    fun sound(
        trackId: String,
        fromMs: Int = 0,
    ): SourceStream {
        val r = PackedReader(SourcesNative.sound(raw(), trackId, fromMs))
        val url = r.text()
        val extension = r.text()
        val sought = r.flag()
        val pairs = r.list { text() to text() }
        return SourceStream(url = url, extension = extension, sought = sought, headers = pairs.toMap())
    }

    @Throws(IOException::class)
    fun picture(id: String): ByteArray = SourcesNative.picture(raw(), id)

    override fun close() {
        val h = handle.getAndSet(0L)
        if (h != 0L) SourcesNative.close(h)
    }

    internal companion object {
        const val ACCT_NONE = 0
        const val ACCT_OUT = 1
        const val ACCT_IN = 2

        const val VAL_TOGGLE = 0
        const val VAL_CHOICE = 1
        const val VAL_TEXT = 2

        const val STEP_OPEN = 0
        const val STEP_SAY = 1

        const val Q_TRACKS = 0
        const val Q_ALBUMS = 1
        const val Q_ARTISTS = 2
        const val Q_PLAYLISTS = 3
        const val Q_FOLDERS = 4
        const val Q_GENRES = 5
        const val Q_SEARCH = 6
        const val Q_TRACK = 7
        const val Q_STAMP = 8

        const val KIND_ARTIST = 0
        const val KIND_ALBUM = 1
        const val KIND_PLAYLIST = 2
        const val KIND_FOLDER = 3
        const val KIND_GENRE = 4
        const val KIND_UNSAID = 5

        fun decodeAccount(r: PackedReader): SourceAccount =
            when (val tag = r.int()) {
                ACCT_NONE -> SourceAccount.None
                ACCT_OUT -> SourceAccount.Out
                ACCT_IN -> SourceAccount.In(r.text())
                else -> throw IOException("Unknown account tag: $tag")
            }

        fun decodeStep(
            kind: Int,
            text: String,
        ): SourceSignInStep =
            when (kind) {
                STEP_OPEN -> SourceSignInStep.Open(text)
                STEP_SAY -> SourceSignInStep.Say(text)
                else -> throw IOException("Unknown sign-in step tag: $kind")
            }

        fun decodeSettingValue(r: PackedReader): SourceSettingValue =
            when (val tag = r.int()) {
                VAL_TOGGLE -> {
                    SourceSettingValue.Toggle(r.flag())
                }

                VAL_CHOICE -> {
                    val chosen = r.text()
                    val options = r.list { SourceOption(id = text(), label = text()) }
                    SourceSettingValue.Choice(chosen, options)
                }

                VAL_TEXT -> {
                    SourceSettingValue.Text(r.text())
                }

                else -> {
                    throw IOException("Unknown setting value tag: $tag")
                }
            }

        fun packQuestion(question: SourceQuestion): PackedWriter =
            when (question) {
                is SourceQuestion.Tracks -> PackedWriter().int(Q_TRACKS).text(question.of)
                is SourceQuestion.Albums -> PackedWriter().int(Q_ALBUMS).text(question.of)
                SourceQuestion.Artists -> PackedWriter().int(Q_ARTISTS)
                SourceQuestion.Playlists -> PackedWriter().int(Q_PLAYLISTS)
                SourceQuestion.Folders -> PackedWriter().int(Q_FOLDERS)
                SourceQuestion.Genres -> PackedWriter().int(Q_GENRES)
                is SourceQuestion.Search -> PackedWriter().int(Q_SEARCH).text(question.words)
                is SourceQuestion.Track -> PackedWriter().int(Q_TRACK).text(question.id)
                SourceQuestion.Stamp -> PackedWriter().int(Q_STAMP)
            }

        fun groupKind(tag: Int): SourceGroupKind =
            when (tag) {
                KIND_ARTIST -> SourceGroupKind.ARTIST
                KIND_ALBUM -> SourceGroupKind.ALBUM
                KIND_PLAYLIST -> SourceGroupKind.PLAYLIST
                KIND_FOLDER -> SourceGroupKind.FOLDER
                KIND_GENRE -> SourceGroupKind.GENRE
                KIND_UNSAID -> SourceGroupKind.UNSAID
                else -> throw IOException("Unknown group kind tag: $tag")
            }
    }
}
