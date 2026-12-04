// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/**
 * Verifies that the built-in music sources compiled into `core/android` are discovered,
 * opened, configured, and persisted across the JNI boundary from Kotlin on the JVM.
 */
class BuiltinSourcesTest {
    @get:Rule
    val temp = TemporaryFolder()

    @Test
    fun listsBuiltInSourcesAndPersistsSettingsAcrossReopen() {
        val available = BuiltinSources.available()
        assertTrue("expected built-in sources, got $available", available.size >= 3)

        for (desc in available) {
            val dataDir = temp.newFolder(desc.id).absolutePath
            BuiltinSources.open(desc.id, dataDir).use { source ->
                assertEquals(SourceAccount.Out, source.account())
                val settings = source.settings()
                val quality = settings.firstOrNull { it.id == "quality" }
                assertTrue("expected quality setting on ${desc.id}", quality != null)
                source.set("quality", "192")
            }
            BuiltinSources.open(desc.id, dataDir).use { reopened ->
                val quality = reopened.settings().first { it.id == "quality" }
                val choice = quality.value as SourceSettingValue.Choice
                assertEquals("192", choice.value)
            }
        }
    }

    @Test
    fun formSourcesExposeFieldsAndRejectBlankSignIn() {
        val available = BuiltinSources.available()
        val withFields =
            available.filter { desc ->
                val dir = temp.newFolder("fields-${desc.id}").absolutePath
                BuiltinSources.open(desc.id, dir).use { it.signInFields().isNotEmpty() }
            }
        assertTrue("expected at least two form-based sources", withFields.size >= 2)

        val first = withFields.first()
        val dir = temp.newFolder("blank-${first.id}").absolutePath
        BuiltinSources.open(first.id, dir).use { source ->
            val fields = source.signInFields()
            assertTrue(fields.any { it.secret })
            val result = runCatching { source.signInWith(emptyList()) }
            assertTrue("blank sign-in must fail", result.isFailure)
        }
    }
}
