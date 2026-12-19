// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.mobile

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Renderer boundary, mirrored in alpaca_player::rack_api. No widget or engine types. */
interface RackPort {
    val limiterOn: Boolean

    fun rackEffects(): List<RackEffectVm>

    /** False for a removed slot, unknown control or invalid value. */
    fun dispatch(command: RackCommand): Boolean
}

/** Use "op" as the JSON discriminator when crossing a process boundary. */
@Serializable
sealed interface RackCommand {
    @Serializable
    @SerialName("enable")
    data class Enable(val id: String, val on: Boolean) : RackCommand

    @Serializable
    @SerialName("set")
    data class Set(val id: String, val param: String, val value: Float) : RackCommand

    @Serializable
    @SerialName("preset")
    data class Preset(val id: String, val name: String) : RackCommand

    @Serializable
    @SerialName("reset")
    data class Reset(val id: String) : RackCommand

    @Serializable
    @SerialName("move")
    data class Move(val id: String, val target: String) : RackCommand

    @Serializable
    @SerialName("limiter")
    data class Limiter(val on: Boolean) : RackCommand
}

/** One named choice inside a [RackParamVm]. */
@Serializable
data class RackChoiceVm(
    val label: String,
    val value: Float,
)

/** One parameter control inside a [RackEffectVm]. */
@Serializable
data class RackParamVm(
    val index: Int,
    val id: String,
    val name: String,
    val kind: String,
    val min: Float,
    val max: Float,
    val default: Float = 0f,
    val value: Float,
    val readout: String,
    val unit: String = "",
    val taper: String = "linear",
    val help: String = "",
    val choices: List<RackChoiceVm> = emptyList(),
    val snap: List<Float> = emptyList(),
)

/** One parameter target inside a [RackPresetVm]. */
@Serializable
data class RackPresetValueVm(
    @SerialName("param_index")
    val paramIndex: Int,
    val value: Float,
)

/** One named preset declared by a Lua DSP plugin. */
@Serializable
data class RackPresetVm(
    val index: Int,
    val name: String,
    val values: List<RackPresetValueVm> = emptyList(),
)

/** Declarative UI layout tree node from a Lua DSP plugin's `ui { }` block. */
@Serializable
data class RackUiNodeVm(
    val type: String,
    val param: Int = -1,
    val label: String? = null,
    val help: String? = null,
    val text: String = "",
    val name: String? = null,
    val items: List<RackUiNodeVm> = emptyList(),
    @SerialName("enabled_by")
    val enabledBy: Int? = null,
    val collapsed: Boolean = false,
)

/** One Lua DSP effect exposed by `core/mobile` (`alpaca-dsp`). */
@Serializable
data class RackEffectVm(
    val index: Int,
    val id: String,
    val name: String,
    val about: String,
    val on: Boolean,
    val pinned: Boolean = false,
    @SerialName("has_remembered")
    val hasRemembered: Boolean = false,
    val params: List<RackParamVm> = emptyList(),
    val presets: List<RackPresetVm> = emptyList(),
    val ui: List<RackUiNodeVm> = emptyList(),
)
