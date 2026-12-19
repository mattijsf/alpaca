// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.mutableStateMapOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.mattix.alpaca.mobile.TrackRatingPort

/** Personal ratings survive skin changes and cover read-only sources, including pack tracks.
 * The player reads the snapshot only. Never do storage or tag I/O on the skin engine thread. */
internal class TrackRatings : TrackRatingPort {
    private val personal = mutableStateMapOf<String, Int>()
    private val embedded = mutableStateMapOf<String, Int>()
    private var store: SharedPreferences? = null

    suspend fun load(context: Context) {
        val (prefs, saved) =
            withContext(Dispatchers.IO) {
                val prefs = context.getSharedPreferences("track_ratings", Context.MODE_PRIVATE)
                prefs to prefs.all
            }
        // A rating made while loading wins, even when it cleared an old rating.
        if (personal.isNotEmpty()) {
            val edit = prefs.edit()
            personal.forEach { (key, value) -> edit.putInt(key, value) }
            edit.apply()
        }
        store = prefs
        for ((key, value) in saved) {
            if (value is Int && key !in personal) personal[key] = value
        }
    }

    override fun rating(location: String): Int? {
        val key = normalizeSourceLocation(location)
        return personal[key] ?: embedded[key]
    }

    override fun rememberTag(
        location: String,
        rating: Int,
    ) {
        val key = normalizeSourceLocation(location)
        if (rating > 0) embedded[key] = rating else embedded.remove(key)
    }

    override fun rate(
        location: String,
        rating: Int,
    ) {
        if (location.isBlank()) return
        val key = normalizeSourceLocation(location)
        val score = rating.coerceIn(0, MAX_SCORE)
        personal[key] = score
        store?.edit()?.putInt(key, score)?.apply()
    }

    private companion object {
        const val MAX_SCORE = 100
    }
}
