// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.ui.prefs

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.height
import com.github.takahirom.roborazzi.ExperimentalRoborazziApi
import com.github.takahirom.roborazzi.RoborazziOptions
import com.github.takahirom.roborazzi.RoborazziTaskType
import com.github.takahirom.roborazzi.captureRoboImage
import nl.mattix.alpaca.core.model.EffectSpec
import nl.mattix.alpaca.core.model.ParamSpec
import nl.mattix.alpaca.core.model.Preset
import nl.mattix.alpaca.core.model.RackSlot
import nl.mattix.alpaca.core.model.UiNode
import nl.mattix.alpaca.mobile.AlpacaEffectControls
import nl.mattix.alpaca.mobile.AlpacaMobileTheme
import nl.mattix.alpaca.mobile.LocalAlpacaPalette
import nl.mattix.alpaca.mobile.RackParamVm
import nl.mattix.alpaca.mobile.rackFaderCompactReadout
import nl.mattix.alpaca.mobile.rackFaderScaleTicks
import nl.mattix.alpaca.mobile.rackNormToParam
import nl.mattix.alpaca.mobile.rackParamToNorm
import nl.mattix.alpaca.mobile.rackSnapToDetent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import kotlin.math.abs
import kotlin.math.sqrt

/**
 * Shared mobile Rackkit controls (`mobile/shared-ui` [AlpacaEffectControls]) exercised through
 * Android's [toRackEffectVm] adapter on complex layouts such as the 24-band graphic EQ.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w411dp-h891dp-xhdpi")
class RackControlsTest {
    @get:Rule
    val compose = createComposeRule()

    @Test
    fun `logarithmic taper and bipolar detent math round-trip cleanly`() {
        val logFreq =
            RackParamVm(
                index = 0,
                id = "hpf_freq",
                name = "Low-Cut Freq",
                kind = "number",
                min = 15f,
                max = 120f,
                default = 30f,
                value = 30f,
                readout = "30 Hz",
                unit = "hz",
                taper = "log",
            )
        val mid = rackNormToParam(logFreq, 0.5f)
        assertEquals(sqrt(15f * 120f), mid, 0.05f)
        assertEquals(0.5f, rackParamToNorm(logFreq, mid), 1e-4f)

        val band =
            RackParamVm(
                index = 1,
                id = "b01",
                name = "25",
                kind = "number",
                min = -12f,
                max = 12f,
                default = 0f,
                value = 0f,
                readout = "0.0 dB",
                unit = "db",
            )
        assertEquals("near-zero snaps to 0 dB", 0f, rackSnapToDetent(band, 0.3f), 0f)
        assertEquals("outside detent stays put", 3.5f, rackSnapToDetent(band, 3.5f), 0f)
        assertEquals("+3.5", rackFaderCompactReadout(band, 3.5f))
        assertEquals("0.0", rackFaderCompactReadout(band, -0.02f))
        assertEquals("-6.0", rackFaderCompactReadout(band, -6f))
        assertEquals(listOf("+12", "+6", "0", "-6", "-12"), rackFaderScaleTicks(band).map { it.second })
    }

    @Test
    fun `eq 24 fader bank, collapsible groups, log slider, and long choices work on phone`() {
        val spec = eq24Spec()
        var latestSlot by mutableStateOf(phoneEq24Slot(spec.id))

        compose.setContent {
            PhoneEq24Host(spec = spec, slot = latestSlot, onSlotChange = { latestSlot = it })
        }

        maybeDump("mobile-eq24-phone.png")

        // All 24 faders exist in the horizontally scrollable bank, and setting one reaches the slot.
        compose.onNodeWithTag("dsp.${spec.id}.fader.b01", useUnmergedTree = true).assertExists()
        compose.onNodeWithTag("dsp.${spec.id}.fader.b24", useUnmergedTree = true).assertExists()
        compose
            .onNodeWithTag("dsp.${spec.id}.fader.b01", useUnmergedTree = true)
            .performSemanticsAction(SemanticsActions.SetProgress) { it(6.0f) }
        compose.waitForIdle()
        assertEquals(6.0f, latestSlot.params["b01", 0f], 1e-3f)

        // Low-Cut starts collapsed and off; toggling its header switch ON auto-expands it.
        compose.onAllNodesWithTag("dsp.${spec.id}.knob.hpf_freq", useUnmergedTree = true).let { nodes ->
            assertEquals("collapsed group hides its slider initially", 0, nodes.fetchSemanticsNodes().size)
        }
        compose
            .onNodeWithTag("dsp.${spec.id}.toggle.hpf_on", useUnmergedTree = true)
            .performScrollTo()
            .performClick()
        compose.waitForIdle()
        assertEquals(1f, latestSlot.params["hpf_on", 0f], 0f)
        compose
            .onNodeWithTag("dsp.${spec.id}.knob.hpf_freq", useUnmergedTree = true)
            .performScrollTo()
            .assertIsDisplayed()
            .assertIsEnabled()

        // Touching the midpoint of a log-taper slider lands near the geometric mean (~42.4 Hz),
        // not the linear midpoint (67.5 Hz).
        compose.onNodeWithTag("dsp.${spec.id}.knob.hpf_freq", useUnmergedTree = true).performTouchInput {
            down(Offset(width / 2f, height / 2f))
            up()
        }
        compose.waitForIdle()
        val midFreq = latestSlot.params["hpf_freq", 0f]
        val expectedGeoMean = sqrt(15f * 120f)
        assertTrue(
            "expected log midpoint near $expectedGeoMean Hz, got $midFreq Hz",
            abs(midFreq - expectedGeoMean) < 4f,
        )

        // Collapsing Master & Voicing hides its children; expanding restores them.
        compose
            .onNodeWithTag("dsp.${spec.id}.group.Master & Voicing.collapse", useUnmergedTree = true)
            .performScrollTo()
            .performClick()
        compose.waitForIdle()
        assertEquals(
            0,
            compose
                .onAllNodesWithTag("dsp.${spec.id}.choice.accurate (flat-sum)", useUnmergedTree = true)
                .fetchSemanticsNodes()
                .size,
        )
        compose
            .onNodeWithTag("dsp.${spec.id}.group.Master & Voicing.collapse", useUnmergedTree = true)
            .performScrollTo()
            .performClick()
        compose.waitForIdle()

        // Long choice labels render in a stacked radio list and never clip off-screen.
        val voicing =
            compose
                .onNodeWithTag("dsp.${spec.id}.choice.proportional-q (console)", useUnmergedTree = true)
                .performScrollTo()
        voicing.assertIsDisplayed()
        voicing.performClick()
        compose.waitForIdle()
        assertEquals(1f, latestSlot.params["mode", -1f], 1e-4f)

        // On compact phone width, Low-Cut and High-Cut stack vertically (High-Cut below Low-Cut).
        val lowBounds =
            compose
                .onNodeWithTag("dsp.${spec.id}.group.Low-Cut (24 dB/oct)", useUnmergedTree = true)
                .getUnclippedBoundsInRoot()
        val highBounds =
            compose
                .onNodeWithTag("dsp.${spec.id}.group.High-Cut (12 dB/oct)", useUnmergedTree = true)
                .getUnclippedBoundsInRoot()
        assertTrue(
            "expected Low-Cut above High-Cut on compact phone width: low=$lowBounds high=$highBounds",
            highBounds.top >= lowBounds.bottom - 1.dp,
        )

        // High-Cut switch is still off, so expanding it keeps its slider disabled.
        compose
            .onNodeWithTag("dsp.${spec.id}.group.High-Cut (12 dB/oct).collapse", useUnmergedTree = true)
            .performScrollTo()
            .performClick()
        compose.waitForIdle()
        compose
            .onNodeWithTag("dsp.${spec.id}.knob.lpf_freq", useUnmergedTree = true)
            .performScrollTo()
            .assertIsNotEnabled()
    }

    private fun phoneEq24Slot(pluginId: String) =
        RackSlot(
            pluginId = pluginId,
            enabled = true,
            params =
                nl.mattix.alpaca.core.model.ParamValues(
                    mapOf(
                        "b01" to -2.5f,
                        "b02" to 1.5f,
                        "b03" to 3.5f,
                        "b04" to 2.0f,
                        "b06" to -3.0f,
                        "b12" to 4.5f,
                    ),
                ),
        )

    @androidx.compose.runtime.Composable
    private fun PhoneEq24Host(
        spec: EffectSpec,
        slot: RackSlot,
        onSlotChange: (RackSlot) -> Unit,
    ) {
        AlpacaMobileTheme(darkTheme = true) {
            val palette = LocalAlpacaPalette.current
            Box(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .background(palette.card)
                        .verticalScroll(rememberScrollState())
                        .padding(14.dp),
            ) {
                AlpacaEffectControls(
                    effect = spec.toRackEffectVm(slot),
                    onParamChange = { paramIndex, value ->
                        val param = spec.params[paramIndex]
                        onSlotChange(slot.copy(params = slot.params.with(param.id, value)))
                    },
                    onApplyPreset = { presetIndex ->
                        val preset = spec.presets[presetIndex]
                        var next = slot.params
                        preset.values.forEach { (k, v) -> next = next.with(k, v) }
                        onSlotChange(slot.copy(params = next))
                    },
                )
            }
        }
    }

    @Test
    @Config(sdk = [35], qualifiers = "w720dp-h900dp-xhdpi")
    fun `side-by-side filter groups sit in one row on tablet width`() {
        val spec = eq24Spec()
        val slot =
            RackSlot(
                pluginId = spec.id,
                enabled = true,
                params =
                    nl.mattix.alpaca.core.model.ParamValues(
                        mapOf(
                            "b01" to -2.0f,
                            "b03" to 3.5f,
                            "b08" to -1.5f,
                            "b15" to 2.5f,
                            "hpf_on" to 1f,
                            "lpf_on" to 1f,
                        ),
                    ),
            )
        compose.setContent {
            AlpacaMobileTheme(darkTheme = true) {
                val palette = LocalAlpacaPalette.current
                Box(
                    modifier =
                        Modifier
                            .width(680.dp)
                            .background(palette.card)
                            .verticalScroll(rememberScrollState())
                            .padding(16.dp),
                ) {
                    val vm = remember { spec.toRackEffectVm(slot) }
                    AlpacaEffectControls(
                        effect = vm,
                        onParamChange = { _, _ -> },
                        onApplyPreset = {},
                    )
                }
            }
        }

        maybeDump("mobile-eq24-tablet.png")

        val lowBounds =
            compose
                .onNodeWithTag("dsp.${spec.id}.group.Low-Cut (24 dB/oct)", useUnmergedTree = true)
                .getUnclippedBoundsInRoot()
        val highBounds =
            compose
                .onNodeWithTag("dsp.${spec.id}.group.High-Cut (12 dB/oct)", useUnmergedTree = true)
                .getUnclippedBoundsInRoot()

        assertTrue(
            "expected High-Cut to the right of Low-Cut on tablet width: low=$lowBounds high=$highBounds",
            highBounds.left >= lowBounds.right,
        )
        assertTrue(
            "expected Low-Cut and High-Cut aligned on same row: low=$lowBounds high=$highBounds",
            abs((lowBounds.top - highBounds.top).value) < 4f,
        )
        assertTrue("expected non-zero card height", lowBounds.height > 20.dp)
        compose.onNodeWithText("Master & Voicing").performScrollTo().assertIsDisplayed()
    }

    @OptIn(ExperimentalRoborazziApi::class)
    private fun maybeDump(filename: String) {
        val dir = System.getenv("DUMP_EQ24_MOBILE")?.takeIf { it.isNotBlank() } ?: return
        val outDir = File(dir).apply { mkdirs() }
        compose.onRoot().captureRoboImage(
            filePath = File(outDir, filename).absolutePath,
            roborazziOptions = RoborazziOptions(taskType = RoborazziTaskType.Record),
        )
    }

    private fun eq24Spec(): EffectSpec {
        val bandLabels =
            listOf(
                "25",
                "33",
                "44",
                "59",
                "79",
                "105",
                "140",
                "185",
                "250",
                "330",
                "440",
                "585",
                "780",
                "1.0k",
                "1.4k",
                "1.8k",
                "2.5k",
                "3.3k",
                "4.4k",
                "5.8k",
                "7.7k",
                "10k",
                "13.5k",
                "18k",
            )
        val params = eq24CoreParams() + eq24BandParams(bandLabels)
        val firstBandIdx = params.size - bandLabels.size
        return EffectSpec(
            id = "nl.mattix.rackkit.eq_24",
            name = "24-Band EQ",
            params = params,
            ui = eq24Ui(bandLabels, firstBandIdx),
            presets =
                listOf(
                    Preset("Flat", mapOf("b01" to 0f, "b12" to 0f)),
                    Preset("Mastering Polish", mapOf("b01" to -0.5f, "b03" to 1.0f)),
                ),
        )
    }

    private fun eq24CoreParams(): List<ParamSpec> =
        listOf(
            ParamSpec(
                id = "scale",
                name = "EQ Scale",
                min = 0f,
                max = 2f,
                default = 1f,
                unit = "pc",
                displayScale = 100f,
                displayDecimals = 0,
                displayZero = "FLAT",
            ),
            ParamSpec(
                id = "mode",
                name = "Filter Voicing",
                min = 0f,
                max = 2f,
                default = 0f,
                choices =
                    linkedMapOf(
                        "Accurate (Flat-Sum)" to 0f,
                        "Proportional-Q (Console)" to 1f,
                        "Surgical (Tight-Q)" to 2f,
                    ),
            ),
            ParamSpec(
                id = "q_scale",
                name = "Q Focus",
                min = 0.7f,
                max = 1.8f,
                default = 1f,
                unit = "coef",
                displayDecimals = 2,
                taper = ParamSpec.Taper.LOG,
            ),
            ParamSpec(id = "hpf_on", name = "Low-Cut", default = 0f, toggle = true),
            ParamSpec(
                id = "hpf_freq",
                name = "Low-Cut Freq",
                min = 15f,
                max = 120f,
                default = 30f,
                unit = "hz",
                displayDecimals = 0,
                taper = ParamSpec.Taper.LOG,
            ),
            ParamSpec(id = "lpf_on", name = "High-Cut", default = 0f, toggle = true),
            ParamSpec(
                id = "lpf_freq",
                name = "High-Cut Freq",
                min = 6000f,
                max = 20000f,
                default = 18000f,
                unit = "hz",
                displayDecimals = 0,
                taper = ParamSpec.Taper.LOG,
            ),
        )

    private fun eq24BandParams(bandLabels: List<String>): List<ParamSpec> =
        bandLabels.mapIndexed { i, label ->
            val id = "b" + (i + 1).toString().padStart(2, '0')
            ParamSpec(
                id = id,
                name = "$label Hz",
                min = -12f,
                max = 12f,
                default = 0f,
                unit = "db",
                displayDecimals = 1,
            )
        }

    private fun eq24Ui(
        bandLabels: List<String>,
        firstBandIdx: Int,
    ): List<UiNode> {
        val faderNodes =
            bandLabels.mapIndexed { i, label ->
                UiNode.Control(firstBandIdx + i, UiNode.Kind.FADER, label = label)
            }
        return listOf(
            UiNode.Group(
                name = "24-Band Graphic EQ",
                items = listOf(UiNode.Row(items = faderNodes, help = "Drag vertically to adjust bands.")),
            ),
            UiNode.Row(
                items =
                    listOf(
                        UiNode.Group(
                            name = "Low-Cut (24 dB/oct)",
                            items = listOf(UiNode.Control(4, UiNode.Kind.SLIDER)),
                            enabledBy = 3,
                            collapsed = true,
                        ),
                        UiNode.Group(
                            name = "High-Cut (12 dB/oct)",
                            items = listOf(UiNode.Control(6, UiNode.Kind.SLIDER)),
                            enabledBy = 5,
                            collapsed = true,
                        ),
                    ),
            ),
            UiNode.Group(
                name = "Master & Voicing",
                items =
                    listOf(
                        UiNode.Control(0, UiNode.Kind.SLIDER),
                        UiNode.Control(1, UiNode.Kind.CHOICE),
                        UiNode.Control(2, UiNode.Kind.SLIDER),
                    ),
            ),
        )
    }
}
