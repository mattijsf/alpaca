// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

/**
 * The native methods of `libalpaca_android.so` (`core/android` at the repository's root). An
 * index is a handle made by [indexOpen] and dropped by [indexClose]; every other method takes
 * it first. Questions and answers are packed buffers ([PackedWriter], [PackedReader]). What
 * goes wrong is thrown as a `RuntimeException` with the reason.
 */
internal object Native {
    init {
        HostLibrary.load()
    }

    @JvmStatic external fun indexOpen(
        file: String,
        patienceMs: Int,
    ): Long

    @JvmStatic external fun indexClose(index: Long)

    @JvmStatic external fun indexScan(
        index: Long,
        catalogs: ByteArray,
        lister: Lister,
    ): ByteArray

    @JvmStatic external fun indexGeneration(index: Long): Long

    @JvmStatic external fun indexCount(
        index: Long,
        view: ByteArray,
    ): Int

    @JvmStatic external fun indexTracks(
        index: Long,
        view: ByteArray,
        from: Int,
        most: Int,
    ): ByteArray

    @JvmStatic external fun indexAt(
        index: Long,
        locations: ByteArray,
    ): ByteArray

    @JvmStatic external fun indexGroups(
        index: Long,
        asked: ByteArray,
    ): ByteArray

    @JvmStatic external fun indexAlbumOf(
        index: Long,
        key: String,
        location: String,
    ): ByteArray

    @JvmStatic external fun indexCatalogs(index: Long): ByteArray
}

/**
 * What a scan asks for a catalog's tracks, a page at a time: the native side calls [page] by
 * name, on the thread the scan runs on.
 */
internal fun interface Lister {
    /** Page [page] of the catalog [key], the first being 0, packed; null when it cannot say. */
    fun page(
        key: String,
        page: Int,
    ): ByteArray?
}
