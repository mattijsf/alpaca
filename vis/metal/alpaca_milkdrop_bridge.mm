// SPDX-License-Identifier: GPL-3.0-or-later
//
// Thin bridge connecting libprojectM 4.1.8 C API to Alpaca's Metal GL-67 context.

#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

#include "alpaca_milkdrop_metal.h"
#include <projectM-4/projectM.h>

#include <algorithm>

struct AlpacaMilkdropInstance {
    projectm_handle pm = nullptr;
    int32_t width = 0;
    int32_t height = 0;
};

extern "C" void* alpaca_milkdrop_create(void* mtl_device, int32_t width, int32_t height) {
    if (!mtl_device) return nullptr;
    alpaca_metal_set_device(mtl_device);

    auto* inst = new AlpacaMilkdropInstance();
    inst->width = std::max(1, width);
    inst->height = std::max(1, height);
    inst->pm = projectm_create();
    if (!inst->pm) {
        delete inst;
        return nullptr;
    }

    projectm_set_window_size(inst->pm, static_cast<size_t>(inst->width), static_cast<size_t>(inst->height));
    projectm_set_fps(inst->pm, 60);
    projectm_set_mesh_size(inst->pm, 48, 32);
    projectm_set_aspect_correction(inst->pm, true);
    projectm_set_preset_locked(inst->pm, false);
    projectm_set_soft_cut_duration(inst->pm, 3.0);
    projectm_set_preset_duration(inst->pm, 25.0);
    return inst;
}

extern "C" void alpaca_milkdrop_destroy(void* handle) {
    if (!handle) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_destroy(inst->pm);
        inst->pm = nullptr;
    }
    delete inst;
}

extern "C" void alpaca_milkdrop_resize(void* handle, int32_t width, int32_t height) {
    if (!handle || width <= 0 || height <= 0) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->width == width && inst->height == height) return;
    inst->width = width;
    inst->height = height;
    if (inst->pm) {
        projectm_set_window_size(inst->pm, static_cast<size_t>(width), static_cast<size_t>(height));
    }
}

extern "C" uint32_t alpaca_mobile_audio_drain_vis(float* out_ptr, uint32_t max_floats);

extern "C" void alpaca_milkdrop_add_pcm(void* handle, const float* interleaved_stereo, uint32_t frames) {
    if (!handle || !interleaved_stereo || frames == 0) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_pcm_add_float(inst->pm, interleaved_stereo, frames, PROJECTM_STEREO);
    }
}

extern "C" uint32_t alpaca_milkdrop_feed_core_audio(void* handle) {
    if (!handle) return 0;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (!inst->pm) return 0;
    float buf[4096];
    uint32_t n = alpaca_mobile_audio_drain_vis(buf, static_cast<uint32_t>(sizeof(buf) / sizeof(buf[0])));
    uint32_t frames = n / 2;
    if (frames > 0) {
        projectm_pcm_add_float(inst->pm, buf, frames, PROJECTM_STEREO);
    }
    return frames;
}

extern "C" void alpaca_milkdrop_load_preset_data(void* handle, const char* preset_data, bool smooth) {
    if (!handle || !preset_data) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_load_preset_data(inst->pm, preset_data, smooth);
    }
}

extern "C" void alpaca_milkdrop_load_preset_file(void* handle, const char* filename, bool smooth) {
    if (!handle || !filename) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_load_preset_file(inst->pm, filename, smooth);
    }
}

extern "C" void alpaca_milkdrop_set_texture_search_paths(
    void* handle,
    const char* const* paths,
    uint32_t count
) {
    if (!handle) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_set_texture_search_paths(
            inst->pm,
            const_cast<const char**>(paths),
            static_cast<size_t>(count)
        );
    }
}

extern "C" void alpaca_milkdrop_set_preset_locked(void* handle, bool locked) {
    if (!handle) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_set_preset_locked(inst->pm, locked);
    }
}

extern "C" void alpaca_milkdrop_set_preset_duration(void* handle, double seconds) {
    if (!handle) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (inst->pm) {
        projectm_set_preset_duration(inst->pm, seconds);
    }
}

extern "C" void alpaca_milkdrop_render_frame(
    void* handle,
    void* mtl_command_buffer,
    void* mtl_target_texture,
    int32_t width,
    int32_t height
) {
    if (!handle || !mtl_command_buffer || !mtl_target_texture || width <= 0 || height <= 0) return;
    auto* inst = static_cast<AlpacaMilkdropInstance*>(handle);
    if (!inst->pm) return;

    if (inst->width != width || inst->height != height) {
        inst->width = width;
        inst->height = height;
        projectm_set_window_size(inst->pm, static_cast<size_t>(width), static_cast<size_t>(height));
    }

    alpaca_metal_begin_frame(mtl_command_buffer, mtl_target_texture, width, height);
    projectm_opengl_render_frame(inst->pm);
    alpaca_metal_end_frame();
}
