// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef ALPACA_MILKDROP_METAL_H
#define ALPACA_MILKDROP_METAL_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Initializes the Metal GL-67 context with an `id<MTLDevice>` (bridged as `void*`).
void alpaca_metal_set_device(void* mtl_device);

/// Begins a Metal Milkdrop frame targeting `mtl_target_texture` (`id<MTLTexture>`) on `mtl_command_buffer`.
void alpaca_metal_begin_frame(
    void* mtl_command_buffer,
    void* mtl_target_texture,
    int32_t width,
    int32_t height
);

/// Ends the active Metal render encoder for the current frame.
void alpaca_metal_end_frame(void);

/// Creates a `projectM` Milkdrop instance backed by Metal on `mtl_device`.
void* alpaca_milkdrop_create(void* mtl_device, int32_t width, int32_t height);

/// Destroys a `projectM` instance created by `alpaca_milkdrop_create`.
void alpaca_milkdrop_destroy(void* handle);

/// Resizes the Milkdrop viewport and internal render targets.
void alpaca_milkdrop_resize(void* handle, int32_t width, int32_t height);

/// Feeds interleaved stereo float PCM samples (`frames * 2` floats) to `projectM`.
void alpaca_milkdrop_add_pcm(void* handle, const float* interleaved_stereo, uint32_t frames);

/// Drains live stereo PCM samples from `core/mobile`'s audio output ring into `projectM`.
/// Returns the number of stereo frames fed.
uint32_t alpaca_milkdrop_feed_core_audio(void* handle);

/// Loads a `.milk` preset from raw UTF-8 text (`smooth` enables crossfade transition).
void alpaca_milkdrop_load_preset_data(void* handle, const char* preset_data, bool smooth);

/// Loads a `.milk` preset from a file path or `idle://` URL (`smooth` enables crossfade transition).
void alpaca_milkdrop_load_preset_file(void* handle, const char* filename, bool smooth);

/// Renders one Milkdrop frame onto `mtl_target_texture` using `mtl_command_buffer`.
void alpaca_milkdrop_render_frame(
    void* handle,
    void* mtl_command_buffer,
    void* mtl_target_texture,
    int32_t width,
    int32_t height
);

#ifdef __cplusplus
}
#endif

#endif /* ALPACA_MILKDROP_METAL_H */
