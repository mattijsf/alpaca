/* SPDX-License-Identifier: GPL-3.0-or-later */
/*
 * C11 bridge between core/avs and projectm-eval (MIT; see NOTICE.md).
 *
 * Registers the five ns-eel functions AVS adds (getosc, getspec, gettime,
 * getkbmouse, setmousepos) into each context's function list, matching
 * vis_avs avs_eelif.cpp (BSD 3-clause; see NOTICE.md). Audio samples,
 * monotonic time, and memory-allocation locking come from Rust callbacks so
 * parallel tests and separate engines on different threads never race.
 */

#include "avs_eel.h"

#include <projectm-eval.h>
#include <CompilerTypes.h>

#include <stdlib.h>
#include <string.h>

static alpaca_avs_lock_fn g_lock_fn = NULL;
static alpaca_avs_lock_fn g_unlock_fn = NULL;
static alpaca_avs_audio_fn g_audio_fn = NULL;
static alpaca_avs_time_fn g_time_fn = NULL;

static const struct alpaca_avs_eel_audio g_silent_audio = { { 0 }, { 0 } };

static char* dup_str(const char* src)
{
    size_t len = strlen(src) + 1;
    char* copy = (char*)malloc(len);
    if (copy != NULL) {
        memcpy(copy, src, len);
    }
    return copy;
}

static PRJM_EVAL_F eval_arg(struct prjm_eval_exptreenode* node, int index)
{
    PRJM_EVAL_F value = 0.0;
    PRJM_EVAL_F* result = &value;
    node->args[index]->func(node->args[index], &result);
    return *result;
}

/*
 * Transcribed from vis_avs avs_eelif.cpp getvis: the mean of `width` samples
 * around `band`, both as fractions of the 576-sample window, scaled so full
 * deflection is 1.0.
 */
static PRJM_EVAL_F mean_of(
    const int32_t* samples,
    PRJM_EVAL_F band,
    PRJM_EVAL_F width,
    PRJM_EVAL_F channel
) {
    const int which = (int)(channel + 0.5);
    if (which != 0 && which != 1 && which != 2) {
        return 0.0;
    }
    int at = (int)(band * ALPACA_AVS_EEL_SAMPLES);
    int count = (int)(width * ALPACA_AVS_EEL_SAMPLES);
    if (count < 1) {
        count = 1;
    }
    at -= count / 2;
    if (at < 0) {
        count += at;
        at = 0;
    }
    if (at > ALPACA_AVS_EEL_SAMPLES - 1) {
        at = ALPACA_AVS_EEL_SAMPLES - 1;
    }
    if (at + count > ALPACA_AVS_EEL_SAMPLES) {
        count = ALPACA_AVS_EEL_SAMPLES - at;
    }
    if (count < 1) {
        return 0.0;
    }
    int32_t sum = 0;
    for (int i = 0; i < count; i++) {
        sum += samples[at + i];
    }
    return (PRJM_EVAL_F)sum / ((PRJM_EVAL_F)count * 127.5);
}

static const struct alpaca_avs_eel_audio* current_audio(void)
{
    if (g_audio_fn != NULL) {
        const struct alpaca_avs_eel_audio* ptr = g_audio_fn();
        if (ptr != NULL) {
            return ptr;
        }
    }
    return &g_silent_audio;
}

static void avs_get_osc(struct prjm_eval_exptreenode* node, PRJM_EVAL_F** result)
{
    PRJM_EVAL_F band = eval_arg(node, 0);
    PRJM_EVAL_F width = eval_arg(node, 1);
    PRJM_EVAL_F channel = eval_arg(node, 2);
    **result = mean_of(current_audio()->waveform, band, width, channel);
}

static void avs_get_spec(struct prjm_eval_exptreenode* node, PRJM_EVAL_F** result)
{
    PRJM_EVAL_F band = eval_arg(node, 0);
    PRJM_EVAL_F width = eval_arg(node, 1);
    PRJM_EVAL_F channel = eval_arg(node, 2);
    **result = mean_of(current_audio()->spectrum, band, width, channel) * 0.5;
}

static void avs_get_time(struct prjm_eval_exptreenode* node, PRJM_EVAL_F** result)
{
    const PRJM_EVAL_F since = eval_arg(node, 0);
    if ((since > -1.001 && since < -0.999) || (since > -2.001 && since < -1.999)) {
        **result = 0.0;
        return;
    }
    const double now = g_time_fn != NULL ? g_time_fn() : 0.0;
    **result = (PRJM_EVAL_F)(now - (double)since);
}

static void avs_get_kb_mouse(struct prjm_eval_exptreenode* node, PRJM_EVAL_F** result)
{
    (void)eval_arg(node, 0);
    **result = 0.0;
}

static void avs_set_mouse_pos(struct prjm_eval_exptreenode* node, PRJM_EVAL_F** result)
{
    (void)eval_arg(node, 0);
    (void)eval_arg(node, 1);
    **result = 0.0;
}

static void add_avs_functions(struct projectm_eval_context* context)
{
    struct extra_def {
        const char* name;
        prjm_eval_expr_func_t* func;
        int args;
    };
    static const struct extra_def extras[5] = {
        { "getosc", avs_get_osc, 3 },
        { "getspec", avs_get_spec, 3 },
        { "gettime", avs_get_time, 1 },
        { "getkbmouse", avs_get_kb_mouse, 1 },
        { "setmousepos", avs_set_mouse_pos, 2 },
    };
    for (size_t i = 0; i < 5; i++) {
        prjm_eval_function_list_item_t* item =
            (prjm_eval_function_list_item_t*)malloc(sizeof(prjm_eval_function_list_item_t));
        prjm_eval_function_def_t* def =
            (prjm_eval_function_def_t*)malloc(sizeof(prjm_eval_function_def_t));
        char* name = dup_str(extras[i].name);
        if (item == NULL || def == NULL || name == NULL) {
            free(name);
            free(def);
            free(item);
            return;
        }
        def->name = name;
        def->func = extras[i].func;
        def->arg_count = extras[i].args;
        def->is_const_eval = false;
        def->is_state_changing = false;
        item->function = def;
        item->next = context->functions.first;
        context->functions.first = item;
    }
}

void projectm_eval_memory_host_lock_mutex(void)
{
    if (g_lock_fn != NULL) {
        g_lock_fn();
    }
}

void projectm_eval_memory_host_unlock_mutex(void)
{
    if (g_unlock_fn != NULL) {
        g_unlock_fn();
    }
}

void alpaca_avs_eel_register_host(
    alpaca_avs_lock_fn lock_fn,
    alpaca_avs_lock_fn unlock_fn,
    alpaca_avs_audio_fn audio_fn,
    alpaca_avs_time_fn time_fn
) {
    g_lock_fn = lock_fn;
    g_unlock_fn = unlock_fn;
    g_audio_fn = audio_fn;
    g_time_fn = time_fn;
}

void* alpaca_avs_eel_mem_create(void)
{
    return (void*)projectm_eval_memory_buffer_create();
}

void alpaca_avs_eel_mem_destroy(void* buffer)
{
    if (buffer != NULL) {
        projectm_eval_memory_buffer_destroy((projectm_eval_mem_buffer)buffer);
    }
}

void* alpaca_avs_eel_context_create(void* global_mem, double* global_vars_100)
{
    PRJM_EVAL_F (*vars)[100] = (PRJM_EVAL_F (*)[100])global_vars_100;
    struct projectm_eval_context* ctx =
        projectm_eval_context_create((projectm_eval_mem_buffer)global_mem, vars);
    if (ctx != NULL) {
        add_avs_functions(ctx);
    }
    return (void*)ctx;
}

void alpaca_avs_eel_context_destroy(void* ctx)
{
    if (ctx != NULL) {
        projectm_eval_context_destroy((struct projectm_eval_context*)ctx);
    }
}

void alpaca_avs_eel_context_reset_variables(void* ctx)
{
    if (ctx != NULL) {
        projectm_eval_context_reset_variables((struct projectm_eval_context*)ctx);
    }
}

void alpaca_avs_eel_context_free_memory(void* ctx)
{
    if (ctx != NULL) {
        projectm_eval_context_free_memory((struct projectm_eval_context*)ctx);
    }
}

double* alpaca_avs_eel_register_variable(void* ctx, const char* name)
{
    if (ctx == NULL || name == NULL) {
        return NULL;
    }
    return (double*)projectm_eval_context_register_variable(
        (struct projectm_eval_context*)ctx,
        name
    );
}

void* alpaca_avs_eel_code_compile(void* ctx, const char* source)
{
    if (ctx == NULL || source == NULL) {
        return NULL;
    }
    return (void*)projectm_eval_code_compile((struct projectm_eval_context*)ctx, source);
}

void alpaca_avs_eel_code_destroy(void* code)
{
    if (code != NULL) {
        projectm_eval_code_destroy((struct projectm_eval_code*)code);
    }
}

double alpaca_avs_eel_code_execute(void* code)
{
    if (code == NULL) {
        return 0.0;
    }
    return (double)projectm_eval_code_execute((struct projectm_eval_code*)code);
}

const char* alpaca_avs_eel_get_error(void* ctx, int* line, int* column)
{
    if (ctx == NULL) {
        return NULL;
    }
    return projectm_eval_get_error((struct projectm_eval_context*)ctx, line, column);
}
