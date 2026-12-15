// SPDX-License-Identifier: GPL-3.0-or-later

import CoreGraphics
import Foundation
import SwiftUI
import UIKit

@_silgen_name("alpaca_avs_create")
private func alpacaAvsCreate(_ width: UInt32, _ height: UInt32) -> UnsafeMutableRawPointer?

@_silgen_name("alpaca_avs_destroy")
private func alpacaAvsDestroy(_ handle: UnsafeMutableRawPointer?)

@_silgen_name("alpaca_avs_resize")
private func alpacaAvsResize(_ handle: UnsafeMutableRawPointer?, _ width: UInt32, _ height: UInt32)

@_silgen_name("alpaca_avs_load_file")
private func alpacaAvsLoadFile(_ handle: UnsafeMutableRawPointer?, _ path: UnsafePointer<CChar>?) -> Int32

@_silgen_name("alpaca_avs_render_from_player")
private func alpacaAvsRenderFromPlayer(
    _ handle: UnsafeMutableRawPointer?,
    _ outArgb: UnsafeMutablePointer<UInt32>?,
    _ outLen: UInt32
) -> UInt32

/// Owns a heap-allocated Rust `AvsRunner` handle so it can be destroyed cleanly in Swift 6.
private final class AvsRunnerBox: @unchecked Sendable {
    let raw: UnsafeMutableRawPointer?

    init(width: UInt32, height: UInt32) {
        self.raw = alpacaAvsCreate(width, height)
    }

    deinit {
        alpacaAvsDestroy(raw)
    }
}

/// CPU-rendered Winamp AVS visualizer view backed by `core/avs` (`alpaca-avs`) via `AlpacaMobileFFI`.
final class AlpacaAvsCanvasView: UIView {
    private static let maxLongEdge = 240
    private let runner: AvsRunnerBox
    private var displayLink: CADisplayLink?
    private var renderWidth: Int = 196
    private var renderHeight: Int = 147
    private var pixelBuffer: [UInt32] = []
    private var loadedPath: String?
    private let colorSpace = CGColorSpaceCreateDeviceRGB()

    override init(frame: CGRect) {
        self.runner = AvsRunnerBox(width: UInt32(196), height: UInt32(147))
        super.init(frame: frame)
        backgroundColor = .black
        layer.magnificationFilter = .linear
        layer.contentsGravity = .resizeAspectFill
        pixelBuffer = Array(repeating: 0xFF00_0000, count: renderWidth * renderHeight)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            stop()
        }
    }

    func setPresetPath(_ path: String?) {
        guard loadedPath != path else { return }
        loadedPath = path
        guard let handle = runner.raw else { return }
        if let path, !path.isEmpty {
            _ = path.withCString { cstr in
                alpacaAvsLoadFile(handle, cstr)
            }
        } else {
            _ = alpacaAvsLoadFile(handle, nil)
        }
    }

    func setRunning(_ running: Bool) {
        if running {
            start()
        } else {
            stop()
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let w = max(Int(bounds.width), 1)
        let h = max(Int(bounds.height), 1)
        let long = max(w, h)
        let targetW: Int
        let targetH: Int
        if long <= Self.maxLongEdge {
            targetW = max(w, 32)
            targetH = max(h, 32)
        } else {
            targetW = max(w * Self.maxLongEdge / long, 32)
            targetH = max(h * Self.maxLongEdge / long, 32)
        }
        if targetW != renderWidth || targetH != renderHeight {
            renderWidth = targetW
            renderHeight = targetH
            pixelBuffer = Array(repeating: 0xFF00_0000, count: renderWidth * renderHeight)
            alpacaAvsResize(runner.raw, UInt32(renderWidth), UInt32(renderHeight))
        }
    }

    private func start() {
        guard displayLink == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 60, preferred: 30)
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    private func stop() {
        displayLink?.invalidate()
        displayLink = nil
    }

    @objc private func tick() {
        guard let handle = runner.raw else { return }
        let count = pixelBuffer.count
        guard count > 0 else { return }
        let written = pixelBuffer.withUnsafeMutableBufferPointer { buf in
            alpacaAvsRenderFromPlayer(handle, buf.baseAddress, UInt32(count))
        }
        guard written == UInt32(count) else { return }
        let byteCount = count * MemoryLayout<UInt32>.size
        let data = pixelBuffer.withUnsafeBytes { raw in
            Data(bytes: raw.baseAddress!, count: byteCount)
        }
        guard let provider = CGDataProvider(data: data as CFData) else { return }
        let bitmapInfo = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        guard let image = CGImage(
            width: renderWidth,
            height: renderHeight,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: renderWidth * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        ) else {
            return
        }
        layer.contents = image
    }
}

/// SwiftUI wrapper around [`AlpacaAvsCanvasView`].
struct AlpacaAvsView: UIViewRepresentable {
    let presetPath: String?
    let running: Bool

    func makeUIView(context: Context) -> AlpacaAvsCanvasView {
        let view = AlpacaAvsCanvasView(frame: .zero)
        view.setPresetPath(presetPath)
        view.setRunning(running)
        return view
    }

    func updateUIView(_ uiView: AlpacaAvsCanvasView, context: Context) {
        uiView.setPresetPath(presetPath)
        uiView.setRunning(running)
    }
}
