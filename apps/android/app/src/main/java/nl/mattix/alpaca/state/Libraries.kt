// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import nl.mattix.alpaca.backend.pack.PackBrowse
import nl.mattix.alpaca.core.playback.BrowseGroups
import nl.mattix.alpaca.core.playback.BrowseSource
import nl.mattix.alpaca.core.shared.IndexCatalog
import nl.mattix.alpaca.core.shared.ListedPage
import nl.mattix.alpaca.core.shared.MusicIndex
import java.io.File

/**
 * One library per source, for the library window, which chooses the source it shows.
 *
 * Cached per source, so the window can ask on every draw and a source keeps the shelves it
 * fetched while another is shown. A source's library is kept in the library's own index
 * ([CachedSourceLibrary]), with its folders and genres when its app says it gives them
 * ([GroupedSourceLibrary]), and a source with no library to give gets the phone's.
 * The phone's is one for the whole process: it follows the phone's audio
 * ([IndexedPhoneLibrary.follow]) from its first use.
 */
object Libraries {
    fun of(
        context: Context,
        source: MusicSource,
    ): BrowseSource {
        if (source == MusicSource.LOCAL) return phone(context)
        val app = context.applicationContext
        return synchronized(this) {
            held.getOrPut(source) {
                val extra = BuiltinSourceRegistry.allExtras().firstOrNull { it.source == source }
                val browse = extra?.browse(app)
                val offered = (extra as? PackSource)?.groupsOffered(app) ?: GroupsOffered.NONE
                when {
                    browse == null -> {
                        phone(app)
                    }

                    browse is BrowseGroups && offered.any -> {
                        GroupedSourceLibrary(keyOf(source), browse, browse, offered, index(app), background, wholeOf = ::wholeOf)
                    }

                    else -> {
                        CachedSourceLibrary(keyOf(source), browse, index(app), background, wholeOf = ::wholeOf)
                    }
                }
            }
        }
    }

    /** The phone's library, over the index shared with the desktop apps. */
    fun phone(context: Context): IndexedPhoneLibrary =
        synchronized(this) {
            val app = context.applicationContext
            phone ?: IndexedPhoneLibrary
                .of(app, lazy { MusicIndex.openOrStartOver(musicFile(app)) }, extraCatalogs = { builtinCatalogs(app) })
                .also {
                    it.follow(app)
                    phone = it
                }
        }

    private fun builtinCatalogs(context: Context): List<Pair<IndexCatalog, (Int) -> ListedPage>> =
        BuiltinSourceRegistry.added
            .filter { it.looksSignedIn(context) }
            .map { extra ->
                val catalog =
                    IndexCatalog(
                        key = extra.scheme,
                        name = extra.descriptor.name,
                        place = "${extra.scheme}:",
                        stamp = extra.catalogStamp(),
                    )
                catalog to { page -> extra.catalogPage(page) }
            }

    /** The file of the index the phone's music is in; the library the core draws reads it too. */
    fun musicFile(context: Context): File = File(context.applicationContext.noBackupFilesDir, MUSIC_FILE)

    /**
     * Drops one source's cached library, so the next call builds it again (after a sign-in or
     * sign-out). The phone's is kept and checks the phone again before its next answer.
     */
    fun forget(source: MusicSource) {
        synchronized(this) {
            phone?.markDirty()
            if (source != MusicSource.LOCAL) held.remove(source)
        }
    }

    /**
     * Drops what the index keeps of [source] as well, when nobody is signed in to it any more:
     * the next account may be somebody else's.
     */
    fun clear(source: MusicSource) {
        forget(source)
        val kept = synchronized(this) { index } ?: return
        if (source != MusicSource.LOCAL) background.launch { kept.clear(keyOf(source)) }
    }

    /**
     * What the library knows of the tracks at [uris] besides artist and title, by their address:
     * the phone's from its index, a source's from what is kept of it. Blocks.
     */
    fun infoOf(
        context: Context,
        uris: Collection<String>,
    ): Map<String, TrackInfo> = index(context).infoOf(uris) + phone(context).infoOf(uris)

    /** The fields the library has for at least one song, of the phone or of a source. Blocks. */
    fun knownFields(context: Context): Set<TrackField> = index(context).knownFields() + phone(context).knownFields()

    /** What is kept of the sources' libraries, one for the whole process. */
    fun index(context: Context): LibraryIndex =
        synchronized(this) { index ?: LibraryIndex(context.applicationContext).also { index = it } }

    /** A source's name in the index, apart from the phone's. */
    private fun keyOf(source: MusicSource) = "source:${source.id}"

    /** Whether a source's pack walked its last question to the end. */
    private fun wholeOf(browse: BrowseSource) = (browse as? PackBrowse)?.whole?.value ?: true

    /** Where the questions a stored answer asks behind it run, for as long as the process. */
    private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val held = mutableMapOf<MusicSource, BrowseSource>()
    private var phone: IndexedPhoneLibrary? = null
    private var index: LibraryIndex? = null

    /** The file of the phone's music as the shared index keeps it; nothing in it cannot be read again. */
    private const val MUSIC_FILE = "music-index.db"
}
