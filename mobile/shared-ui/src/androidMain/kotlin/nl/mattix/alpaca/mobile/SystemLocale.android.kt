// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import java.util.Locale

actual fun systemLocaleTag(): String = Locale.getDefault().toLanguageTag()
