// SPDX-License-Identifier: GPL-3.0-or-later
package nl.mattix.alpaca.core.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.IOException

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
            var hasQuality = false
            BuiltinSources.open(desc.id, dataDir).use { source ->
                val acct = source.account()
                if (acct == SourceAccount.None) {
                    // Accountless dev source (e.g. Synth Studio)
                    assertTrue(source.settings().isNotEmpty())
                } else {
                    assertEquals(SourceAccount.Out, acct)
                    val settings = source.settings()
                    val quality = settings.firstOrNull { it.id == "quality" }
                    assertTrue("expected quality setting on ${desc.id}", quality != null)
                    source.set("quality", "192")
                    hasQuality = true
                }
            }
            if (hasQuality) {
                BuiltinSources.open(desc.id, dataDir).use { reopened ->
                    val quality = reopened.settings().first { it.id == "quality" }
                    val choice = quality.value as SourceSettingValue.Choice
                    assertEquals("192", choice.value)
                }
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
            assertTrue("native source error must be IOException", result.exceptionOrNull() is IOException)
        }
    }

    @Test
    fun unknownSourceAndDoubleCloseBehaveCleanly() {
        val dir = temp.newFolder("missing").absolutePath
        assertThrows(IOException::class.java) {
            BuiltinSources.open("no-such-source", dir)
        }

        val cancel = SignInCancellation()
        cancel.cancel()
        cancel.close()
        cancel.close()
    }

    @Test
    fun unknownPackedTagsFailFast() {
        assertThrows(IOException::class.java) {
            BuiltinSource.decodeAccount(PackedReader(PackedWriter().int(99).bytes()))
        }
        assertThrows(IOException::class.java) {
            BuiltinSource.decodeStep(99, "ignored")
        }
        assertThrows(IOException::class.java) {
            BuiltinSource.decodeSettingValue(PackedReader(PackedWriter().int(99).bytes()))
        }
        assertThrows(IOException::class.java) {
            BuiltinSource.groupKind(99)
        }
    }
}
