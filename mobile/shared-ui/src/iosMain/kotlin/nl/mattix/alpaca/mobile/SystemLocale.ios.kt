// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import platform.Foundation.NSLocale
import platform.Foundation.preferredLanguages

actual fun systemLocaleTag(): String = (NSLocale.preferredLanguages.firstOrNull() as? String) ?: "en"
