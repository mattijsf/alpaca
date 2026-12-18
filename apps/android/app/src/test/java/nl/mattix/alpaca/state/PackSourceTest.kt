// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import nl.mattix.alpaca.backend.pack.PackCard
import nl.mattix.alpaca.backend.pack.PackClient
import nl.mattix.alpaca.core.model.Track
import nl.mattix.alpaca.core.packapi.PackApi
import nl.mattix.alpaca.ui.window.PackExternalSource
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * A source that lives in an app of its own, as the player reaches it.
 *
 * The pack is installed as two components in another package, a service for the
 * bind action and an activity for the settings action. Nothing answers the bind
 * in a test JVM, so the source stays unbound, which is also its state when the
 * app has just started.
 *
 * The source under test names an imaginary service: the pack declares its own
 * scheme and label, and the player has none compiled in.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PackSourceTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    /**
     * The clock the client waits on. The client binds as soon as it is built, and a bind
     * that nothing answers is given up on ten seconds later.
     */
    private val clock = TestCoroutineScheduler()

    /** Where the client runs: on the test's thread, and waiting on [clock]. */
    private val own = UnconfinedTestDispatcher(clock)

    private val scope = CoroutineScope(own)

    private lateinit var subject: PackSource

    @Before
    fun installAPackThatAnswersNothing() {
        val packages = shadowOf(app.packageManager)
        val service = ComponentName(PACK, "$PACK.PackService")
        packages.addServiceIfNotPresent(service)
        packages.addIntentFilterForService(service, IntentFilter(PackApi.ACTION_BIND))
        val settings = ComponentName(PACK, "$PACK.SettingsActivity")
        packages.addActivityIfNotPresent(settings)
        packages.addIntentFilterForActivity(
            settings,
            IntentFilter(PackApi.ACTION_SETTINGS).apply { addCategory(Intent.CATEGORY_DEFAULT) },
        )
        subject =
            PackSource(
                PACK,
                PackClient(app, fromPackage = PACK, scope = scope, io = own),
                // the scheme and label stored from the last time the pack was
                // reached, which a launch uses before anything is bound
                PackCard(scheme = "moose", label = "Moose Music"),
            )
    }

    @After
    fun stopWaitingForThePack() = scope.cancel()

    @Test
    fun `a browsed cover is available outside the library session without a catalog scan`() {
        val browser = PackExternalSource(app, subject)
        val url = "https://example.test/cover.jpg"
        val track = Track("t", "A", "T", 1_000, uri = "moose:track:AbC", artworkUri = url)
        browser.appendTrack(StringBuilder(), track)

        val location = normalizeSourceLocation("source:moose/track:AbC")
        assertEquals(url, PackArtCache.lookup(app, location))
        assertNull(PackArtCache.lookup(app, "moose:track:abc"))
        assertNull(PackArtCache.lookup(app, "other:track:AbC"))
    }

    /**
     * A row's source is read from the scheme of its uri. The pack source's id
     * must equal the one [SourceForRows] reads off its rows.
     */
    @Test
    fun `a row belongs to the source whose scheme it carries`() {
        val row = Track("t", "A", "T", 1_000, uri = "moose:track:track-1")

        assertEquals(subject.source, SourceForRows.of(row))
    }

    /** The id is the scheme in upper case and the label is the pack's. */
    @Test
    fun `the source takes its id and label from the pack`() {
        assertEquals("MOOSE", subject.source.id)
        assertEquals("Moose Music", subject.source.label)
    }

    /**
     * The player opens the source's own settings screen. It resolves the
     * settings action within the pack's package and aims the intent at the
     * activity that answered. No binding is needed.
     */
    @Test
    fun `its settings are the pack's own screen, found by the action a source answers to`() {
        val opens = subject.settings(app)

        assertEquals(PackApi.ACTION_SETTINGS, opens?.action)
        assertEquals(PACK, opens?.component?.packageName ?: opens?.`package`)
    }

    /**
     * Until the pack is bound, the source reports no version, no update
     * address, no skin choice, no browse source and no backend, and does not
     * look signed in.
     */
    @Test
    fun `until the pack answers, the player claims nothing on its behalf`() {
        assertFalse("the source does not look signed in", subject.looksSignedIn(app))
        assertNull("the source reports no version", subject.version)
        assertNull("the source reports no update address", subject.updates)
        assertFalse("the source offers no skin choice", subject.skinnable)
        assertNull(subject.browse(app))
        assertNull(subject.backend(app, scope))
    }

    /** FOLDERS and GENRES are the pack's to offer, in its service's meta-data; a pack that says nothing offers neither. */
    @Test
    fun `folders and genres are offered as the pack's manifest says`() {
        assertEquals(GroupsOffered.NONE, subject.groupsOffered(app))

        val service = app.packageManager.getServiceInfo(ComponentName(PACK, "$PACK.PackService"), PackageManager.GET_META_DATA)
        service.metaData = Bundle().apply { putBoolean(PackApi.META_GENRES, true) }
        shadowOf(app.packageManager).addOrUpdateService(service)

        assertEquals(GroupsOffered(folders = false, genres = true), subject.groupsOffered(app))
    }

    @Test
    fun `only a true flag offers a view`() {
        val meta =
            Bundle().apply {
                putBoolean(PackApi.META_FOLDERS, true)
                putString(PackApi.META_GENRES, "yes")
            }

        assertEquals(GroupsOffered(folders = true, genres = false), groupsFrom(meta))
        assertEquals(GroupsOffered.NONE, groupsFrom(null))
    }

    /**
     * The client gives a bind ten seconds to answer and then lets go of it. Here that wait
     * is on [clock]. On a real clock it would end after this test's application is gone,
     * and the unbind would throw on a thread no test owns.
     */
    @Test
    @Config(application = Application::class)
    fun `the wait for an unanswered bind ends on the test's own clock`() {
        val bindings = shadowOf(app)
        // AlpacaApp starts its own pack discovery on another thread. Only this test's
        // client should bind the fake service and run on the scheduler advanced below.
        val pending = bindings.boundServiceConnections.single()
        assertFalse("the pack is still waiting", pending in bindings.unboundServiceConnections)

        clock.advanceTimeBy(PAST_THE_WAIT_MS)

        assertFalse("the wait has ended", pending in bindings.boundServiceConnections)
        assertEquals("the pack is unbound once", 1, bindings.unboundServiceConnections.count { it === pending })
    }

    private companion object {
        /** An example package name for the pack. */
        const val PACK = "com.example.moose"

        /** Longer than the ten seconds the client gives a bind to answer. */
        const val PAST_THE_WAIT_MS = 11_000L
    }
}
