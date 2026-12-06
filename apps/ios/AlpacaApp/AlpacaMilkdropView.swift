// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaMilkdropMetal
import Metal
import MetalKit
import SwiftUI

struct BuiltinMilkdropPreset {
    let name: String
    /// `nil` uses projectM's built-in IdlePreset (initial state).
    let data: String?
}

private let kBuiltinPresets: [BuiltinMilkdropPreset] = [
    BuiltinMilkdropPreset(
        name: "Alpaca Metal — Warp + Comp Shader",
        data: """
        MILKDROP_PRESET_VERSION=201
        PSVERSION=2
        PSVERSION_WARP=2
        PSVERSION_COMP=2
        [preset00]
        fRating=5.000
        fGammaAdj=1.800
        fDecay=0.960
        fVideoEchoZoom=1.000
        fVideoEchoAlpha=0.000
        nVideoEchoOrientation=0
        nWaveMode=0
        bAdditiveWaves=1
        bWaveDots=0
        bWaveThick=1
        bModWaveAlphaByVolume=0
        bMaximizeWaveColor=1
        bTexWrap=1
        bDarkenCenter=0
        bRedBlueStereo=0
        bBrighten=0
        bDarken=0
        bSolarize=0
        bInvert=0
        fWaveAlpha=0.900
        fWaveScale=1.200
        fWaveSmoothing=0.600
        fWaveParam=0.000
        fModWaveAlphaStart=0.750
        fModWaveAlphaEnd=0.950
        fWarpAnimSpeed=1.000
        fWarpScale=1.331
        fZoomExponent=1.00000
        fShader=0.000
        zoom=1.01500
        rot=0.02000
        cx=0.500
        cy=0.500
        dx=0.00000
        dy=0.00000
        warp=0.12000
        sx=1.00000
        sy=1.00000
        wave_r=0.350
        wave_g=0.850
        wave_b=1.000
        wave_x=0.500
        wave_y=0.500
        ob_size=0.010
        ob_r=0.050
        ob_g=0.100
        ob_b=0.200
        ob_a=0.400
        ib_size=0.010
        ib_r=0.250
        ib_g=0.250
        ib_b=0.250
        ib_a=0.000
        nMotionVectorsX=24.000
        nMotionVectorsY=16.000
        mv_dx=0.000
        mv_dy=0.000
        mv_l=1.200
        mv_r=0.400
        mv_g=0.950
        mv_b=0.850
        mv_a=0.450
        per_frame_1=wave_r = 0.55 + 0.45 * sin(time * 0.9);
        per_frame_2=wave_g = 0.55 + 0.45 * sin(time * 1.3 + 2.1);
        per_frame_3=wave_b = 0.55 + 0.45 * sin(time * 1.7 + 4.2);
        per_frame_4=rot = 0.025 * sin(time * 0.4) + 0.03 * (bass_att - 1.0);
        per_frame_5=zoom = 1.018 + 0.025 * max(0, bass - 0.8);
        per_pixel_1=zoom = zoom + 0.015 * sin(rad * 8.0 - time * 2.5);
        warp_1=`shader_body
        warp_2=`{
        warp_3=`    float2 d = uv - 0.5;
        warp_4=`    float r = length(d);
        warp_5=`    float a = atan2(d.y, d.x) + 0.03 * sin(r * 10.0 - time * 1.5);
        warp_6=`    float2 warped = 0.5 + float2(cos(a), sin(a)) * (r * 0.985);
        warp_7=`    float3 col = tex2D(sampler_main, warped).xyz;
        warp_8=`    float3 noise = tex2D(sampler_noise_lq, uv * 2.0 + float2(time * 0.05, -time * 0.03)).xyz;
        warp_9=`    ret = col * 0.965 + (noise - 0.5) * 0.015;
        warp_10=`}
        comp_1=`shader_body
        comp_2=`{
        comp_3=`    float3 main_col = tex2D(sampler_main, uv).xyz;
        comp_4=`    float3 glow = GetBlur1(uv) * 0.55;
        comp_5=`    ret = main_col + glow;
        comp_6=`    ret = pow(saturate(ret), 0.92);
        comp_7=`}
        """
    ),
    BuiltinMilkdropPreset(
        name: "Alpaca Classic — Spiral Wave + Motion Vectors",
        data: """
        MILKDROP_PRESET_VERSION=201
        [preset00]
        fRating=5.000
        fGammaAdj=1.900
        fDecay=0.955
        fVideoEchoZoom=1.007
        fVideoEchoAlpha=0.350
        nVideoEchoOrientation=1
        nWaveMode=4
        bAdditiveWaves=1
        bWaveDots=0
        bWaveThick=1
        bModWaveAlphaByVolume=0
        bMaximizeWaveColor=1
        bTexWrap=1
        bDarkenCenter=0
        bRedBlueStereo=0
        bBrighten=0
        bDarken=0
        bSolarize=0
        bInvert=0
        fWaveAlpha=1.000
        fWaveScale=1.600
        fWaveSmoothing=0.500
        fWaveParam=0.000
        fWarpAnimSpeed=1.000
        fWarpScale=1.772
        fZoomExponent=1.00000
        fShader=0.000
        zoom=1.03000
        rot=0.04000
        cx=0.500
        cy=0.500
        dx=0.00000
        dy=0.00000
        warp=0.35000
        sx=1.00000
        sy=1.00000
        wave_r=1.000
        wave_g=0.550
        wave_b=0.200
        wave_x=0.500
        wave_y=0.500
        nMotionVectorsX=32.000
        nMotionVectorsY=24.000
        mv_l=1.500
        mv_r=1.000
        mv_g=0.750
        mv_b=0.300
        mv_a=0.600
        per_frame_1=wave_r = 0.6 + 0.4 * sin(time * 1.1);
        per_frame_2=wave_g = 0.6 + 0.4 * sin(time * 0.7 + 2.0);
        per_frame_3=wave_b = 0.6 + 0.4 * sin(time * 1.5 + 4.0);
        per_frame_4=rot = 0.04 * cos(time * 0.35);
        per_frame_5=zoom = 1.02 + 0.03 * sin(time * 0.8);
        per_pixel_1=rot = rot + 0.06 * (1.0 - rad);
        wavecode_0_enabled=1
        wavecode_0_samples=256
        wavecode_0_sep=0
        wavecode_0_bSpectrum=0
        wavecode_0_bUseDots=0
        wavecode_0_bDrawThick=1
        wavecode_0_bAdditive=1
        wavecode_0_scaling=1.00000
        wavecode_0_smoothing=0.50000
        wavecode_0_r=0.300
        wavecode_0_g=0.950
        wavecode_0_b=0.750
        wavecode_0_a=1.000
        wave_0_per_point1=a = sample * 6.28318 * 3.0 + time * 1.4;
        wave_0_per_point2=r0 = 0.14 + 0.24 * sample + value1 * 0.12;
        wave_0_per_point3=x = 0.5 + cos(a) * r0;
        wave_0_per_point4=y = 0.5 + sin(a) * r0;
        wave_0_per_point5=r = 0.5 + 0.5 * sin(sample * 6.28 + time);
        wave_0_per_point6=g = 0.5 + 0.5 * sin(sample * 6.28 + time + 2.09);
        wave_0_per_point7=b = 0.5 + 0.5 * sin(sample * 6.28 + time + 4.18);
        """
    ),
    BuiltinMilkdropPreset(
        name: "projectM Built-in Idle Preset",
        data: nil
    ),
]

struct AlpacaMilkdropOverlay: View {
    let onClose: () -> Void

    @State private var presetIndex: Int = 0
    @State private var showControls: Bool = true

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            AlpacaMilkdropMetalView(presetIndex: presetIndex)
                .ignoresSafeArea()
                .contentShape(Rectangle())
                .onTapGesture {
                    withAnimation(.easeInOut(duration: 0.2)) {
                        showControls.toggle()
                    }
                }

            if showControls {
                VStack {
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("MILKDROP · METAL")
                                .font(.caption2.weight(.bold))
                                .foregroundStyle(Color(red: 0.72, green: 0.96, blue: 0.30))
                            Text(kBuiltinPresets[presetIndex].name)
                                .font(.footnote.weight(.medium))
                                .foregroundStyle(.white)
                                .lineLimit(1)
                        }

                        Spacer()

                        Button {
                            presetIndex = (presetIndex + 1) % kBuiltinPresets.count
                        } label: {
                            Label("Next", systemImage: "forward.end.fill")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .background(.ultraThinMaterial, in: Capsule())
                        }
                        .foregroundStyle(.white)

                        Button(action: onClose) {
                            Image(systemName: "xmark")
                                .font(.caption.weight(.bold))
                                .padding(8)
                                .background(.ultraThinMaterial, in: Circle())
                        }
                        .foregroundStyle(.white)
                    }
                    .padding(.horizontal, 16)
                    .padding(.top, 56)
                    .padding(.bottom, 12)
                    .background(
                        LinearGradient(
                            colors: [.black.opacity(0.72), .clear],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )

                    Spacer()
                }
                .ignoresSafeArea()
                .transition(.opacity)
            }
        }
    }
}

private struct AlpacaMilkdropMetalView: UIViewRepresentable {
    let presetIndex: Int

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeUIView(context: Context) -> MTKView {
        let view = MTKView()
        guard let device = MTLCreateSystemDefaultDevice() else {
            return view
        }
        view.device = device
        view.colorPixelFormat = .bgra8Unorm
        view.framebufferOnly = false
        view.preferredFramesPerSecond = 60
        view.isPaused = false
        view.enableSetNeedsDisplay = false
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        view.delegate = context.coordinator
        context.coordinator.setup(device: device, initialPresetIndex: presetIndex)
        return view
    }

    func updateUIView(_ uiView: MTKView, context: Context) {
        context.coordinator.selectPreset(index: presetIndex)
    }

    static func dismantleUIView(_ uiView: MTKView, coordinator: Coordinator) {
        uiView.isPaused = true
        uiView.delegate = nil
        coordinator.teardown()
    }

    @MainActor
    final class Coordinator: NSObject, MTKViewDelegate {
        private var device: MTLDevice?
        private var commandQueue: MTLCommandQueue?
        private var handle: UnsafeMutableRawPointer?
        private var currentPresetIndex: Int = -1
        private var phase: Float = 0.0
        private var idleFramesSinceAudio: Int = 0

        func setup(device: MTLDevice, initialPresetIndex: Int) {
            self.device = device
            self.commandQueue = device.makeCommandQueue()
            self.handle = alpaca_milkdrop_create(
                Unmanaged.passUnretained(device).toOpaque(),
                720,
                1280
            )
            selectPreset(index: initialPresetIndex, smooth: false)
        }

        func selectPreset(index: Int, smooth: Bool = true) {
            guard index != currentPresetIndex else { return }
            currentPresetIndex = index
            guard let handle, index >= 0, index < kBuiltinPresets.count else { return }
            if let data = kBuiltinPresets[index].data {
                data.withCString { cstr in
                    alpaca_milkdrop_load_preset_data(handle, cstr, smooth)
                }
            } else {
                "idle://Geiss & Sperl - Feedback (projectM idle HDR mix).milk".withCString { cstr in
                    alpaca_milkdrop_load_preset_file(handle, cstr, smooth)
                }
            }
        }

        func teardown() {
            if let handle {
                alpaca_milkdrop_destroy(handle)
                self.handle = nil
            }
            commandQueue = nil
            device = nil
        }

        func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {
            guard let handle else { return }
            let w = max(1, Int32(size.width.rounded()))
            let h = max(1, Int32(size.height.rounded()))
            alpaca_milkdrop_resize(handle, w, h)
        }

        func draw(in view: MTKView) {
            guard let handle,
                  let commandQueue,
                  let drawable = view.currentDrawable,
                  let commandBuffer = commandQueue.makeCommandBuffer()
            else {
                return
            }

            let tex = drawable.texture
            let w = Int32(tex.width)
            let h = Int32(tex.height)
            guard w > 0, h > 0 else { return }

            let fed = alpaca_milkdrop_feed_core_audio(handle)
            if fed > 0 {
                idleFramesSinceAudio = 0
            } else {
                idleFramesSinceAudio += 1
                // Gentle synthetic pulse when no audio track is actively playing so
                // shaders and waveforms visibly breathe on first open.
                if idleFramesSinceAudio > 10 {
                    var synth = [Float](repeating: 0, count: 512 * 2)
                    let baseFreq: Float = 0.045
                    for i in 0..<512 {
                        let t = phase + Float(i) * baseFreq
                        let beat = 0.45 + 0.35 * sin(phase * 0.015)
                        let l = (sin(t) * 0.45 + sin(t * 2.13) * 0.25 + sin(t * 0.37) * 0.30) * beat
                        let r = (sin(t * 1.02 + 0.6) * 0.45 + sin(t * 2.09) * 0.25 + cos(t * 0.37) * 0.30) * beat
                        synth[i * 2] = l
                        synth[i * 2 + 1] = r
                    }
                    phase += 512.0 * baseFreq
                    synth.withUnsafeBufferPointer { buf in
                        if let base = buf.baseAddress {
                            alpaca_milkdrop_add_pcm(handle, base, 512)
                        }
                    }
                }
            }

            alpaca_milkdrop_render_frame(
                handle,
                Unmanaged.passUnretained(commandBuffer).toOpaque(),
                Unmanaged.passUnretained(tex).toOpaque(),
                w,
                h
            )

            commandBuffer.present(drawable)
            commandBuffer.commit()
        }
    }
}
