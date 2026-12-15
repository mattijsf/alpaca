// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaMilkdropMetal
import Combine
import Metal
import MetalKit
import SwiftUI

struct MilkdropRuntimeState: Decodable, Equatable {
    var activePack: String?
    var favoritesOn: Bool = false
    var favoriteCount: Int = 0
    var shuffle: Bool = false
    var locked: Bool = false
    var autoCycleSeconds: Int = 25
    var currentPath: String?
    var currentName: String = "Built-in Idle"
    var currentPlace: String?
    var currentFavorite: Bool = false
    var currentTextureDirs: [String] = []

    enum CodingKeys: String, CodingKey {
        case activePack = "active_pack"
        case favoritesOn = "favorites_on"
        case favoriteCount = "favorite_count"
        case shuffle
        case locked
        case autoCycleSeconds = "auto_cycle_seconds"
        case currentPath = "current_path"
        case currentName = "current_name"
        case currentPlace = "current_place"
        case currentFavorite = "current_favorite"
        case currentTextureDirs = "current_texture_dirs"
    }
}

@MainActor
final class AlpacaMilkdropModel: ObservableObject {
    @Published var engine: String = "milkdrop"
    @Published var state: MilkdropRuntimeState = MilkdropRuntimeState()
    @Published var fullscreen: Bool = false
    @Published var embeddedRect: CGRect = .zero
    @Published var embeddedInSkin: Bool = false

    private weak var core: IosCoreBridge?
    private var onOpenPresets: (() -> Void)?
    private var elapsedSinceChange: Int = 0
    private var cycleTimer: Timer?

    var isVisible: Bool {
        fullscreen || (embeddedRect.width > 4 && embeddedRect.height > 4)
    }

    func attach(core: IosCoreBridge, onOpenPresets: @escaping () -> Void) {
        self.core = core
        self.onOpenPresets = onOpenPresets
        engine = core.visEngine()
        applyJson(core.milkdropStateJson())
        startCycleTimer()
    }

    func applyJson(_ json: String) {
        guard let data = json.data(using: .utf8),
              let decoded = try? JSONDecoder().decode(MilkdropRuntimeState.self, from: data)
        else { return }
        if decoded.currentPath != state.currentPath {
            elapsedSinceChange = 0
        }
        state = decoded
    }

    func updateEmbeddedSurface(rect: CGRect, inSkin: Bool) {
        if embeddedRect != rect || embeddedInSkin != inSkin {
            embeddedRect = rect
            embeddedInSkin = inSkin
        }
    }

    func nextPreset() {
        guard let core else { return }
        elapsedSinceChange = 0
        applyJson(core.milkdropNextPreset())
    }

    func previousPreset() {
        guard let core else { return }
        elapsedSinceChange = 0
        applyJson(core.milkdropPreviousPreset())
    }

    func toggleShuffle() {
        guard let core else { return }
        applyJson(core.milkdropSetShuffle(on: !state.shuffle))
    }

    func toggleLocked() {
        guard let core else { return }
        applyJson(core.milkdropSetLocked(locked: !state.locked))
    }

    func toggleCurrentFavorite() {
        guard let core, let path = state.currentPath else { return }
        applyJson(core.milkdropToggleFavorite(path: path))
    }

    func openPresets() {
        fullscreen = false
        onOpenPresets?()
    }

    private func startCycleTimer() {
        cycleTimer?.invalidate()
        cycleTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.tickCycle()
            }
        }
    }

    private func tickCycle() {
        guard isVisible, !state.locked, state.autoCycleSeconds > 0, state.currentPath != nil else {
            return
        }
        elapsedSinceChange += 1
        if elapsedSinceChange >= state.autoCycleSeconds {
            nextPreset()
        }
    }
}

/// Cuts out a bottom-right corner hit-test notch so touches on the Winamp `gen.bmp` resize grip
/// pass straight through the embedded Milkdrop Metal surface to `walkit`.
private struct EmbeddedMilkdropHitShape: Shape {
    let notch: CGFloat

    func path(in rect: CGRect) -> Path {
        let cut = min(notch, min(rect.width, rect.height) * 0.4)
        var p = Path()
        p.move(to: CGPoint(x: rect.minX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY - cut))
        p.addLine(to: CGPoint(x: rect.maxX - cut, y: rect.maxY - cut))
        p.addLine(to: CGPoint(x: rect.maxX - cut, y: rect.maxY))
        p.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
        p.closeSubpath()
        return p
    }
}

/// Hosts the single native Metal `MTKView` Milkdrop renderer seamlessly across:
/// 1. Fullscreen Milkdrop (with HUD controls + Presets drawer button),
/// 2. Live preview banner inside `AlpacaMilkdropScreen`, and
/// 3. Embedded Winamp skin Milkdrop window (`gen.bmp` frame).
struct AlpacaMilkdropLayer: View {
    @ObservedObject var model: AlpacaMilkdropModel
    @State private var showHud: Bool = true

    var body: some View {
        if model.fullscreen {
            ZStack {
                Color.black.ignoresSafeArea()

                if model.engine == "avs" {
                    AlpacaAvsView(
                        presetPath: model.state.currentPath,
                        running: true
                    )
                    .ignoresSafeArea()
                    .contentShape(Rectangle())
                    .onTapGesture {
                        withAnimation(.easeInOut(duration: 0.2)) {
                            showHud.toggle()
                        }
                    }
                } else {
                    AlpacaMilkdropMetalView(
                        presetPath: model.state.currentPath,
                        textureDirs: model.state.currentTextureDirs,
                        locked: model.state.locked
                    )
                    .ignoresSafeArea()
                    .contentShape(Rectangle())
                    .onTapGesture {
                        withAnimation(.easeInOut(duration: 0.2)) {
                            showHud.toggle()
                        }
                    }
                }

                if showHud {
                    VStack(spacing: 0) {
                        HStack(spacing: 10) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(model.engine == "avs" ? "AVS · CPU" : "MILKDROP · METAL")
                                    .font(.caption2.weight(.bold))
                                    .foregroundStyle(Color(red: 0.72, green: 0.96, blue: 0.30))
                                Text(model.state.currentName)
                                    .font(.footnote.weight(.semibold))
                                    .foregroundStyle(.white)
                                    .lineLimit(1)
                                if let place = model.state.currentPlace {
                                    Text(place)
                                        .font(.caption2)
                                        .foregroundStyle(.white.opacity(0.72))
                                        .lineLimit(1)
                                }
                            }

                            Spacer()

                            Button {
                                model.openPresets()
                            } label: {
                                Label("Presets", systemImage: "list.bullet")
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(.ultraThinMaterial, in: Capsule())
                            }
                            .foregroundStyle(.white)

                            Button {
                                model.fullscreen = false
                            } label: {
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
                                colors: [.black.opacity(0.76), .clear],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )

                        Spacer()

                        HStack(spacing: 16) {
                            hudCircleButton(systemImage: "backward.end.fill", active: false) {
                                model.previousPreset()
                            }
                            hudCircleButton(systemImage: "forward.end.fill", active: false) {
                                model.nextPreset()
                            }
                            hudCircleButton(systemImage: "shuffle", active: model.state.shuffle) {
                                model.toggleShuffle()
                            }
                            hudCircleButton(
                                systemImage: model.state.locked ? "lock.fill" : "lock.open",
                                active: model.state.locked
                            ) {
                                model.toggleLocked()
                            }
                            hudCircleButton(
                                systemImage: model.state.currentFavorite ? "star.fill" : "star",
                                active: model.state.currentFavorite,
                                disabled: model.state.currentPath == nil
                            ) {
                                model.toggleCurrentFavorite()
                            }
                        }
                        .padding(.horizontal, 18)
                        .padding(.vertical, 10)
                        .background(.ultraThinMaterial, in: Capsule())
                        .padding(.bottom, 42)
                    }
                    .ignoresSafeArea()
                    .transition(.opacity)
                }
            }
        } else if model.embeddedRect.width > 4 && model.embeddedRect.height > 4 {
            let rect = model.embeddedRect
            ZStack(alignment: .bottomTrailing) {
                if model.engine == "avs" {
                    AlpacaAvsView(
                        presetPath: model.state.currentPath,
                        running: true
                    )
                    .allowsHitTesting(false)
                } else {
                    AlpacaMilkdropMetalView(
                        presetPath: model.state.currentPath,
                        textureDirs: model.state.currentTextureDirs,
                        locked: model.state.locked
                    )
                    .allowsHitTesting(false)
                }

                Color.clear
                    .contentShape(EmbeddedMilkdropHitShape(notch: model.embeddedInSkin ? 24 : 0))
                    .onTapGesture(count: 2) {
                        if model.embeddedInSkin {
                            model.fullscreen = true
                        }
                    }
                    .onTapGesture(count: 1) {
                        model.nextPreset()
                    }
                    .onLongPressGesture {
                        if model.embeddedInSkin {
                            model.openPresets()
                        }
                    }

                if !model.embeddedInSkin {
                    Button {
                        model.fullscreen = true
                    } label: {
                        Text("Fullscreen")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(.black.opacity(0.65), in: Capsule())
                    }
                    .padding(10)
                }
            }
            .frame(width: rect.width, height: rect.height)
            .clipped()
            .position(x: rect.midX, y: rect.midY)
            .ignoresSafeArea()
        }
    }

    private func hudCircleButton(
        systemImage: String,
        active: Bool,
        disabled: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(
                    disabled
                        ? Color.white.opacity(0.35)
                        : active
                            ? Color.black
                            : Color.white
                )
                .frame(width: 36, height: 36)
                .background(
                    active
                        ? Color(red: 0.72, green: 0.96, blue: 0.30)
                        : Color.white.opacity(0.14),
                    in: Circle()
                )
        }
        .disabled(disabled)
    }
}

private struct AlpacaMilkdropMetalView: UIViewRepresentable {
    let presetPath: String?
    let textureDirs: [String]
    let locked: Bool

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
        view.preferredFramesPerSecond = max(60, UIScreen.main.maximumFramesPerSecond)
        view.isPaused = false
        view.enableSetNeedsDisplay = false
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 1)
        view.delegate = context.coordinator
        context.coordinator.setup(
            device: device,
            presetPath: presetPath,
            textureDirs: textureDirs,
            locked: locked
        )
        return view
    }

    func updateUIView(_ uiView: MTKView, context: Context) {
        context.coordinator.sync(
            presetPath: presetPath,
            textureDirs: textureDirs,
            locked: locked
        )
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
        private var loadedPath: String?
        private var didInitialLoad: Bool = false
        private var loadedTextureDirs: [String] = []
        private var phase: Float = 0.0
        private var idleFramesSinceAudio: Int = 0

        func setup(device: MTLDevice, presetPath: String?, textureDirs: [String], locked: Bool) {
            self.device = device
            self.commandQueue = device.makeCommandQueue()
            self.handle = alpaca_milkdrop_create(
                Unmanaged.passUnretained(device).toOpaque(),
                512,
                512
            )
            if let handle {
                // Rust/Swift timer drives preset transitions so projectM never drifts out of sync.
                alpaca_milkdrop_set_preset_duration(handle, 100_000.0)
                alpaca_milkdrop_set_preset_locked(handle, locked)
            }
            sync(presetPath: presetPath, textureDirs: textureDirs, locked: locked, smooth: false)
        }

        func sync(presetPath: String?, textureDirs: [String], locked: Bool, smooth: Bool = true) {
            guard let handle else { return }
            alpaca_milkdrop_set_preset_locked(handle, locked)
            if textureDirs != loadedTextureDirs {
                loadedTextureDirs = textureDirs
                applyTextureDirs(handle: handle, dirs: textureDirs)
            }
            if !didInitialLoad || presetPath != loadedPath {
                didInitialLoad = true
                loadedPath = presetPath
                let target = presetPath ?? "idle://Geiss & Sperl - Feedback (projectM idle HDR mix).milk"
                target.withCString { cstr in
                    alpaca_milkdrop_load_preset_file(handle, cstr, smooth)
                }
            }
        }

        private func applyTextureDirs(handle: UnsafeMutableRawPointer, dirs: [String]) {
            let cStrings = dirs.map { strdup($0) }
            defer { cStrings.forEach { free($0) } }
            let constPtrs: [UnsafePointer<CChar>?] = cStrings.map { UnsafePointer($0) }
            constPtrs.withUnsafeBufferPointer { buf in
                alpaca_milkdrop_set_texture_search_paths(handle, buf.baseAddress, UInt32(buf.count))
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
