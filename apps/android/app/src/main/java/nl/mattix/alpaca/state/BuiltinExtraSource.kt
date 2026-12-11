// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import nl.mattix.alpaca.R
import nl.mattix.alpaca.backend.media3.ResolvedStream
import nl.mattix.alpaca.backend.media3.streamMedia3Backend
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.playback.PlaybackBackend
import nl.mattix.alpaca.core.shared.BuiltinDescriptor
import nl.mattix.alpaca.core.shared.BuiltinSource
import nl.mattix.alpaca.core.shared.ListedPage
import nl.mattix.alpaca.core.shared.ListedTrack
import nl.mattix.alpaca.core.shared.SignInCancellation
import nl.mattix.alpaca.core.shared.SourceAccount
import nl.mattix.alpaca.core.shared.SourceField
import nl.mattix.alpaca.core.shared.SourceQuestion
import nl.mattix.alpaca.core.shared.SourceSetting
import nl.mattix.alpaca.core.shared.SourceSignInStep
import nl.mattix.alpaca.ui.prefs.BuiltinSourcePage
import java.io.IOException

/**
 * A built-in Rust music source exposed through `:core:shared` as an [ExtraSource].
 *
 * Uses the same [ExtraSource] contract as an installed pack: its rows carry `<id>:<track>`
 * addresses, its playback lane decodes resolved HTTP streams through Media3 (keeping EQ,
 * balance, DSP and visualizer tap), and its Preferences page is drawn in-process.
 */
@Suppress("TooManyFunctions") // implements ExtraSource plus account/settings helpers for its Page
class BuiltinExtraSource(
    val descriptor: BuiltinDescriptor,
    private val builtin: BuiltinSource,
    private val onRemove: () -> Unit,
) : ExtraSource {
    override val source = MusicSource(descriptor.id.uppercase(), descriptor.name)

    /** Lowercase URI scheme prefix for tracks owned by this source. */
    val scheme: String = descriptor.id.lowercase()

    /** Underlying native source handle for attaching to [nl.mattix.alpaca.core.shared.LibraryScreen]. */
    internal val builtinSource: BuiltinSource get() = builtin

    private val standing = MutableStateFlow(SourceStanding.SIGNED_OUT)

    /** Current account state reported by the native source. */
    var account by mutableStateOf<SourceAccount>(SourceAccount.Out)
        private set

    /** Display name when signed in, or null otherwise. */
    val accountName: String? get() = (account as? SourceAccount.In)?.who

    override fun signedIn(context: Context): Boolean? =
        try {
            applyAccount(builtin.account())
        } catch (_: IOException) {
            null
        }

    override fun looksSignedIn(context: Context): Boolean = standing.value == SourceStanding.READY

    override fun accountChanges(context: Context): Flow<SourceStanding> = standing

    override fun backend(
        context: Context,
        scope: CoroutineScope,
    ): PlaybackBackend? {
        if (standing.value != SourceStanding.READY) return null
        return streamMedia3Backend(context, scope, ::resolveStream)
    }

    override fun browse(context: Context): BrowseSource? {
        if (standing.value != SourceStanding.READY) return null
        return BuiltinBrowseSource(builtin, scheme, isSignedIn = { standing.value == SourceStanding.READY })
    }

    @Composable
    override fun Warning(signedIn: Boolean): String? = if (signedIn) null else stringResource(R.string.prefs_pack_not_signed_in)

    @Composable
    override fun Page(
        onSignedIn: () -> Unit,
        onSignedOut: () -> Unit,
    ) {
        BuiltinSourcePage(
            extra = this,
            onSignedIn = onSignedIn,
            onSignedOut = onSignedOut,
            onRemove = onRemove,
        )
    }

    /** Fields needed for form sign-in, or empty when this source uses browser/code sign-in. */
    fun signInFields(): List<SourceField> = builtin.signInFields()

    /** Signs in with form field values; blocks on network and throws [IOException] on failure. */
    fun signInWith(values: List<Pair<String, String>>) {
        builtin.signInWith(values)
        applyAccount(builtin.account())
    }

    /** Runs browser/code sign-in until completion or cancellation; throws [IOException] on failure. */
    fun signIn(
        cancel: SignInCancellation,
        onStep: (SourceSignInStep) -> Unit,
    ) {
        builtin.signIn(cancel, onStep)
        applyAccount(builtin.account())
    }

    /** Signs out and clears stored credentials for this source. No-op when the source has no accounts. */
    fun signOut() {
        if (account is SourceAccount.None) return
        builtin.signOut()
        applyAccount(SourceAccount.Out)
    }

    /** Current settings offered by this source. */
    fun settings(): List<SourceSetting> = builtin.settings()

    /** Updates one setting and returns the source's refreshed setting list. */
    fun setSetting(
        id: String,
        value: String,
    ): List<SourceSetting> {
        builtin.set(id, value)
        return builtin.settings()
    }

    /** Fetches cover bytes for [id] from this source, or null if unavailable. */
    internal fun cover(id: String): ByteArray? = runCatching { builtin.picture(id) }.getOrNull()?.takeIf { it.isNotEmpty() }

    /** Current catalog stamp reported by this source, or empty if unknown. */
    internal fun catalogStamp(): String = runCatching { builtin.ask(SourceQuestion.Stamp).stamp }.getOrDefault("")

    /** Lists one page of tracks from this source for indexing into the shared library index. */
    internal fun catalogPage(page: Int): ListedPage {
        val answer =
            runCatching { builtin.ask(SourceQuestion.Tracks(""), page) }.getOrNull()
                ?: return ListedPage(emptyList(), more = false)
        val tracks =
            answer.tracks.map { t ->
                ListedTrack(
                    id = t.id,
                    title = t.title,
                    artist = t.artist,
                    album = t.album,
                    albumArtist = t.albumArtist,
                    genre = t.genre,
                    year = t.year,
                    number = t.number,
                    disc = t.disc,
                    lengthMs = t.lengthMs,
                    added = 0L,
                )
            }
        return ListedPage(tracks, more = answer.more)
    }

    /** Releases the underlying native source handle. */
    internal fun close() {
        runCatching { builtin.close() }
    }

    private fun applyAccount(next: SourceAccount): Boolean {
        account = next
        val ready =
            when (next) {
                SourceAccount.None, is SourceAccount.In -> true
                SourceAccount.Out -> false
            }
        standing.value = if (ready) SourceStanding.READY else SourceStanding.SIGNED_OUT
        return ready
    }

    /** Resolves `<scheme>:<trackId>` to an HTTP stream URL and headers on Media3's loading thread. */
    private fun resolveStream(uri: String): ResolvedStream? {
        val prefix = "$scheme:"
        val stream =
            if (uri.startsWith(prefix)) {
                try {
                    builtin.sound(uri.removePrefix(prefix), 0)
                } catch (_: IOException) {
                    null
                }
            } else {
                null
            }
        return stream?.let { ResolvedStream(it.url, it.headers) }
    }
}
