// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.mattix.alpaca.R
import nl.mattix.alpaca.backend.pack.PackReach
import nl.mattix.alpaca.mobile.AlpacaPrimaryButton
import nl.mattix.alpaca.state.Words
import nl.mattix.alpaca.ui.rememberWords

/**
 * What a source's row says while it cannot play until the listener acts, or null when it can and
 * the row describes its page.
 *
 * The account and the sign-in belong to the source, on a screen in the source's app; the player
 * opens that screen and does not draw it.
 *
 * [signedIn] is the player's record, not the source's. It distinguishes a source that was signed
 * in and has since been uninstalled: the rows it played are still in the playlist and are skipped,
 * and the line says so.
 */
fun packWarning(
    reach: PackReach,
    signedIn: Boolean,
    words: Words,
): String? =
    when (reach) {
        PackReach.Absent -> {
            words.get(if (signedIn) R.string.prefs_pack_uninstalled else R.string.prefs_pack_not_installed)
        }

        PackReach.Outdated -> {
            words.get(R.string.prefs_pack_too_old)
        }

        PackReach.Ahead -> {
            words.get(R.string.prefs_pack_too_new)
        }

        is PackReach.SignedOut -> {
            words.get(R.string.prefs_pack_not_signed_in)
        }

        is PackReach.Ready -> {
            null
        }
    }

/** The same warning in the phone's language, for a composable that has no [Words] at hand. */
@Composable
fun packWarning(
    reach: PackReach,
    signedIn: Boolean,
): String? = packWarning(reach, signedIn, rememberWords())

/**
 * What [PackPage] says about a source built for another contract version, or null for a source
 * that can be asked: which of the two apps is the older one, and so which to update.
 */
fun packNotice(
    named: String,
    reach: PackReach,
    words: Words,
): String? =
    when (reach) {
        PackReach.Outdated -> {
            words.get(R.string.prefs_pack_notice_outdated, named)
        }

        PackReach.Ahead -> {
            words.get(R.string.prefs_pack_notice_ahead, named)
        }

        else -> {
            null
        }
    }

/**
 * Preferences > Music sources > [named], when the source has no screen to open. It shows something
 * only for a source built for another contract version; a current source hands over its own
 * settings screen. A source that is too old gets an update button, which opens the same link the
 * Music sources page ends with.
 */
@Composable
fun PackPage(
    named: String,
    reach: PackReach,
) {
    val links = LocalUriHandler.current
    val notice = packNotice(named, reach, rememberWords()) ?: return
    Section(named)
    Text(
        notice,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.testTag("prefs.pack.outdated"),
    )
    if (reach != PackReach.Outdated) return
    Spacer(Modifier.height(12.dp))
    AlpacaPrimaryButton(
        text = stringResource(R.string.prefs_pack_update, named),
        onClick = { links.openUri(MORE_SOURCES_URL) },
        modifier = Modifier.testTag("prefs.pack.more"),
    )
}
