// SPDX-License-Identifier: GPL-3.0-or-later
//
// macOS CAMetalLayer surface host for Alpaca's desktop shell (`apps/desktop`).
// Replaces deprecated macOS OpenGL (glutin / NSOpenGL) so unmodified libprojectM 4.1.8
// renders natively on Apple Metal inside either the skin's visualizer window or the
// standalone Milkdrop window.

#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>

#include "alpaca_milkdrop_metal.h"

#include <algorithm>
#include <cstdint>
#include <cstring>

struct AlpacaMacMetalSurface {
    id<MTLDevice> device = nil;
    id<MTLCommandQueue> queue = nil;
    CAMetalLayer* layer = nil;
    id<CAMetalDrawable> drawable = nil;
    id<MTLCommandBuffer> cmdBuf = nil;
    uint32_t width = 1;
    uint32_t height = 1;
};

static void configureLayerOnView(AlpacaMacMetalSurface* s, void* ns_view, uint32_t width, uint32_t height) {
    NSView* view = (__bridge NSView*)ns_view;
    if (!view || !s || !s->layer) return;

    s->width = std::max<uint32_t>(1, width);
    s->height = std::max<uint32_t>(1, height);
    s->layer.drawableSize = CGSizeMake(static_cast<CGFloat>(s->width), static_cast<CGFloat>(s->height));
    s->layer.contentsScale = 1.0;

    view.wantsLayer = YES;
    view.layer = s->layer;
}

extern "C" void* alpaca_metal_macos_create_surface(void* ns_view, uint32_t width, uint32_t height) {
    @autoreleasepool {
        if (!ns_view) return nullptr;
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        if (!device) return nullptr;
        id<MTLCommandQueue> queue = [device newCommandQueue];
        if (!queue) return nullptr;

        alpaca_metal_set_device((__bridge void*)device);

        auto* s = new AlpacaMacMetalSurface();
        s->device = device;
        s->queue = queue;

        CAMetalLayer* layer = [CAMetalLayer layer];
        layer.device = device;
        layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
        // Keep framebufferOnly = NO so `--dump` can read back the rendered drawable via blit/getBytes.
        layer.framebufferOnly = NO;
        layer.opaque = YES;
        layer.displaySyncEnabled = NO;
        layer.contentsScale = 1.0;
        s->layer = layer;

        configureLayerOnView(s, ns_view, width, height);
        return s;
    }
}

extern "C" void alpaca_metal_macos_attach(void* surface, void* ns_view, uint32_t width, uint32_t height) {
    @autoreleasepool {
        if (!surface || !ns_view) return;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        s->drawable = nil;
        s->cmdBuf = nil;
        configureLayerOnView(s, ns_view, width, height);
    }
}

extern "C" void alpaca_metal_macos_resize(void* surface, uint32_t width, uint32_t height) {
    @autoreleasepool {
        if (!surface) return;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        uint32_t w = std::max<uint32_t>(1, width);
        uint32_t h = std::max<uint32_t>(1, height);
        if (s->width == w && s->height == h) return;
        s->width = w;
        s->height = h;
        if (s->layer) {
            s->layer.drawableSize = CGSizeMake(static_cast<CGFloat>(w), static_cast<CGFloat>(h));
        }
    }
}

extern "C" bool alpaca_metal_macos_begin_frame(void* surface, uint32_t width, uint32_t height) {
    @autoreleasepool {
        if (!surface) return false;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        if (!s->layer || !s->queue) return false;

        uint32_t w = std::max<uint32_t>(1, width);
        uint32_t h = std::max<uint32_t>(1, height);
        if (s->width != w || s->height != h) {
            s->width = w;
            s->height = h;
            s->layer.drawableSize = CGSizeMake(static_cast<CGFloat>(w), static_cast<CGFloat>(h));
        }

        id<CAMetalDrawable> drawable = [s->layer nextDrawable];
        if (!drawable || !drawable.texture) return false;

        id<MTLCommandBuffer> cmdBuf = [s->queue commandBuffer];
        if (!cmdBuf) return false;

        s->drawable = drawable;
        s->cmdBuf = cmdBuf;

        alpaca_metal_begin_frame(
            (__bridge void*)cmdBuf,
            (__bridge void*)drawable.texture,
            static_cast<int32_t>(drawable.texture.width),
            static_cast<int32_t>(drawable.texture.height)
        );
        return true;
    }
}

extern "C" void alpaca_metal_macos_present(void* surface) {
    @autoreleasepool {
        if (!surface) return;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        alpaca_metal_end_frame();
        if (s->cmdBuf && s->drawable) {
            [s->cmdBuf presentDrawable:s->drawable];
            [s->cmdBuf commit];
        }
        s->drawable = nil;
        s->cmdBuf = nil;
    }
}

extern "C" bool alpaca_metal_macos_present_and_read_bgra(
    void* surface,
    uint32_t* out_bgra,
    uint32_t width,
    uint32_t height
) {
    @autoreleasepool {
        if (!surface || !out_bgra || width == 0 || height == 0) return false;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        alpaca_metal_end_frame();
        if (!s->cmdBuf || !s->drawable || !s->drawable.texture) {
            s->drawable = nil;
            s->cmdBuf = nil;
            return false;
        }

        id<MTLTexture> src = s->drawable.texture;
        NSUInteger copyW = std::min<NSUInteger>(src.width, width);
        NSUInteger copyH = std::min<NSUInteger>(src.height, height);

        MTLTextureDescriptor* desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                        width:copyW
                                                                                       height:copyH
                                                                                    mipmapped:NO];
        desc.usage = MTLTextureUsageShaderRead;
        desc.storageMode = s->device.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
        id<MTLTexture> staging = [s->device newTextureWithDescriptor:desc];

        id<MTLBlitCommandEncoder> blit = [s->cmdBuf blitCommandEncoder];
        [blit copyFromTexture:src
                  sourceSlice:0
                  sourceLevel:0
                 sourceOrigin:MTLOriginMake(0, 0, 0)
                   sourceSize:MTLSizeMake(copyW, copyH, 1)
                    toTexture:staging
             destinationSlice:0
             destinationLevel:0
            destinationOrigin:MTLOriginMake(0, 0, 0)];
        if (desc.storageMode == MTLStorageModeManaged) {
            [blit synchronizeResource:staging];
        }
        [blit endEncoding];

        [s->cmdBuf presentDrawable:s->drawable];
        [s->cmdBuf commit];
        [s->cmdBuf waitUntilCompleted];

        std::memset(out_bgra, 0, static_cast<size_t>(width) * static_cast<size_t>(height) * sizeof(uint32_t));
        [staging getBytes:out_bgra
              bytesPerRow:static_cast<NSUInteger>(width) * sizeof(uint32_t)
               fromRegion:MTLRegionMake2D(0, 0, copyW, copyH)
              mipmapLevel:0];

        size_t total = static_cast<size_t>(width) * static_cast<size_t>(height);
        for (size_t i = 0; i < total; ++i) {
            out_bgra[i] |= 0xFF000000u;
        }

        s->drawable = nil;
        s->cmdBuf = nil;
        return true;
    }
}

extern "C" void alpaca_metal_macos_destroy_surface(void* surface) {
    @autoreleasepool {
        if (!surface) return;
        auto* s = static_cast<AlpacaMacMetalSurface*>(surface);
        s->drawable = nil;
        s->cmdBuf = nil;
        s->layer = nil;
        s->queue = nil;
        s->device = nil;
        delete s;
    }
}
