// SPDX-License-Identifier: GPL-3.0-or-later

package nl.mattix.alpaca.state

import nl.mattix.alpaca.core.model.EffectSpec
import nl.mattix.alpaca.core.model.RackSlot
import nl.mattix.alpaca.mobile.RackCommand
import nl.mattix.alpaca.mobile.RackEffectVm
import nl.mattix.alpaca.mobile.RackPort

/** Control-thread adapter. No JSON, script evaluation or PCM work on the gesture path. */
internal class AndroidRackPort(
    private val dsp: DspOps,
) : RackPort {
    // Reuse every unchanged slot, including its layout and preset descriptors.
    private data class Entry(
        val spec: EffectSpec,
        val slot: RackSlot,
        val vm: RackEffectVm,
    )

    private val cache = mutableMapOf<String, Entry>()

    override val limiterOn: Boolean get() = dsp.rack.limiter

    // A drag only changes values. Keep the preset tree and unchanged readouts intact.
    private fun Entry.refresh(
        index: Int,
        next: RackSlot,
    ): RackEffectVm {
        val params =
            if (slot.params.values === next.params.values) {
                vm.params
            } else {
                vm.params.mapIndexed { i, param ->
                    val definition = spec.params[i]
                    val value = next.params[definition.id, definition.default]
                    if (value == param.value) param else param.copy(value = value, readout = rackReadout(definition, value))
                }
            }
        return vm.copy(index = index, on = next.enabled, params = params)
    }

    override fun rackEffects(): List<RackEffectVm> {
        val slots = dsp.rack.slots
        if (cache.size > slots.size) cache.keys.retainAll(slots.map { it.pluginId }.toSet())
        return slots.mapIndexedNotNull { index, slot ->
            val id = slot.pluginId
            val spec = dsp.specFor(id) ?: return@mapIndexedNotNull null
            val old = cache[id]
            if (old?.slot === slot && old.spec === spec && old.vm.index == index) {
                old.vm
            } else {
                val model =
                    if (old != null && old.spec === spec) {
                        old.refresh(index, slot)
                    } else {
                        spec.rackModel(slot).copy(
                            index = index,
                            pinned = dsp.pinned(id),
                            hasRemembered = dsp.hasRemembered(id),
                        )
                    }
                cache[id] = Entry(spec, slot, model)
                model
            }
        }
    }

    override fun dispatch(command: RackCommand): Boolean {
        if (!dsp.available) return false
        return when (command) {
            is RackCommand.Limiter -> {
                dsp.setLimiter(command.on)
                true
            }

            is RackCommand.Enable -> {
                withSlot(command.id) { dsp.setEnabled(command.id, command.on) }
            }

            is RackCommand.Reset -> {
                withSlot(command.id) { dsp.reset(command.id) }
            }

            is RackCommand.Set -> {
                set(command)
            }

            is RackCommand.Move -> {
                move(command)
            }

            is RackCommand.Preset -> {
                preset(command)
            }
        }
    }

    private inline fun withSlot(
        id: String,
        edit: () -> Unit,
    ): Boolean {
        if (dsp.rack[id] == null) return false
        edit()
        return true
    }

    private fun preset(edit: RackCommand.Preset): Boolean {
        if (dsp.rack[edit.id] == null) return false
        val spec = dsp.specFor(edit.id) ?: return false
        val preset = spec.presets.firstOrNull { it.name == edit.name } ?: return false
        dsp.apply(edit.id, preset.values)
        return true
    }

    private fun set(edit: RackCommand.Set): Boolean {
        val param = dsp.specFor(edit.id)?.params?.firstOrNull { it.id == edit.param } ?: return false
        val value = edit.value
        val valid =
            when {
                param.isChoice -> value in param.choices.orEmpty().values
                param.toggle -> value == 0f || value == 1f
                else -> value in param.min..param.max
            }
        if (!value.isFinite() || !valid) return false
        val slot = dsp.rack[edit.id] ?: return false
        if (slot.params[param.id, param.default] != value) {
            dsp.setValue(edit.id, edit.param, value)
        }
        return true
    }

    private fun move(edit: RackCommand.Move): Boolean {
        if (dsp.pinned(edit.id) || dsp.pinned(edit.target) || dsp.rack[edit.id] == null) return false
        val to = dsp.rack.slots.indexOfFirst { it.pluginId == edit.target }
        if (to < 0) return false
        dsp.moveTo(edit.id, to)
        return true
    }
}
