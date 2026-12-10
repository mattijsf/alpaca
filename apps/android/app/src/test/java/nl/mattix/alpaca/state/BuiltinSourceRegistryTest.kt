// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * [BuiltinSourceRegistry]: built-in sources stay hidden until added, persist once added, and
 * disappear when removed.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class BuiltinSourceRegistryTest {
    @After
    fun tearDown() {
        BuiltinSourceRegistry.forget()
    }

    @Test
    fun `built-in sources are hidden until added, persist, and can be removed`() {
        val app = RuntimeEnvironment.getApplication()
        BuiltinSourceRegistry.attach(app)

        assertTrue("at least one built-in source is compiled in", BuiltinSourceRegistry.available.isNotEmpty())
        assertTrue("none are added on a fresh install", BuiltinSourceRegistry.added.isEmpty())
        assertEquals(listOf(MusicSource.LOCAL), MusicSource.present())

        val first = BuiltinSourceRegistry.available.first()
        val added = BuiltinSourceRegistry.add(first.id)
        assertNotNull(added)
        assertEquals(1, BuiltinSourceRegistry.added.size)
        assertFalse("added source leaves addable list", BuiltinSourceRegistry.addable.any { it.id == first.id })
        assertTrue(MusicSource.present().contains(added))

        // Re-attaching restores the persisted selection.
        BuiltinSourceRegistry.forget()
        BuiltinSourceRegistry.attach(app)
        assertEquals(listOf(first.id), BuiltinSourceRegistry.added.map { it.descriptor.id })

        BuiltinSourceRegistry.remove(first.id)
        assertTrue(BuiltinSourceRegistry.added.isEmpty())
        assertEquals(listOf(MusicSource.LOCAL), MusicSource.present())
    }
}
