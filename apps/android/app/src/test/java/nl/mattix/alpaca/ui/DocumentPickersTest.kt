// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui

import android.app.Application
import android.content.ActivityNotFoundException
import android.net.Uri
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.core.app.ActivityOptionsCompat
import androidx.test.core.app.ApplicationProvider
import nl.mattix.alpaca.backend.mock.MockBackend
import nl.mattix.alpaca.state.FakeTracks
import nl.mattix.alpaca.state.InMemoryEqPresetStore
import nl.mattix.alpaca.state.LibraryOps
import nl.mattix.alpaca.state.WinampViewModel
import nl.mattix.alpaca.ui.window.PlaylistMenuActions
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Document and folder pickers on devices where `DocumentsUI` is missing or disabled. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class DocumentPickersTest {
    @get:Rule
    val compose = createComposeRule()

    private val app = ApplicationProvider.getApplicationContext<Application>()

    private class FakeRegistry(
        private val handle: (contract: ActivityResultContract<*, *>, input: Any?) -> Any?,
    ) : ActivityResultRegistryOwner {
        val launches = mutableListOf<Pair<Class<*>, Any?>>()

        override val activityResultRegistry =
            object : ActivityResultRegistry() {
                override fun <I, O> onLaunch(
                    requestCode: Int,
                    contract: ActivityResultContract<I, O>,
                    input: I,
                    options: ActivityOptionsCompat?,
                ) {
                    launches += contract::class.java to input
                    @Suppress("UNCHECKED_CAST") // test registry returns the contract's own result type
                    val result = handle(contract, input) as O
                    dispatchResult(requestCode, result)
                }
            }
    }

    private fun viewModel() =
        WinampViewModel(
            app,
            createBackend = { scope -> MockBackend(FakeTracks.tracks, scope) },
            presetStore = InMemoryEqPresetStore(),
        )

    @Test
    fun `document picker uses OpenDocument when available`() {
        val pickedUri = Uri.parse("content://docs/song.mp3")
        val registry = FakeRegistry { _, _ -> pickedUri }
        var picked: Uri? = null
        var unavailable = false
        lateinit var pick: (Array<String>) -> Unit

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                pick = rememberDocumentPicker(onUnavailable = { unavailable = true }) { picked = it }
            }
        }

        compose.runOnIdle { pick(arrayOf("audio/*")) }

        assertEquals(pickedUri, picked)
        assertFalse(unavailable)
        assertEquals(listOf(ActivityResultContracts.OpenDocument::class.java), registry.launches.map { it.first })
    }

    @Test
    fun `document picker falls back to GetContent with the single MIME type when OpenDocument is missing`() {
        val pickedUri = Uri.parse("content://oem/track.mp3")
        val registry =
            FakeRegistry { contract, _ ->
                if (contract is ActivityResultContracts.OpenDocument) throw ActivityNotFoundException("no SAF")
                pickedUri
            }
        var picked: Uri? = null
        var unavailable = false
        lateinit var pick: (Array<String>) -> Unit

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                pick = rememberDocumentPicker(onUnavailable = { unavailable = true }) { picked = it }
            }
        }

        compose.runOnIdle { pick(arrayOf("audio/*")) }

        assertEquals(pickedUri, picked)
        assertFalse(unavailable)
        assertEquals(
            listOf(
                ActivityResultContracts.OpenDocument::class.java,
                ActivityResultContracts.GetContent::class.java,
            ),
            registry.launches.map { it.first },
        )
        assertEquals("audio/*", registry.launches[1].second)
    }

    @Test
    fun `document picker falls back to wildcard GetContent when multiple MIME types were requested`() {
        val registry =
            FakeRegistry { contract, _ ->
                if (contract is ActivityResultContracts.OpenDocument) throw ActivityNotFoundException("no SAF")
                null
            }
        lateinit var pick: (Array<String>) -> Unit

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                pick = rememberDocumentPicker(onUnavailable = {}) {}
            }
        }

        compose.runOnIdle { pick(arrayOf("application/zip", "application/octet-stream")) }

        assertEquals("*/*", registry.launches[1].second)
    }

    @Test
    fun `document picker reports unavailable without crashing when both OpenDocument and GetContent are missing`() {
        val registry = FakeRegistry { _, _ -> throw ActivityNotFoundException("no picker") }
        var unavailable = false
        lateinit var pick: (Array<String>) -> Unit

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                pick = rememberDocumentPicker(onUnavailable = { unavailable = true }) {}
            }
        }

        compose.runOnIdle { pick(arrayOf("audio/*")) }

        assertTrue(unavailable)
    }

    @Test
    fun `ADD FILE offers the Media Library when no file picker exists on the device`() {
        val vm = viewModel()
        val registry =
            FakeRegistry { contract, _ ->
                if (contract is ActivityResultContracts.RequestPermission) return@FakeRegistry true
                throw ActivityNotFoundException("no picker")
            }
        lateinit var actions: PlaylistMenuActions

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                actions = rememberPlaylistActions(vm)
            }
        }

        compose.runOnIdle { actions.addFile() }
        compose.waitForIdle()

        val prompt = vm.state.prompt
        assertNotNull("a notice explains why no picker opened", prompt)
        assertEquals("No file picker", prompt!!.title)
        assertEquals("Open Media Library", prompt.confirmLabel)

        compose.runOnIdle { prompt.onConfirm() }
        compose.waitForIdle()

        assertNull(vm.state.prompt)
        assertTrue("confirming opens the Media Library", vm.state.libraryOpen)
    }

    @Test
    fun `ADD DIR falls back to the Media Library on the LISTS tab when no folder picker exists`() {
        val vm = viewModel()
        val registry =
            FakeRegistry { contract, _ ->
                if (contract is ActivityResultContracts.RequestPermission) return@FakeRegistry true
                throw ActivityNotFoundException("no folder picker")
            }
        lateinit var actions: PlaylistMenuActions

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                actions = rememberPlaylistActions(vm)
            }
        }

        compose.runOnIdle { actions.addDir() }
        compose.waitForIdle()

        assertTrue("the Media Library opens instead of crashing", vm.state.libraryOpen)
        assertEquals("opens on LISTS where Folders lives", LibraryOps.Category.LISTS, vm.libraryOps.category)
        assertNull("no blocking error dialog on top of the library", vm.state.prompt)
    }

    @Test
    fun `ADD DIR still falls back cleanly when even the permission activity is missing`() {
        val vm = viewModel()
        val registry = FakeRegistry { _, _ -> throw ActivityNotFoundException("stripped ROM") }
        lateinit var actions: PlaylistMenuActions

        compose.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                actions = rememberPlaylistActions(vm)
            }
        }

        compose.runOnIdle { actions.addDir() }
        compose.waitForIdle()

        assertTrue("falls through to the Media Library instead of crashing", vm.state.libraryOpen)
        assertEquals(LibraryOps.Category.LISTS, vm.libraryOps.category)
    }
}
