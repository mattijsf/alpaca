/* SPDX-License-Identifier: GPL-3.0-or-later */
#ifndef ALPACA_AVS_EEL_H
#define ALPACA_AVS_EEL_H

#include <stdint.h>

#define ALPACA_AVS_EEL_SAMPLES 576

struct alpaca_avs_eel_audio {
    int32_t waveform[ALPACA_AVS_EEL_SAMPLES];
    int32_t spectrum[ALPACA_AVS_EEL_SAMPLES];
};

typedef void (*alpaca_avs_lock_fn)(void);
typedef const struct alpaca_avs_eel_audio* (*alpaca_avs_audio_fn)(void);
typedef double (*alpaca_avs_time_fn)(void);

void alpaca_avs_eel_register_host(
    alpaca_avs_lock_fn lock_fn,
    alpaca_avs_lock_fn unlock_fn,
    alpaca_avs_audio_fn audio_fn,
    alpaca_avs_time_fn time_fn
);

void* alpaca_avs_eel_mem_create(void);
void alpaca_avs_eel_mem_destroy(void* buffer);

void* alpaca_avs_eel_context_create(void* global_mem, double* global_vars_100);
void alpaca_avs_eel_context_destroy(void* ctx);
void alpaca_avs_eel_context_reset_variables(void* ctx);
void alpaca_avs_eel_context_free_memory(void* ctx);
double* alpaca_avs_eel_register_variable(void* ctx, const char* name);

void* alpaca_avs_eel_code_compile(void* ctx, const char* source);
void alpaca_avs_eel_code_destroy(void* code);
double alpaca_avs_eel_code_execute(void* code);
const char* alpaca_avs_eel_get_error(void* ctx, int* line, int* column);

#endif /* ALPACA_AVS_EEL_H */
