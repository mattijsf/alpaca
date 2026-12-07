// SPDX-License-Identifier: GPL-3.0-or-later
//
// Native Apple Metal backend for the 67 OpenGL 3.3 functions used by libprojectM 4.1.8.
// Translates GLSL programs to MSL via Rust `naga` (alpaca_milkdrop_compile_glsl) and renders
// directly into Metal textures / CAMetalLayer drawables with zero deprecated OpenGL calls.

#include <TargetConditionals.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

#include <OpenGL/gl3.h>
#include "alpaca_milkdrop_metal.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <string>
#include <unordered_map>
#include <vector>

#if TARGET_OS_IPHONE
extern "C" {
char* alpaca_milkdrop_compile_glsl(const char* vert_glsl, const char* frag_glsl);
void alpaca_milkdrop_free_string(char* ptr);
}
#endif

static AlpacaGlslCompileFn g_customCompileFn = nullptr;
static AlpacaGlslFreeFn g_customFreeFn = nullptr;

extern "C" void alpaca_metal_set_glsl_compiler(
    AlpacaGlslCompileFn compile_fn,
    AlpacaGlslFreeFn free_fn
) {
    g_customCompileFn = compile_fn;
    g_customFreeFn = free_fn;
}

namespace {

constexpr int kMaxTextureUnits = 32;
constexpr int kMaxVertexAttribs = 16;
constexpr size_t kRingChunkSize = 4 * 1024 * 1024; // 4 MiB transient vertex/index ring per frame

struct BufferObj {
    std::vector<uint8_t> data;
};

struct VertexAttribState {
    bool enabled = false;
    GLint size = 4;
    GLenum type = GL_FLOAT;
    bool normalized = false;
    GLsizei stride = 0;
    size_t offset = 0;
    GLuint bufferId = 0;
    bool isInteger = false;
};

struct VaoObj {
    VertexAttribState attribs[kMaxVertexAttribs];
    GLuint elementBufferId = 0;
};

struct SamplerParams {
    GLint minFilter = GL_LINEAR;
    GLint magFilter = GL_LINEAR;
    GLint wrapS = GL_REPEAT;
    GLint wrapT = GL_REPEAT;
    GLint wrapR = GL_REPEAT;

    bool operator==(const SamplerParams& o) const {
        return minFilter == o.minFilter && magFilter == o.magFilter &&
               wrapS == o.wrapS && wrapT == o.wrapT && wrapR == o.wrapR;
    }
};

struct TextureObj {
    GLenum target = GL_TEXTURE_2D;
    id<MTLTexture> mtl = nil;
    MTLPixelFormat pixelFormat = MTLPixelFormatRGBA8Unorm;
    int width = 0;
    int height = 0;
    int depth = 1;
    SamplerParams defaultSampler;
};

struct FboObj {
    GLuint colorTex[2] = {0, 0};
    uint32_t drawBuffersMask = 0x1; // bit 0 = att0, bit 1 = att1
};

struct ShaderObj {
    GLenum type = GL_VERTEX_SHADER;
    std::string source;
    bool compiled = false;
};

enum class UniformKind { Value, Sampler2d, Sampler3d };

struct UniformSlot {
    std::string name;
    UniformKind kind = UniformKind::Value;
    int32_t vertOffset = -1;
    int32_t fragOffset = -1;
    uint32_t size = 0;
    uint8_t cols = 1;
    uint8_t rows = 1;
    uint32_t arrayLen = 1;
    uint32_t arrayStride = 0;
    int32_t vertTexSlot = -1;
    int32_t fragTexSlot = -1;
    int32_t samplerUnit = 0;
};

struct ProgramAttr {
    uint32_t location = 0;
    bool isInt = false;
};

struct ProgramObj {
    GLuint vertShader = 0;
    GLuint fragShader = 0;
    bool linked = false;
    std::string infoLog;
    id<MTLFunction> vertFn = nil;
    id<MTLFunction> fragFn = nil;
    std::vector<uint8_t> vertUbo;
    std::vector<uint8_t> fragUbo;
    int32_t yFlipOffset = -1;
    std::vector<UniformSlot> uniforms;
    std::unordered_map<std::string, GLint> uniformMap;
    std::vector<ProgramAttr> vertexAttrs;
};

struct PipelineKey {
    GLuint programId;
    MTLPixelFormat fmt0;
    MTLPixelFormat fmt1;
    bool blendEnabled;
    MTLBlendFactor srcFactor;
    MTLBlendFactor dstFactor;
    uint8_t mask0;
    uint8_t mask1;
    uint64_t vertexHash;

    bool operator==(const PipelineKey& o) const {
        return programId == o.programId && fmt0 == o.fmt0 && fmt1 == o.fmt1 &&
               blendEnabled == o.blendEnabled && srcFactor == o.srcFactor &&
               dstFactor == o.dstFactor && mask0 == o.mask0 && mask1 == o.mask1 &&
               vertexHash == o.vertexHash;
    }
};

struct PipelineKeyHash {
    size_t operator()(const PipelineKey& k) const {
        uint64_t h = 1469598103934665603ULL;
        auto mix = [&](uint64_t v) {
            h ^= v;
            h *= 1099511628211ULL;
        };
        mix(k.programId);
        mix(static_cast<uint64_t>(k.fmt0));
        mix(static_cast<uint64_t>(k.fmt1));
        mix(k.blendEnabled ? 1 : 0);
        mix(static_cast<uint64_t>(k.srcFactor));
        mix(static_cast<uint64_t>(k.dstFactor));
        mix((uint64_t(k.mask0) << 8) | k.mask1);
        mix(k.vertexHash);
        return static_cast<size_t>(h);
    }
};

struct SamplerKeyHash {
    size_t operator()(const SamplerParams& s) const {
        uint64_t h = 1469598103934665603ULL;
        auto mix = [&](uint64_t v) {
            h ^= v;
            h *= 1099511628211ULL;
        };
        mix(static_cast<uint64_t>(s.minFilter));
        mix(static_cast<uint64_t>(s.magFilter));
        mix(static_cast<uint64_t>(s.wrapS));
        mix(static_cast<uint64_t>(s.wrapT));
        mix(static_cast<uint64_t>(s.wrapR));
        return static_cast<size_t>(h);
    }
};

struct RingChunk {
    id<MTLBuffer> buf = nil;
    size_t capacity = 0;
    size_t used = 0;
};

struct MetalGlContext {
    id<MTLDevice> device = nil;
    id<MTLCommandBuffer> cmdBuf = nil;
    id<MTLTexture> targetTex = nil;
    int32_t targetWidth = 0;
    int32_t targetHeight = 0;

    id<MTLRenderCommandEncoder> encoder = nil;
    GLuint encoderFbo = UINT32_MAX;
    MTLPixelFormat encoderFmt0 = MTLPixelFormatInvalid;
    MTLPixelFormat encoderFmt1 = MTLPixelFormatInvalid;
    int32_t encoderWidth = 0;
    int32_t encoderHeight = 0;

    id<MTLTexture> dummyTex2D = nil;
    id<MTLTexture> dummyTex3D = nil;
    id<MTLSamplerState> defaultSamplerState = nil;

    // Transient per-frame upload ring (immutable slices for the command buffer's lifetime)
    std::vector<RingChunk> frameRings;

    GLuint nextId = 1;
    std::unordered_map<GLuint, BufferObj> buffers;
    std::unordered_map<GLuint, VaoObj> vaos;
    std::unordered_map<GLuint, TextureObj> textures;
    std::unordered_map<GLuint, SamplerParams> samplers;
    std::unordered_map<GLuint, FboObj> fbos;
    std::unordered_map<GLuint, ShaderObj> shaders;
    std::unordered_map<GLuint, ProgramObj> programs;
    std::unordered_map<PipelineKey, id<MTLRenderPipelineState>, PipelineKeyHash> pipelineCache;
    std::unordered_map<SamplerParams, id<MTLSamplerState>, SamplerKeyHash> samplerCache;

    // Current GL state
    GLuint boundArrayBuffer = 0;
    GLuint boundVao = 0;
    VaoObj defaultVao;
    GLuint boundDrawFbo = 0;
    GLuint boundReadFbo = 0;
    GLuint activeTexUnit = 0;
    GLuint boundTex2D[kMaxTextureUnits] = {};
    GLuint boundTex3D[kMaxTextureUnits] = {};
    GLuint boundSampler[kMaxTextureUnits] = {};
    GLuint activeProgram = 0;
    bool blendEnabled = false;
    GLenum blendSrc = GL_ONE;
    GLenum blendDst = GL_ZERO;
    uint8_t colorMask[2] = {0xF, 0xF};
    GLint vpX = 0, vpY = 0;
    GLsizei vpW = 0, vpH = 0;
    float constantAttribs[kMaxVertexAttribs][4] = {};

    MetalGlContext() {
        for (int i = 0; i < kMaxVertexAttribs; ++i) {
            constantAttribs[i][0] = 0.0f;
            constantAttribs[i][1] = 0.0f;
            constantAttribs[i][2] = 0.0f;
            constantAttribs[i][3] = 1.0f;
        }
    }

    VaoObj& currentVao() {
        if (boundVao == 0) return defaultVao;
        return vaos[boundVao];
    }

    void ensureDummies() {
        if (!device || dummyTex2D != nil) return;
        MTLTextureDescriptor* d2 = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                      width:1
                                                                                     height:1
                                                                                  mipmapped:NO];
        d2.usage = MTLTextureUsageShaderRead;
        dummyTex2D = [device newTextureWithDescriptor:d2];
        uint8_t zero[4] = {0, 0, 0, 0};
        [dummyTex2D replaceRegion:MTLRegionMake2D(0, 0, 1, 1) mipmapLevel:0 withBytes:zero bytesPerRow:4];

        MTLTextureDescriptor* d3 = [[MTLTextureDescriptor alloc] init];
        d3.textureType = MTLTextureType3D;
        d3.pixelFormat = MTLPixelFormatRGBA8Unorm;
        d3.width = 1;
        d3.height = 1;
        d3.depth = 1;
        d3.usage = MTLTextureUsageShaderRead;
        dummyTex3D = [device newTextureWithDescriptor:d3];
        [dummyTex3D replaceRegion:MTLRegionMake3D(0, 0, 0, 1, 1, 1) mipmapLevel:0 slice:0 withBytes:zero bytesPerRow:4 bytesPerImage:4];

        defaultSamplerState = getSamplerState(SamplerParams{});
    }

    std::pair<id<MTLBuffer>, size_t> allocTransient(const void* src, size_t len) {
        if (len == 0) return {nil, 0};
        size_t aligned = (len + 15) & ~size_t(15);
        for (auto& chunk : frameRings) {
            if (chunk.used + aligned <= chunk.capacity) {
                size_t off = chunk.used;
                chunk.used += aligned;
                if (src) {
                    memcpy(static_cast<uint8_t*>(chunk.buf.contents) + off, src, len);
                }
                return {chunk.buf, off};
            }
        }
        size_t cap = std::max(kRingChunkSize, aligned);
        id<MTLBuffer> buf = [device newBufferWithLength:cap options:MTLResourceStorageModeShared];
        RingChunk c{buf, cap, aligned};
        if (src) {
            memcpy(buf.contents, src, len);
        }
        frameRings.push_back(c);
        return {buf, 0};
    }

    void endEncoder() {
        if (encoder != nil) {
            [encoder endEncoding];
            encoder = nil;
        }
        encoderFbo = UINT32_MAX;
    }

    id<MTLSamplerState> getSamplerState(const SamplerParams& p) {
        auto it = samplerCache.find(p);
        if (it != samplerCache.end()) return it->second;

        MTLSamplerDescriptor* desc = [[MTLSamplerDescriptor alloc] init];
        auto toFilter = [](GLint f) -> MTLSamplerMinMagFilter {
            return (f == GL_NEAREST || f == GL_NEAREST_MIPMAP_NEAREST || f == GL_NEAREST_MIPMAP_LINEAR)
                       ? MTLSamplerMinMagFilterNearest
                       : MTLSamplerMinMagFilterLinear;
        };
        auto toWrap = [](GLint w) -> MTLSamplerAddressMode {
            switch (w) {
                case GL_CLAMP_TO_EDGE: return MTLSamplerAddressModeClampToEdge;
                case GL_MIRRORED_REPEAT: return MTLSamplerAddressModeMirrorRepeat;
                default: return MTLSamplerAddressModeRepeat;
            }
        };
        desc.minFilter = toFilter(p.minFilter);
        desc.magFilter = toFilter(p.magFilter);
        desc.mipFilter = MTLSamplerMipFilterNotMipmapped;
        desc.sAddressMode = toWrap(p.wrapS);
        desc.tAddressMode = toWrap(p.wrapT);
        desc.rAddressMode = toWrap(p.wrapR);
        id<MTLSamplerState> state = [device newSamplerStateWithDescriptor:desc];
        samplerCache[p] = state;
        return state;
    }

    bool ensureEncoderForDraw() {
        if (!device || !cmdBuf) return false;
        ensureDummies();

        if (encoder != nil && encoderFbo == boundDrawFbo) {
            return true;
        }
        endEncoder();

        MTLRenderPassDescriptor* rp = [MTLRenderPassDescriptor renderPassDescriptor];
        if (boundDrawFbo == 0) {
            if (!targetTex) return false;
            rp.colorAttachments[0].texture = targetTex;
            rp.colorAttachments[0].loadAction = MTLLoadActionLoad;
            rp.colorAttachments[0].storeAction = MTLStoreActionStore;
            encoderFmt0 = targetTex.pixelFormat;
            encoderFmt1 = MTLPixelFormatInvalid;
            encoderWidth = static_cast<int32_t>(targetTex.width);
            encoderHeight = static_cast<int32_t>(targetTex.height);
        } else {
            auto it = fbos.find(boundDrawFbo);
            if (it == fbos.end()) return false;
            const FboObj& fbo = it->second;
            auto t0 = textures.find(fbo.colorTex[0]);
            if (t0 == textures.end() || t0->second.mtl == nil) return false;
            rp.colorAttachments[0].texture = t0->second.mtl;
            rp.colorAttachments[0].loadAction = MTLLoadActionLoad;
            rp.colorAttachments[0].storeAction = MTLStoreActionStore;
            encoderFmt0 = t0->second.mtl.pixelFormat;
            encoderWidth = static_cast<int32_t>(t0->second.mtl.width);
            encoderHeight = static_cast<int32_t>(t0->second.mtl.height);

            if (fbo.colorTex[1] != 0) {
                auto t1 = textures.find(fbo.colorTex[1]);
                if (t1 != textures.end() && t1->second.mtl != nil) {
                    rp.colorAttachments[1].texture = t1->second.mtl;
                    rp.colorAttachments[1].loadAction = MTLLoadActionLoad;
                    rp.colorAttachments[1].storeAction = MTLStoreActionStore;
                    encoderFmt1 = t1->second.mtl.pixelFormat;
                } else {
                    encoderFmt1 = MTLPixelFormatInvalid;
                }
            } else {
                encoderFmt1 = MTLPixelFormatInvalid;
            }
        }

        encoder = [cmdBuf renderCommandEncoderWithDescriptor:rp];
        encoderFbo = boundDrawFbo;
        return encoder != nil;
    }
};

MetalGlContext& glCtx() {
    static MetalGlContext ctx;
    return ctx;
}

MTLBlendFactor toMtlBlendFactor(GLenum f) {
    switch (f) {
        case GL_ZERO: return MTLBlendFactorZero;
        case GL_ONE: return MTLBlendFactorOne;
        case GL_SRC_COLOR: return MTLBlendFactorSourceColor;
        case GL_ONE_MINUS_SRC_COLOR: return MTLBlendFactorOneMinusSourceColor;
        case GL_SRC_ALPHA: return MTLBlendFactorSourceAlpha;
        case GL_ONE_MINUS_SRC_ALPHA: return MTLBlendFactorOneMinusSourceAlpha;
        case GL_DST_ALPHA: return MTLBlendFactorDestinationAlpha;
        case GL_ONE_MINUS_DST_ALPHA: return MTLBlendFactorOneMinusDestinationAlpha;
        case GL_DST_COLOR: return MTLBlendFactorDestinationColor;
        case GL_ONE_MINUS_DST_COLOR: return MTLBlendFactorOneMinusDestinationColor;
        default: return MTLBlendFactorOne;
    }
}

MTLColorWriteMask toMtlWriteMask(uint8_t mask) {
    MTLColorWriteMask m = MTLColorWriteMaskNone;
    if (mask & 1) m |= MTLColorWriteMaskRed;
    if (mask & 2) m |= MTLColorWriteMaskGreen;
    if (mask & 4) m |= MTLColorWriteMaskBlue;
    if (mask & 8) m |= MTLColorWriteMaskAlpha;
    return m;
}

size_t glTypeSize(GLenum type) {
    switch (type) {
        case GL_BYTE:
        case GL_UNSIGNED_BYTE: return 1;
        case GL_SHORT:
        case GL_UNSIGNED_SHORT:
        case GL_HALF_FLOAT: return 2;
        case GL_INT:
        case GL_UNSIGNED_INT:
        case GL_FLOAT:
        default: return 4;
    }
}

MTLVertexFormat toMtlVertexFormat(GLint size, GLenum type, bool normalized, bool isInt) {
    if (isInt || type == GL_INT) {
        switch (size) {
            case 1: return MTLVertexFormatInt;
            case 2: return MTLVertexFormatInt2;
            case 3: return MTLVertexFormatInt3;
            default: return MTLVertexFormatInt4;
        }
    }
    if (type == GL_UNSIGNED_BYTE) {
        if (normalized) {
            switch (size) {
                case 2: return MTLVertexFormatUChar2Normalized;
                case 3: return MTLVertexFormatUChar3Normalized;
                default: return MTLVertexFormatUChar4Normalized;
            }
        }
        switch (size) {
            case 2: return MTLVertexFormatUChar2;
            case 3: return MTLVertexFormatUChar3;
            default: return MTLVertexFormatUChar4;
        }
    }
    switch (size) {
        case 1: return MTLVertexFormatFloat;
        case 2: return MTLVertexFormatFloat2;
        case 3: return MTLVertexFormatFloat3;
        default: return MTLVertexFormatFloat4;
    }
}

MTLPixelFormat choosePixelFormat(GLint internalFormat, GLenum format, GLenum type) {
    switch (internalFormat) {
        case GL_RG16F: return MTLPixelFormatRG16Float;
        case GL_RG32F: return MTLPixelFormatRG32Float;
        case GL_RGBA16F: return MTLPixelFormatRGBA16Float;
        case GL_RGBA32F: return MTLPixelFormatRGBA32Float;
        case GL_R8: return MTLPixelFormatR8Unorm;
        case GL_RG8: return MTLPixelFormatRG8Unorm;
        case GL_BGRA: return MTLPixelFormatBGRA8Unorm;
        case GL_RGBA8:
        case GL_RGBA:
        case GL_RGB8:
        case GL_RGB:
            return (format == GL_BGRA) ? MTLPixelFormatBGRA8Unorm : MTLPixelFormatRGBA8Unorm;
        default:
            if (format == GL_RG && (type == GL_HALF_FLOAT || type == GL_FLOAT)) {
                return MTLPixelFormatRG16Float;
            }
            if (format == GL_BGRA) return MTLPixelFormatBGRA8Unorm;
            return MTLPixelFormatRGBA8Unorm;
    }
}

size_t bytesPerPixel(MTLPixelFormat fmt) {
    switch (fmt) {
        case MTLPixelFormatR8Unorm: return 1;
        case MTLPixelFormatRG8Unorm: return 2;
        case MTLPixelFormatRG16Float: return 4;
        case MTLPixelFormatRG32Float: return 8;
        case MTLPixelFormatRGBA16Float: return 8;
        case MTLPixelFormatRGBA32Float: return 16;
        default: return 4;
    }
}

void writeUniformBytes(UniformSlot& slot, ProgramObj& prog, const void* src, size_t byteLen, GLsizei count) {
    auto apply = [&](std::vector<uint8_t>& ubo, int32_t baseOff) {
        if (baseOff < 0) return;
        size_t stride = (slot.arrayStride > 0) ? slot.arrayStride : byteLen;
        for (GLsizei i = 0; i < count; ++i) {
            size_t off = static_cast<size_t>(baseOff) + static_cast<size_t>(i) * stride;
            if (off + byteLen <= ubo.size()) {
                memcpy(ubo.data() + off, static_cast<const uint8_t*>(src) + static_cast<size_t>(i) * byteLen, byteLen);
            }
        }
    };
    apply(prog.vertUbo, slot.vertOffset);
    apply(prog.fragUbo, slot.fragOffset);
}

void bindDrawResourcesAndPipeline(
    MetalGlContext& ctx,
    ProgramObj& prog,
    VaoObj& vao
) {
    // 1. Update vertex Y-flip uniform (-1 for FBOs, +1 for screen drawable).
    if (prog.yFlipOffset >= 0 && static_cast<size_t>(prog.yFlipOffset) + 4 <= prog.vertUbo.size()) {
        float yFlip = (ctx.boundDrawFbo == 0) ? 1.0f : -1.0f;
        memcpy(prog.vertUbo.data() + prog.yFlipOffset, &yFlip, sizeof(float));
    }

    // 2. Build MTLVertexDescriptor & hash from active program attributes + bound VAO.
    MTLVertexDescriptor* vdesc = [MTLVertexDescriptor vertexDescriptor];
    uint64_t vhash = 1469598103934665603ULL;
    auto mixHash = [&](uint64_t v) {
        vhash ^= v;
        vhash *= 1099511628211ULL;
    };

    for (const auto& pa : prog.vertexAttrs) {
        uint32_t loc = pa.location;
        if (loc >= kMaxVertexAttribs) continue;
        uint32_t bufSlot = 1 + loc;
        const auto& va = vao.attribs[loc];

        MTLVertexFormat fmt;
        NSUInteger stride;
        MTLVertexStepFunction stepFn;
        NSUInteger stepRate;

        if (va.enabled) {
            fmt = toMtlVertexFormat(va.size, va.type, va.normalized, pa.isInt || va.isInteger);
            size_t elemBytes = static_cast<size_t>(std::max(1, va.size)) * glTypeSize(va.type);
            stride = (va.stride > 0) ? static_cast<NSUInteger>(va.stride) : static_cast<NSUInteger>(elemBytes);
            stepFn = MTLVertexStepFunctionPerVertex;
            stepRate = 1;
        } else {
            fmt = pa.isInt ? MTLVertexFormatInt4 : MTLVertexFormatFloat4;
            stride = 16;
            stepFn = MTLVertexStepFunctionConstant;
            stepRate = 0;
        }

        vdesc.attributes[loc].format = fmt;
        vdesc.attributes[loc].offset = 0;
        vdesc.attributes[loc].bufferIndex = bufSlot;
        vdesc.layouts[bufSlot].stride = stride;
        vdesc.layouts[bufSlot].stepFunction = stepFn;
        vdesc.layouts[bufSlot].stepRate = stepRate;

        mixHash(loc);
        mixHash(static_cast<uint64_t>(fmt));
        mixHash(static_cast<uint64_t>(stride));
        mixHash(static_cast<uint64_t>(stepFn));
    }

    // 3. Look up or build MTLRenderPipelineState.
    uint8_t effMask0 = ctx.colorMask[0];
    uint8_t effMask1 = ctx.colorMask[1];
    if (ctx.boundDrawFbo != 0) {
        auto fit = ctx.fbos.find(ctx.boundDrawFbo);
        if (fit != ctx.fbos.end()) {
            if ((fit->second.drawBuffersMask & 0x1) == 0) effMask0 = 0;
            if ((fit->second.drawBuffersMask & 0x2) == 0) effMask1 = 0;
        }
    }

    PipelineKey pkey{
        ctx.activeProgram,
        ctx.encoderFmt0,
        ctx.encoderFmt1,
        ctx.blendEnabled,
        toMtlBlendFactor(ctx.blendSrc),
        toMtlBlendFactor(ctx.blendDst),
        effMask0,
        effMask1,
        vhash
    };

    id<MTLRenderPipelineState> pso = nil;
    auto pit = ctx.pipelineCache.find(pkey);
    if (pit != ctx.pipelineCache.end()) {
        pso = pit->second;
    } else {
        MTLRenderPipelineDescriptor* pdesc = [[MTLRenderPipelineDescriptor alloc] init];
        pdesc.vertexFunction = prog.vertFn;
        pdesc.fragmentFunction = prog.fragFn;
        pdesc.vertexDescriptor = vdesc;
        pdesc.colorAttachments[0].pixelFormat = ctx.encoderFmt0;
        pdesc.colorAttachments[0].writeMask = toMtlWriteMask(effMask0);
        if (ctx.blendEnabled) {
            pdesc.colorAttachments[0].blendingEnabled = YES;
            pdesc.colorAttachments[0].rgbBlendOperation = MTLBlendOperationAdd;
            pdesc.colorAttachments[0].alphaBlendOperation = MTLBlendOperationAdd;
            pdesc.colorAttachments[0].sourceRGBBlendFactor = pkey.srcFactor;
            pdesc.colorAttachments[0].destinationRGBBlendFactor = pkey.dstFactor;
            pdesc.colorAttachments[0].sourceAlphaBlendFactor = pkey.srcFactor;
            pdesc.colorAttachments[0].destinationAlphaBlendFactor = pkey.dstFactor;
        }
        if (ctx.encoderFmt1 != MTLPixelFormatInvalid) {
            pdesc.colorAttachments[1].pixelFormat = ctx.encoderFmt1;
            pdesc.colorAttachments[1].writeMask = toMtlWriteMask(effMask1);
            // Attachment 1 is warp texCoords (no blending).
            pdesc.colorAttachments[1].blendingEnabled = NO;
        }

        NSError* err = nil;
        pso = [ctx.device newRenderPipelineStateWithDescriptor:pdesc error:&err];
        if (!pso) {
            NSLog(@"[AlpacaMilkdropMetal] Pipeline error: %@", err);
            return;
        }
        ctx.pipelineCache[pkey] = pso;
    }

    [ctx.encoder setRenderPipelineState:pso];

    // 4. Viewport (clamped to render target bounds).
    int32_t tw = std::max(1, ctx.encoderWidth);
    int32_t th = std::max(1, ctx.encoderHeight);
    double vx = static_cast<double>(std::clamp(ctx.vpX, 0, tw - 1));
    double vw = static_cast<double>(std::clamp(ctx.vpW > 0 ? ctx.vpW : tw, 1, tw - static_cast<int32_t>(vx)));
    double vh = static_cast<double>(std::clamp(ctx.vpH > 0 ? ctx.vpH : th, 1, th));
    double vy = (ctx.boundDrawFbo == 0)
                    ? static_cast<double>(std::clamp(th - (ctx.vpY + static_cast<int32_t>(vh)), 0, th - 1))
                    : static_cast<double>(std::clamp(ctx.vpY, 0, th - 1));
    if (vy + vh > th) vh = std::max(1.0, th - vy);
    [ctx.encoder setViewport:MTLViewport{vx, vy, vw, vh, 0.0, 1.0}];

    // 5. Bind UBOs at [[buffer(0)]].
    if (!prog.vertUbo.empty()) {
        if (prog.vertUbo.size() <= 4096) {
            [ctx.encoder setVertexBytes:prog.vertUbo.data() length:prog.vertUbo.size() atIndex:0];
        } else {
            auto [b, off] = ctx.allocTransient(prog.vertUbo.data(), prog.vertUbo.size());
            [ctx.encoder setVertexBuffer:b offset:off atIndex:0];
        }
    }
    if (!prog.fragUbo.empty()) {
        if (prog.fragUbo.size() <= 4096) {
            [ctx.encoder setFragmentBytes:prog.fragUbo.data() length:prog.fragUbo.size() atIndex:0];
        } else {
            auto [b, off] = ctx.allocTransient(prog.fragUbo.data(), prog.fragUbo.size());
            [ctx.encoder setFragmentBuffer:b offset:off atIndex:0];
        }
    }

    // 6. Bind vertex attribute buffers at [[buffer(1 + loc)]].
    for (const auto& pa : prog.vertexAttrs) {
        uint32_t loc = pa.location;
        if (loc >= kMaxVertexAttribs) continue;
        uint32_t bufSlot = 1 + loc;
        const auto& va = vao.attribs[loc];
        if (va.enabled) {
            auto bit = ctx.buffers.find(va.bufferId);
            if (bit != ctx.buffers.end() && !bit->second.data.empty()) {
                const auto& bytes = bit->second.data;
                size_t off = std::min(va.offset, bytes.size());
                size_t len = bytes.size() - off;
                if (len == 0) {
                    uint8_t zero[16] = {};
                    [ctx.encoder setVertexBytes:zero length:16 atIndex:bufSlot];
                } else {
                    auto [mb, moff] = ctx.allocTransient(bytes.data() + off, len);
                    [ctx.encoder setVertexBuffer:mb offset:moff atIndex:bufSlot];
                }
            } else {
                uint8_t zero[16] = {};
                [ctx.encoder setVertexBytes:zero length:16 atIndex:bufSlot];
            }
        } else {
            [ctx.encoder setVertexBytes:ctx.constantAttribs[loc] length:16 atIndex:bufSlot];
        }
    }

    // 7. Bind textures & samplers for each sampler uniform.
    for (const auto& u : prog.uniforms) {
        if (u.kind == UniformKind::Value) continue;
        int unit = std::clamp(u.samplerUnit, 0, kMaxTextureUnits - 1);
        bool is3d = (u.kind == UniformKind::Sampler3d);
        GLuint texId = is3d ? ctx.boundTex3D[unit] : ctx.boundTex2D[unit];
        id<MTLTexture> mtlTex = is3d ? ctx.dummyTex3D : ctx.dummyTex2D;
        id<MTLSamplerState> mtlSmp = ctx.defaultSamplerState;

        if (texId != 0) {
            auto tit = ctx.textures.find(texId);
            if (tit != ctx.textures.end() && tit->second.mtl != nil) {
                mtlTex = tit->second.mtl;
                mtlSmp = ctx.getSamplerState(tit->second.defaultSampler);
            }
        }
        if (ctx.boundSampler[unit] != 0) {
            auto sit = ctx.samplers.find(ctx.boundSampler[unit]);
            if (sit != ctx.samplers.end()) {
                mtlSmp = ctx.getSamplerState(sit->second);
            }
        }

        if (u.vertTexSlot >= 0) {
            [ctx.encoder setVertexTexture:mtlTex atIndex:static_cast<NSUInteger>(u.vertTexSlot)];
            [ctx.encoder setVertexSamplerState:mtlSmp atIndex:static_cast<NSUInteger>(u.vertTexSlot)];
        }
        if (u.fragTexSlot >= 0) {
            [ctx.encoder setFragmentTexture:mtlTex atIndex:static_cast<NSUInteger>(u.fragTexSlot)];
            [ctx.encoder setFragmentSamplerState:mtlSmp atIndex:static_cast<NSUInteger>(u.fragTexSlot)];
        }
    }
}

} // namespace

// --- Host frame lifecycle ---

extern "C" void alpaca_metal_set_device(void* mtl_device) {
    auto& ctx = glCtx();
    ctx.device = (__bridge id<MTLDevice>)mtl_device;
    ctx.ensureDummies();
}

extern "C" void alpaca_metal_begin_frame(
    void* mtl_command_buffer,
    void* mtl_target_texture,
    int32_t width,
    int32_t height
) {
    auto& ctx = glCtx();
    ctx.endEncoder();
    // Release previous frame's ring buffers (the previous command buffer retains its own references).
    ctx.frameRings.clear();
    ctx.cmdBuf = (__bridge id<MTLCommandBuffer>)mtl_command_buffer;
    ctx.targetTex = (__bridge id<MTLTexture>)mtl_target_texture;
    ctx.targetWidth = width;
    ctx.targetHeight = height;
}

extern "C" void alpaca_metal_end_frame(void) {
    auto& ctx = glCtx();
    ctx.endEncoder();
    ctx.cmdBuf = nil;
    ctx.targetTex = nil;
}

// --- 67 OpenGL 3.3 entry points backed by Metal ---

extern "C" {

void glActiveTexture(GLenum texture) {
    int unit = static_cast<int>(texture) - GL_TEXTURE0;
    glCtx().activeTexUnit = static_cast<GLuint>(std::clamp(unit, 0, kMaxTextureUnits - 1));
}

void glAttachShader(GLuint program, GLuint shader) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(program);
    auto sit = ctx.shaders.find(shader);
    if (pit == ctx.programs.end() || sit == ctx.shaders.end()) return;
    if (sit->second.type == GL_VERTEX_SHADER) {
        pit->second.vertShader = shader;
    } else if (sit->second.type == GL_FRAGMENT_SHADER) {
        pit->second.fragShader = shader;
    }
}

void glBindBuffer(GLenum target, GLuint buffer) {
    auto& ctx = glCtx();
    if (target == GL_ARRAY_BUFFER) {
        ctx.boundArrayBuffer = buffer;
    } else if (target == GL_ELEMENT_ARRAY_BUFFER) {
        ctx.currentVao().elementBufferId = buffer;
    }
}

void glBindFramebuffer(GLenum target, GLuint framebuffer) {
    auto& ctx = glCtx();
    if (target == GL_FRAMEBUFFER || target == GL_DRAW_FRAMEBUFFER) {
        if (ctx.boundDrawFbo != framebuffer) {
            ctx.endEncoder();
            ctx.boundDrawFbo = framebuffer;
        }
    }
    if (target == GL_FRAMEBUFFER || target == GL_READ_FRAMEBUFFER) {
        ctx.boundReadFbo = framebuffer;
    }
}

void glBindSampler(GLuint unit, GLuint sampler) {
    if (unit < kMaxTextureUnits) {
        glCtx().boundSampler[unit] = sampler;
    }
}

void glBindTexture(GLenum target, GLuint texture) {
    auto& ctx = glCtx();
    GLuint unit = ctx.activeTexUnit;
    if (target == GL_TEXTURE_3D) {
        ctx.boundTex3D[unit] = texture;
    } else {
        ctx.boundTex2D[unit] = texture;
    }
}

void glBindVertexArray(GLuint array) {
    glCtx().boundVao = array;
}

void glBlendFunc(GLenum sfactor, GLenum dfactor) {
    auto& ctx = glCtx();
    ctx.blendSrc = sfactor;
    ctx.blendDst = dfactor;
}

void glBufferData(GLenum target, GLsizeiptr size, const void* data, GLenum /*usage*/) {
    auto& ctx = glCtx();
    GLuint id = (target == GL_ELEMENT_ARRAY_BUFFER) ? ctx.currentVao().elementBufferId : ctx.boundArrayBuffer;
    if (id == 0 || size < 0) return;
    auto& buf = ctx.buffers[id];
    buf.data.resize(static_cast<size_t>(size));
    if (data && size > 0) {
        memcpy(buf.data.data(), data, static_cast<size_t>(size));
    }
}

void glBufferSubData(GLenum target, GLintptr offset, GLsizeiptr size, const void* data) {
    auto& ctx = glCtx();
    GLuint id = (target == GL_ELEMENT_ARRAY_BUFFER) ? ctx.currentVao().elementBufferId : ctx.boundArrayBuffer;
    if (id == 0 || !data || offset < 0 || size <= 0) return;
    auto& buf = ctx.buffers[id];
    size_t end = static_cast<size_t>(offset) + static_cast<size_t>(size);
    if (end > buf.data.size()) {
        buf.data.resize(end);
    }
    memcpy(buf.data.data() + offset, data, static_cast<size_t>(size));
}

void glColorMask(GLboolean red, GLboolean green, GLboolean blue, GLboolean alpha) {
    uint8_t m = (red ? 1 : 0) | (green ? 2 : 0) | (blue ? 4 : 0) | (alpha ? 8 : 0);
    glCtx().colorMask[0] = m;
    glCtx().colorMask[1] = m;
}

void glColorMaski(GLuint index, GLboolean r, GLboolean g, GLboolean b, GLboolean a) {
    if (index < 2) {
        glCtx().colorMask[index] = (r ? 1 : 0) | (g ? 2 : 0) | (b ? 4 : 0) | (a ? 8 : 0);
    }
}

void glCompileShader(GLuint shader) {
    auto it = glCtx().shaders.find(shader);
    if (it != glCtx().shaders.end()) {
        it->second.compiled = true;
    }
}

void glCopyTexSubImage2D(GLenum /*target*/, GLint /*level*/, GLint xoffset, GLint yoffset, GLint x, GLint y, GLsizei width, GLsizei height) {
    auto& ctx = glCtx();
    if (!ctx.cmdBuf || width <= 0 || height <= 0) return;
    ctx.endEncoder();

    id<MTLTexture> srcTex = nil;
    if (ctx.boundReadFbo == 0) {
        srcTex = ctx.targetTex;
    } else {
        auto fit = ctx.fbos.find(ctx.boundReadFbo);
        if (fit != ctx.fbos.end()) {
            auto tit = ctx.textures.find(fit->second.colorTex[0]);
            if (tit != ctx.textures.end()) srcTex = tit->second.mtl;
        }
    }

    GLuint dstId = ctx.boundTex2D[ctx.activeTexUnit];
    auto dtit = ctx.textures.find(dstId);
    if (!srcTex || dtit == ctx.textures.end() || dtit->second.mtl == nil) return;
    id<MTLTexture> dstTex = dtit->second.mtl;

    NSUInteger sx = static_cast<NSUInteger>(std::max(0, x));
    NSUInteger sy = static_cast<NSUInteger>(std::max(0, y));
    NSUInteger dx = static_cast<NSUInteger>(std::max(0, xoffset));
    NSUInteger dy = static_cast<NSUInteger>(std::max(0, yoffset));
    NSUInteger cw = std::min<NSUInteger>(static_cast<NSUInteger>(width), std::min(srcTex.width - sx, dstTex.width - dx));
    NSUInteger ch = std::min<NSUInteger>(static_cast<NSUInteger>(height), std::min(srcTex.height - sy, dstTex.height - dy));
    if (cw == 0 || ch == 0) return;

    if (srcTex.pixelFormat == dstTex.pixelFormat) {
        id<MTLBlitCommandEncoder> blit = [ctx.cmdBuf blitCommandEncoder];
        [blit copyFromTexture:srcTex
                  sourceSlice:0
                  sourceLevel:0
                 sourceOrigin:MTLOriginMake(sx, sy, 0)
                   sourceSize:MTLSizeMake(cw, ch, 1)
                    toTexture:dstTex
             destinationSlice:0
             destinationLevel:0
            destinationOrigin:MTLOriginMake(dx, dy, 0)];
        [blit endEncoding];
    }
}

GLuint glCreateProgram(void) {
    auto& ctx = glCtx();
    GLuint id = ctx.nextId++;
    ctx.programs[id] = ProgramObj{};
    return id;
}

GLuint glCreateShader(GLenum type) {
    auto& ctx = glCtx();
    GLuint id = ctx.nextId++;
    ShaderObj s;
    s.type = type;
    ctx.shaders[id] = std::move(s);
    return id;
}

void glDeleteBuffers(GLsizei n, const GLuint* buffers) {
    if (!buffers) return;
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        ctx.buffers.erase(buffers[i]);
    }
}

void glDeleteFramebuffers(GLsizei n, const GLuint* framebuffers) {
    if (!framebuffers) return;
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        if (ctx.boundDrawFbo == framebuffers[i]) {
            ctx.endEncoder();
            ctx.boundDrawFbo = 0;
        }
        ctx.fbos.erase(framebuffers[i]);
    }
}

void glDeleteProgram(GLuint program) {
    auto& ctx = glCtx();
    for (auto it = ctx.pipelineCache.begin(); it != ctx.pipelineCache.end(); ) {
        if (it->first.programId == program) {
            it = ctx.pipelineCache.erase(it);
        } else {
            ++it;
        }
    }
    ctx.programs.erase(program);
}

void glDeleteSamplers(GLsizei count, const GLuint* samplers) {
    if (!samplers) return;
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < count; ++i) {
        ctx.samplers.erase(samplers[i]);
    }
}

void glDeleteShader(GLuint shader) {
    glCtx().shaders.erase(shader);
}

void glDeleteTextures(GLsizei n, const GLuint* textures) {
    if (!textures) return;
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        ctx.textures.erase(textures[i]);
    }
}

void glDeleteVertexArrays(GLsizei n, const GLuint* arrays) {
    if (!arrays) return;
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        ctx.vaos.erase(arrays[i]);
    }
}

void glDetachShader(GLuint program, GLuint shader) {
    auto pit = glCtx().programs.find(program);
    if (pit == glCtx().programs.end()) return;
    if (pit->second.vertShader == shader) pit->second.vertShader = 0;
    if (pit->second.fragShader == shader) pit->second.fragShader = 0;
}

void glDisable(GLenum cap) {
    if (cap == GL_BLEND) glCtx().blendEnabled = false;
}

void glDisableVertexAttribArray(GLuint index) {
    if (index < kMaxVertexAttribs) {
        glCtx().currentVao().attribs[index].enabled = false;
    }
}

void glDrawArrays(GLenum mode, GLint first, GLsizei count) {
    auto& ctx = glCtx();
    if (count <= 0 || first < 0) return;
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || !pit->second.linked) return;
    if (!ctx.ensureEncoderForDraw()) return;

    bindDrawResourcesAndPipeline(ctx, pit->second, ctx.currentVao());

    if (mode == GL_TRIANGLE_FAN) {
        if (count < 3) return;
        std::vector<uint32_t> indices;
        indices.reserve(static_cast<size_t>(count - 2) * 3);
        uint32_t f = static_cast<uint32_t>(first);
        for (GLsizei i = 1; i + 1 < count; ++i) {
            indices.push_back(f);
            indices.push_back(f + static_cast<uint32_t>(i));
            indices.push_back(f + static_cast<uint32_t>(i + 1));
        }
        auto [ib, off] = ctx.allocTransient(indices.data(), indices.size() * sizeof(uint32_t));
        [ctx.encoder drawIndexedPrimitives:MTLPrimitiveTypeTriangle
                                indexCount:indices.size()
                                 indexType:MTLIndexTypeUInt32
                               indexBuffer:ib
                         indexBufferOffset:off];
        return;
    }

    if (mode == GL_LINE_LOOP) {
        if (count < 2) return;
        std::vector<uint32_t> indices;
        indices.reserve(static_cast<size_t>(count) + 1);
        uint32_t f = static_cast<uint32_t>(first);
        for (GLsizei i = 0; i < count; ++i) {
            indices.push_back(f + static_cast<uint32_t>(i));
        }
        indices.push_back(f);
        auto [ib, off] = ctx.allocTransient(indices.data(), indices.size() * sizeof(uint32_t));
        [ctx.encoder drawIndexedPrimitives:MTLPrimitiveTypeLineStrip
                                indexCount:indices.size()
                                 indexType:MTLIndexTypeUInt32
                               indexBuffer:ib
                         indexBufferOffset:off];
        return;
    }

    MTLPrimitiveType prim = MTLPrimitiveTypeTriangle;
    switch (mode) {
        case GL_POINTS: prim = MTLPrimitiveTypePoint; break;
        case GL_LINES: prim = MTLPrimitiveTypeLine; break;
        case GL_LINE_STRIP: prim = MTLPrimitiveTypeLineStrip; break;
        case GL_TRIANGLE_STRIP: prim = MTLPrimitiveTypeTriangleStrip; break;
        case GL_TRIANGLES:
        default: prim = MTLPrimitiveTypeTriangle; break;
    }
    [ctx.encoder drawPrimitives:prim vertexStart:static_cast<NSUInteger>(first) vertexCount:static_cast<NSUInteger>(count)];
}

void glDrawBuffers(GLsizei n, const GLenum* bufs) {
    auto& ctx = glCtx();
    if (ctx.boundDrawFbo == 0 || !bufs) return;
    uint32_t mask = 0;
    for (GLsizei i = 0; i < n; ++i) {
        if (bufs[i] == GL_COLOR_ATTACHMENT0) mask |= 0x1;
        else if (bufs[i] == GL_COLOR_ATTACHMENT1) mask |= 0x2;
    }
    ctx.fbos[ctx.boundDrawFbo].drawBuffersMask = mask;
}

void glDrawElements(GLenum mode, GLsizei count, GLenum type, const void* indices) {
    auto& ctx = glCtx();
    if (count <= 0) return;
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || !pit->second.linked) return;
    if (!ctx.ensureEncoderForDraw()) return;

    auto& vao = ctx.currentVao();
    bindDrawResourcesAndPipeline(ctx, pit->second, vao);

    MTLIndexType idxType = (type == GL_UNSIGNED_SHORT) ? MTLIndexTypeUInt16 : MTLIndexTypeUInt32;
    size_t idxSize = (type == GL_UNSIGNED_SHORT) ? 2 : 4;
    size_t byteLen = static_cast<size_t>(count) * idxSize;

    id<MTLBuffer> ib = nil;
    size_t ibOff = 0;
    if (vao.elementBufferId != 0) {
        auto bit = ctx.buffers.find(vao.elementBufferId);
        if (bit == ctx.buffers.end() || bit->second.data.empty()) return;
        size_t ptrOff = reinterpret_cast<uintptr_t>(indices);
        if (ptrOff + byteLen > bit->second.data.size()) return;
        auto pair = ctx.allocTransient(bit->second.data.data() + ptrOff, byteLen);
        ib = pair.first;
        ibOff = pair.second;
    } else if (indices != nullptr) {
        auto pair = ctx.allocTransient(indices, byteLen);
        ib = pair.first;
        ibOff = pair.second;
    } else {
        return;
    }

    MTLPrimitiveType prim = (mode == GL_TRIANGLE_STRIP) ? MTLPrimitiveTypeTriangleStrip
                          : (mode == GL_LINES)          ? MTLPrimitiveTypeLine
                          : (mode == GL_LINE_STRIP)     ? MTLPrimitiveTypeLineStrip
                          : (mode == GL_POINTS)         ? MTLPrimitiveTypePoint
                                                        : MTLPrimitiveTypeTriangle;
    [ctx.encoder drawIndexedPrimitives:prim
                            indexCount:static_cast<NSUInteger>(count)
                             indexType:idxType
                           indexBuffer:ib
                     indexBufferOffset:ibOff];
}

void glEnable(GLenum cap) {
    if (cap == GL_BLEND) glCtx().blendEnabled = true;
}

void glEnableVertexAttribArray(GLuint index) {
    if (index < kMaxVertexAttribs) {
        glCtx().currentVao().attribs[index].enabled = true;
    }
}

void glFramebufferTexture2D(GLenum /*target*/, GLenum attachment, GLenum /*textarget*/, GLuint texture, GLint /*level*/) {
    auto& ctx = glCtx();
    if (ctx.boundDrawFbo == 0) return;
    ctx.endEncoder();
    auto& fbo = ctx.fbos[ctx.boundDrawFbo];
    if (attachment == GL_COLOR_ATTACHMENT0) {
        fbo.colorTex[0] = texture;
    } else if (attachment == GL_COLOR_ATTACHMENT1) {
        fbo.colorTex[1] = texture;
    }
}

void glGenBuffers(GLsizei n, GLuint* buffers) {
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        GLuint id = ctx.nextId++;
        ctx.buffers[id] = BufferObj{};
        buffers[i] = id;
    }
}

void glGenFramebuffers(GLsizei n, GLuint* framebuffers) {
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        GLuint id = ctx.nextId++;
        ctx.fbos[id] = FboObj{};
        framebuffers[i] = id;
    }
}

void glGenSamplers(GLsizei count, GLuint* samplers) {
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < count; ++i) {
        GLuint id = ctx.nextId++;
        ctx.samplers[id] = SamplerParams{};
        samplers[i] = id;
    }
}

void glGenTextures(GLsizei n, GLuint* textures) {
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        GLuint id = ctx.nextId++;
        ctx.textures[id] = TextureObj{};
        textures[i] = id;
    }
}

void glGenVertexArrays(GLsizei n, GLuint* arrays) {
    auto& ctx = glCtx();
    for (GLsizei i = 0; i < n; ++i) {
        GLuint id = ctx.nextId++;
        ctx.vaos[id] = VaoObj{};
        arrays[i] = id;
    }
}

void glGetIntegerv(GLenum pname, GLint* data) {
    if (!data) return;
    auto& ctx = glCtx();
    switch (pname) {
        case GL_DRAW_FRAMEBUFFER_BINDING: *data = static_cast<GLint>(ctx.boundDrawFbo); break;
        case GL_READ_FRAMEBUFFER_BINDING: *data = static_cast<GLint>(ctx.boundReadFbo); break;
        default: *data = 0; break;
    }
}

void glGetProgramInfoLog(GLuint program, GLsizei bufSize, GLsizei* length, GLchar* infoLog) {
    auto pit = glCtx().programs.find(program);
    std::string log = (pit != glCtx().programs.end()) ? pit->second.infoLog : "";
    GLsizei copyLen = std::min<GLsizei>(std::max(0, bufSize - 1), static_cast<GLsizei>(log.size()));
    if (infoLog && bufSize > 0) {
        memcpy(infoLog, log.data(), static_cast<size_t>(copyLen));
        infoLog[copyLen] = '\0';
    }
    if (length) *length = copyLen;
}

void glGetProgramiv(GLuint program, GLenum pname, GLint* params) {
    if (!params) return;
    auto pit = glCtx().programs.find(program);
    if (pit == glCtx().programs.end()) {
        *params = 0;
        return;
    }
    switch (pname) {
        case GL_LINK_STATUS:
        case GL_VALIDATE_STATUS:
            *params = pit->second.linked ? GL_TRUE : GL_FALSE;
            break;
        case GL_INFO_LOG_LENGTH:
            *params = static_cast<GLint>(pit->second.infoLog.size() + 1);
            break;
        default:
            *params = 0;
            break;
    }
}

void glGetShaderInfoLog(GLuint /*shader*/, GLsizei bufSize, GLsizei* length, GLchar* infoLog) {
    if (infoLog && bufSize > 0) infoLog[0] = '\0';
    if (length) *length = 0;
}

void glGetShaderiv(GLuint shader, GLenum pname, GLint* params) {
    if (!params) return;
    auto sit = glCtx().shaders.find(shader);
    if (sit == glCtx().shaders.end()) {
        *params = 0;
        return;
    }
    switch (pname) {
        case GL_COMPILE_STATUS: *params = sit->second.compiled ? GL_TRUE : GL_FALSE; break;
        case GL_INFO_LOG_LENGTH: *params = 1; break;
        default: *params = 0; break;
    }
}

const GLubyte* glGetString(GLenum name) {
    switch (name) {
        case GL_SHADING_LANGUAGE_VERSION: return reinterpret_cast<const GLubyte*>("3.30");
        case GL_VERSION: return reinterpret_cast<const GLubyte*>("3.3 Alpaca Metal");
        case GL_VENDOR: return reinterpret_cast<const GLubyte*>("Alpaca");
        case GL_RENDERER: return reinterpret_cast<const GLubyte*>("Apple Metal");
        default: return reinterpret_cast<const GLubyte*>("");
    }
}

GLint glGetUniformLocation(GLuint program, const GLchar* name) {
    if (!name) return -1;
    auto pit = glCtx().programs.find(program);
    if (pit == glCtx().programs.end()) return -1;
    auto uit = pit->second.uniformMap.find(name);
    return (uit != pit->second.uniformMap.end()) ? uit->second : -1;
}

void glLineWidth(GLfloat /*width*/) {
    // Metal lines are always 1px wide; accepted as no-op.
}

void glLinkProgram(GLuint program) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(program);
    if (pit == ctx.programs.end() || !ctx.device) return;
    ProgramObj& prog = pit->second;
    prog.linked = false;
    prog.infoLog.clear();

    auto vit = ctx.shaders.find(prog.vertShader);
    auto fit = ctx.shaders.find(prog.fragShader);
    if (vit == ctx.shaders.end() || fit == ctx.shaders.end()) {
        prog.infoLog = "missing vertex or fragment shader";
        return;
    }

    char* rawJson = nullptr;
    if (g_customCompileFn && g_customFreeFn) {
        rawJson = g_customCompileFn(vit->second.source.c_str(), fit->second.source.c_str());
    }
#if TARGET_OS_IPHONE
    else {
        rawJson = alpaca_milkdrop_compile_glsl(vit->second.source.c_str(), fit->second.source.c_str());
    }
#endif
    if (!rawJson) {
        prog.infoLog = "alpaca_milkdrop_compile_glsl returned null";
        return;
    }
    NSData* jsonData = [NSData dataWithBytes:rawJson length:strlen(rawJson)];
    if (g_customCompileFn && g_customFreeFn) {
        g_customFreeFn(rawJson);
    }
#if TARGET_OS_IPHONE
    else {
        alpaca_milkdrop_free_string(rawJson);
    }
#endif

    NSError* parseErr = nil;
    NSDictionary* root = [NSJSONSerialization JSONObjectWithData:jsonData options:0 error:&parseErr];
    if (![root isKindOfClass:[NSDictionary class]]) {
        prog.infoLog = "invalid JSON from naga compiler";
        return;
    }
    NSString* errStr = root[@"err"];
    if ([errStr isKindOfClass:[NSString class]]) {
        prog.infoLog = errStr.UTF8String;
        NSLog(@"[AlpacaMilkdropMetal] Shader translation failed: %@", errStr);
        return;
    }
    NSDictionary* ok = root[@"ok"];
    if (![ok isKindOfClass:[NSDictionary class]]) {
        prog.infoLog = "missing ok payload";
        return;
    }

    NSString* vertMsl = ok[@"vertex_msl"];
    NSString* fragMsl = ok[@"fragment_msl"];
    MTLCompileOptions* opts = [[MTLCompileOptions alloc] init];
    opts.fastMathEnabled = YES;

    NSError* vErr = nil;
    id<MTLLibrary> vLib = [ctx.device newLibraryWithSource:vertMsl options:opts error:&vErr];
    if (!vLib) {
        prog.infoLog = vErr.localizedDescription.UTF8String ?: "vertex MSL compile error";
        NSLog(@"[AlpacaMilkdropMetal] Vertex MSL error: %@\n%@", vErr, vertMsl);
        return;
    }
    NSError* fErr = nil;
    id<MTLLibrary> fLib = [ctx.device newLibraryWithSource:fragMsl options:opts error:&fErr];
    if (!fLib) {
        prog.infoLog = fErr.localizedDescription.UTF8String ?: "fragment MSL compile error";
        NSLog(@"[AlpacaMilkdropMetal] Fragment MSL error: %@\n%@", fErr, fragMsl);
        return;
    }

    prog.vertFn = [vLib newFunctionWithName:@"main0"];
    prog.fragFn = [fLib newFunctionWithName:@"main0"];
    if (!prog.vertFn || !prog.fragFn) {
        prog.infoLog = "main0 entry point not found in compiled Metal library";
        return;
    }

    prog.vertUbo.assign([ok[@"vertex_ubo_size"] unsignedIntValue], 0);
    prog.fragUbo.assign([ok[@"fragment_ubo_size"] unsignedIntValue], 0);
    id yFlipVal = ok[@"y_flip_offset"];
    prog.yFlipOffset = ([yFlipVal isKindOfClass:[NSNumber class]]) ? [yFlipVal intValue] : -1;

    prog.uniforms.clear();
    prog.uniformMap.clear();
    NSArray* uniformsArr = ok[@"uniforms"];
    if ([uniformsArr isKindOfClass:[NSArray class]]) {
        for (NSDictionary* u in uniformsArr) {
            UniformSlot slot;
            NSString* uname = u[@"name"];
            slot.name = uname ? uname.UTF8String : "";
            NSString* kindStr = u[@"kind"];
            if ([kindStr isEqualToString:@"sampler2d"]) slot.kind = UniformKind::Sampler2d;
            else if ([kindStr isEqualToString:@"sampler3d"]) slot.kind = UniformKind::Sampler3d;
            else slot.kind = UniformKind::Value;

            id vo = u[@"vertex_offset"];
            id fo = u[@"fragment_offset"];
            slot.vertOffset = [vo isKindOfClass:[NSNumber class]] ? [vo intValue] : -1;
            slot.fragOffset = [fo isKindOfClass:[NSNumber class]] ? [fo intValue] : -1;
            slot.size = [u[@"size"] unsignedIntValue];
            slot.cols = static_cast<uint8_t>([u[@"cols"] unsignedIntValue]);
            slot.rows = static_cast<uint8_t>([u[@"rows"] unsignedIntValue]);
            slot.arrayLen = [u[@"array_len"] unsignedIntValue];
            slot.arrayStride = [u[@"array_stride"] unsignedIntValue];
            id vt = u[@"vertex_texture_slot"];
            id ft = u[@"fragment_texture_slot"];
            slot.vertTexSlot = [vt isKindOfClass:[NSNumber class]] ? [vt intValue] : -1;
            slot.fragTexSlot = [ft isKindOfClass:[NSNumber class]] ? [ft intValue] : -1;

            GLint loc = static_cast<GLint>(prog.uniforms.size());
            prog.uniformMap[slot.name] = loc;
            prog.uniforms.push_back(std::move(slot));
        }
    }

    prog.vertexAttrs.clear();
    NSArray* attrsArr = ok[@"vertex_attributes"];
    if ([attrsArr isKindOfClass:[NSArray class]]) {
        for (NSDictionary* a in attrsArr) {
            prog.vertexAttrs.push_back(ProgramAttr{
                [a[@"location"] unsignedIntValue],
                [a[@"is_int"] boolValue]
            });
        }
    }

    prog.linked = true;
}

void glSamplerParameteri(GLuint sampler, GLenum pname, GLint param) {
    auto& sp = glCtx().samplers[sampler];
    switch (pname) {
        case GL_TEXTURE_MIN_FILTER: sp.minFilter = param; break;
        case GL_TEXTURE_MAG_FILTER: sp.magFilter = param; break;
        case GL_TEXTURE_WRAP_S: sp.wrapS = param; break;
        case GL_TEXTURE_WRAP_T: sp.wrapT = param; break;
        case GL_TEXTURE_WRAP_R: sp.wrapR = param; break;
        default: break;
    }
}

void glShaderSource(GLuint shader, GLsizei count, const GLchar* const* string, const GLint* length) {
    auto sit = glCtx().shaders.find(shader);
    if (sit == glCtx().shaders.end() || !string) return;
    std::string combined;
    for (GLsizei i = 0; i < count; ++i) {
        if (!string[i]) continue;
        if (length && length[i] >= 0) {
            combined.append(string[i], static_cast<size_t>(length[i]));
        } else {
            combined.append(string[i]);
        }
    }
    sit->second.source = std::move(combined);
}

void glTexImage2D(GLenum target, GLint /*level*/, GLint internalformat, GLsizei width, GLsizei height, GLint /*border*/, GLenum format, GLenum type, const void* pixels) {
    auto& ctx = glCtx();
    if (!ctx.device || width <= 0 || height <= 0) return;
    GLuint texId = ctx.boundTex2D[ctx.activeTexUnit];
    if (texId == 0) return;

    MTLPixelFormat fmt = choosePixelFormat(internalformat, format, type);
    MTLTextureDescriptor* desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:fmt
                                                                                    width:static_cast<NSUInteger>(width)
                                                                                   height:static_cast<NSUInteger>(height)
                                                                                mipmapped:NO];
    desc.usage = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget;
#if TARGET_OS_IPHONE
    desc.storageMode = MTLStorageModeShared;
#else
    desc.storageMode = ctx.device.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
#endif

    id<MTLTexture> tex = [ctx.device newTextureWithDescriptor:desc];
    size_t bpp = bytesPerPixel(fmt);
    size_t rowBytes = static_cast<size_t>(width) * bpp;

    if (pixels != nullptr) {
        if (format == GL_RGB && type == GL_UNSIGNED_BYTE && fmt == MTLPixelFormatRGBA8Unorm) {
            std::vector<uint8_t> rgba(static_cast<size_t>(width) * static_cast<size_t>(height) * 4);
            const uint8_t* src = static_cast<const uint8_t*>(pixels);
            for (size_t i = 0, n = static_cast<size_t>(width) * static_cast<size_t>(height); i < n; ++i) {
                rgba[i * 4 + 0] = src[i * 3 + 0];
                rgba[i * 4 + 1] = src[i * 3 + 1];
                rgba[i * 4 + 2] = src[i * 3 + 2];
                rgba[i * 4 + 3] = 255;
            }
            [tex replaceRegion:MTLRegionMake2D(0, 0, static_cast<NSUInteger>(width), static_cast<NSUInteger>(height))
                   mipmapLevel:0
                     withBytes:rgba.data()
                   bytesPerRow:rowBytes];
        } else {
            [tex replaceRegion:MTLRegionMake2D(0, 0, static_cast<NSUInteger>(width), static_cast<NSUInteger>(height))
                   mipmapLevel:0
                     withBytes:pixels
                   bytesPerRow:rowBytes];
        }
    } else {
        std::vector<uint8_t> zeros(rowBytes * static_cast<size_t>(height), 0);
        [tex replaceRegion:MTLRegionMake2D(0, 0, static_cast<NSUInteger>(width), static_cast<NSUInteger>(height))
               mipmapLevel:0
                 withBytes:zeros.data()
               bytesPerRow:rowBytes];
    }

    auto& obj = ctx.textures[texId];
    obj.target = target;
    obj.mtl = tex;
    obj.pixelFormat = fmt;
    obj.width = width;
    obj.height = height;
    obj.depth = 1;
}

void glTexImage3D(GLenum target, GLint /*level*/, GLint internalformat, GLsizei width, GLsizei height, GLsizei depth, GLint /*border*/, GLenum format, GLenum type, const void* pixels) {
    auto& ctx = glCtx();
    if (!ctx.device || width <= 0 || height <= 0 || depth <= 0) return;
    GLuint texId = ctx.boundTex3D[ctx.activeTexUnit];
    if (texId == 0) return;

    MTLPixelFormat fmt = choosePixelFormat(internalformat, format, type);
    MTLTextureDescriptor* desc = [[MTLTextureDescriptor alloc] init];
    desc.textureType = MTLTextureType3D;
    desc.pixelFormat = fmt;
    desc.width = static_cast<NSUInteger>(width);
    desc.height = static_cast<NSUInteger>(height);
    desc.depth = static_cast<NSUInteger>(depth);
    desc.usage = MTLTextureUsageShaderRead;
#if TARGET_OS_IPHONE
    desc.storageMode = MTLStorageModeShared;
#else
    desc.storageMode = ctx.device.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
#endif

    id<MTLTexture> tex = [ctx.device newTextureWithDescriptor:desc];
    size_t bpp = bytesPerPixel(fmt);
    size_t rowBytes = static_cast<size_t>(width) * bpp;
    size_t imgBytes = rowBytes * static_cast<size_t>(height);

    if (pixels != nullptr) {
        if (format == GL_RGB && type == GL_UNSIGNED_BYTE && fmt == MTLPixelFormatRGBA8Unorm) {
            size_t count = static_cast<size_t>(width) * static_cast<size_t>(height) * static_cast<size_t>(depth);
            std::vector<uint8_t> rgba(count * 4);
            const uint8_t* src = static_cast<const uint8_t*>(pixels);
            for (size_t i = 0; i < count; ++i) {
                rgba[i * 4 + 0] = src[i * 3 + 0];
                rgba[i * 4 + 1] = src[i * 3 + 1];
                rgba[i * 4 + 2] = src[i * 3 + 2];
                rgba[i * 4 + 3] = 255;
            }
            [tex replaceRegion:MTLRegionMake3D(0, 0, 0, static_cast<NSUInteger>(width), static_cast<NSUInteger>(height), static_cast<NSUInteger>(depth))
                   mipmapLevel:0
                         slice:0
                     withBytes:rgba.data()
                   bytesPerRow:rowBytes
                 bytesPerImage:imgBytes];
        } else {
            [tex replaceRegion:MTLRegionMake3D(0, 0, 0, static_cast<NSUInteger>(width), static_cast<NSUInteger>(height), static_cast<NSUInteger>(depth))
                   mipmapLevel:0
                         slice:0
                     withBytes:pixels
                   bytesPerRow:rowBytes
                 bytesPerImage:imgBytes];
        }
    }

    auto& obj = ctx.textures[texId];
    obj.target = target;
    obj.mtl = tex;
    obj.pixelFormat = fmt;
    obj.width = width;
    obj.height = height;
    obj.depth = depth;
}

void glTexParameteri(GLenum target, GLenum pname, GLint param) {
    auto& ctx = glCtx();
    GLuint id = (target == GL_TEXTURE_3D) ? ctx.boundTex3D[ctx.activeTexUnit] : ctx.boundTex2D[ctx.activeTexUnit];
    if (id == 0) return;
    auto& sp = ctx.textures[id].defaultSampler;
    switch (pname) {
        case GL_TEXTURE_MIN_FILTER: sp.minFilter = param; break;
        case GL_TEXTURE_MAG_FILTER: sp.magFilter = param; break;
        case GL_TEXTURE_WRAP_S: sp.wrapS = param; break;
        case GL_TEXTURE_WRAP_T: sp.wrapT = param; break;
        case GL_TEXTURE_WRAP_R: sp.wrapR = param; break;
        default: break;
    }
}

void glUniform1fv(GLint location, GLsizei count, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 4, count);
}

void glUniform1iv(GLint location, GLsizei count, const GLint* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    auto& slot = pit->second.uniforms[location];
    if (slot.kind != UniformKind::Value) {
        slot.samplerUnit = value[0];
    } else {
        writeUniformBytes(slot, pit->second, value, 4, count);
    }
}

void glUniform2fv(GLint location, GLsizei count, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 8, count);
}

void glUniform2iv(GLint location, GLsizei count, const GLint* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 8, count);
}

void glUniform3fv(GLint location, GLsizei count, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 12, count);
}

void glUniform3iv(GLint location, GLsizei count, const GLint* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 12, count);
}

void glUniform4fv(GLint location, GLsizei count, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 16, count);
}

void glUniform4iv(GLint location, GLsizei count, const GLint* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    writeUniformBytes(pit->second.uniforms[location], pit->second, value, 16, count);
}

void glUniformMatrix3x4fv(GLint location, GLsizei count, GLboolean transpose, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    if (!transpose) {
        writeUniformBytes(pit->second.uniforms[location], pit->second, value, 48, count);
        return;
    }
    std::vector<float> tmp(static_cast<size_t>(count) * 12);
    for (GLsizei m = 0; m < count; ++m) {
        const float* in = value + m * 12;
        float* out = tmp.data() + m * 12;
        for (int r = 0; r < 4; ++r) {
            for (int c = 0; c < 3; ++c) {
                out[c * 4 + r] = in[r * 3 + c];
            }
        }
    }
    writeUniformBytes(pit->second.uniforms[location], pit->second, tmp.data(), 48, count);
}

void glUniformMatrix4fv(GLint location, GLsizei count, GLboolean transpose, const GLfloat* value) {
    auto& ctx = glCtx();
    auto pit = ctx.programs.find(ctx.activeProgram);
    if (pit == ctx.programs.end() || location < 0 || static_cast<size_t>(location) >= pit->second.uniforms.size() || !value) return;
    if (!transpose) {
        writeUniformBytes(pit->second.uniforms[location], pit->second, value, 64, count);
        return;
    }
    std::vector<float> tmp(static_cast<size_t>(count) * 16);
    for (GLsizei m = 0; m < count; ++m) {
        const float* in = value + m * 16;
        float* out = tmp.data() + m * 16;
        for (int r = 0; r < 4; ++r) {
            for (int c = 0; c < 4; ++c) {
                out[c * 4 + r] = in[r * 4 + c];
            }
        }
    }
    writeUniformBytes(pit->second.uniforms[location], pit->second, tmp.data(), 64, count);
}

void glUseProgram(GLuint program) {
    glCtx().activeProgram = program;
}

void glValidateProgram(GLuint /*program*/) {
    // Validated during glLinkProgram via Naga + Metal compiler.
}

void glVertexAttrib4f(GLuint index, GLfloat x, GLfloat y, GLfloat z, GLfloat w) {
    if (index < kMaxVertexAttribs) {
        auto& c = glCtx().constantAttribs[index];
        c[0] = x;
        c[1] = y;
        c[2] = z;
        c[3] = w;
    }
}

void glVertexAttribIPointer(GLuint index, GLint size, GLenum type, GLsizei stride, const void* pointer) {
    if (index >= kMaxVertexAttribs) return;
    auto& ctx = glCtx();
    auto& va = ctx.currentVao().attribs[index];
    va.size = size;
    va.type = type;
    va.normalized = false;
    va.stride = stride;
    va.offset = reinterpret_cast<uintptr_t>(pointer);
    va.bufferId = ctx.boundArrayBuffer;
    va.isInteger = true;
}

void glVertexAttribPointer(GLuint index, GLint size, GLenum type, GLboolean normalized, GLsizei stride, const void* pointer) {
    if (index >= kMaxVertexAttribs) return;
    auto& ctx = glCtx();
    auto& va = ctx.currentVao().attribs[index];
    va.size = size;
    va.type = type;
    va.normalized = (normalized != GL_FALSE);
    va.stride = stride;
    va.offset = reinterpret_cast<uintptr_t>(pointer);
    va.bufferId = ctx.boundArrayBuffer;
    va.isInteger = false;
}

void glViewport(GLint x, GLint y, GLsizei width, GLsizei height) {
    auto& ctx = glCtx();
    ctx.vpX = x;
    ctx.vpY = y;
    ctx.vpW = width;
    ctx.vpH = height;
}

GLenum glGetError(void) {
    return 0;
}

void glPixelStorei(GLenum /*pname*/, GLint /*param*/) {}

void glReadPixels(GLint /*x*/, GLint /*y*/, GLsizei /*width*/, GLsizei /*height*/, GLenum /*format*/, GLenum /*type*/, void* /*data*/) {}

} // extern "C"
