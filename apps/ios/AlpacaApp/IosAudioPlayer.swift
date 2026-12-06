// SPDX-License-Identifier: GPL-3.0-or-later

import AVFoundation
import Foundation
import MediaPlayer

@_silgen_name("alpaca_mobile_audio_fill")
private func alpaca_mobile_audio_fill(_ out: UnsafeMutablePointer<Float>, _ sampleCount: UInt32) -> UInt32

private struct EffectEnvelope: Decodable {
    let type: String
    let tracks: [EffectTrack]?
    let from: Int?
}

private struct EffectTrack: Codable {
    let location: String
    let title: String
    let artist: String
    let lengthMs: Int?

    enum CodingKeys: String, CodingKey {
        case location
        case title
        case artist
        case lengthMs = "length_ms"
    }
}

/// Ultra-thin iOS `AVAudioEngine` + `AVAudioSourceNode` output & lock-screen host.
///
/// All decoding (Symphonia), gapless playback, 10-band Winamp EQ, 11 Lua DSP effects, and
/// 75-band FFT spectrum/waveform/VU analysis run in Rust (`alpaca-player` + `alpaca-dsp`).
final class IosAudioPlayer: @unchecked Sendable {
    private let engine = AVAudioEngine()
    private var sourceNode: AVAudioSourceNode?
    private var currentSampleRate: Double = 0
    private var isEngineRunning: Bool = false

    private let onPlayTracks: (String, UInt32) -> Void
    private let onEnqueueTracks: (String) -> Void
    private let onTogglePlayPause: () -> Void
    private let onStop: () -> Void
    private let onNext: () -> Void
    private let onPrevious: () -> Void

    init(
        onPlayTracks: @escaping (String, UInt32) -> Void,
        onEnqueueTracks: @escaping (String) -> Void,
        onTogglePlayPause: @escaping () -> Void,
        onStop: @escaping () -> Void,
        onNext: @escaping () -> Void,
        onPrevious: @escaping () -> Void
    ) {
        self.onPlayTracks = onPlayTracks
        self.onEnqueueTracks = onEnqueueTracks
        self.onTogglePlayPause = onTogglePlayPause
        self.onStop = onStop
        self.onNext = onNext
        self.onPrevious = onPrevious
        configureAudioSession()
        configureRemoteCommands()
    }

    func handleEffectJson(_ json: String) {
        guard let data = json.data(using: .utf8),
              let envelope = try? JSONDecoder().decode(EffectEnvelope.self, from: data)
        else { return }

        switch envelope.type {
        case "play_tracks":
            guard let tracks = envelope.tracks, !tracks.isEmpty,
                  let encoded = try? JSONEncoder().encode(tracks),
                  let tracksJson = String(data: encoded, encoding: .utf8)
            else { return }
            let start = UInt32(max(0, envelope.from ?? 0))
            onPlayTracks(tracksJson, start)
        case "enqueue_tracks":
            guard let tracks = envelope.tracks, !tracks.isEmpty,
                  let encoded = try? JSONEncoder().encode(tracks),
                  let tracksJson = String(data: encoded, encoding: .utf8)
            else { return }
            onEnqueueTracks(tracksJson)
        default:
            break
        }
    }

    /// Synchronizes `AVAudioEngine` and `MPNowPlayingInfoCenter` with `alpaca-player`'s live state.
    func syncFromCore(
        running: Bool,
        sampleRate: UInt32,
        title: String,
        artist: String,
        positionMs: Int32,
        lengthMs: Int32,
        playing: Bool
    ) {
        let rate = Double(max(8000, sampleRate))
        if running {
            if !isEngineRunning || currentSampleRate != rate {
                startEngine(sampleRate: rate)
            }
        } else if isEngineRunning {
            engine.pause()
            isEngineRunning = false
        }

        var info: [String: Any] = [
            MPMediaItemPropertyTitle: title,
            MPMediaItemPropertyArtist: artist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(max(0, positionMs)) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: playing ? 1.0 : 0.0,
        ]
        if lengthMs > 0 {
            info[MPMediaItemPropertyPlaybackDuration] = Double(lengthMs) / 1000.0
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    private func startEngine(sampleRate: Double) {
        if isEngineRunning {
            engine.stop()
            isEngineRunning = false
        }
        if let existing = sourceNode {
            engine.detach(existing)
            sourceNode = nil
        }
        guard let format = AVAudioFormat(
            commonFormat: .pcmFormatFloat32,
            sampleRate: sampleRate,
            channels: 2,
            interleaved: true
        ) else { return }

        let node = AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList -> OSStatus in
            let buffers = UnsafeMutableAudioBufferListPointer(audioBufferList)
            if let buf = buffers.first, let mData = buf.mData {
                let samples = mData.assumingMemoryBound(to: Float.self)
                _ = alpaca_mobile_audio_fill(samples, frameCount * 2)
            }
            return noErr
        }
        engine.attach(node)
        engine.connect(node, to: engine.mainMixerNode, format: format)
        sourceNode = node
        currentSampleRate = sampleRate
        do {
            try engine.start()
            isEngineRunning = true
        } catch {
            isEngineRunning = false
        }
    }

    private func configureAudioSession() {
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        try? session.setActive(true)
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            self?.onTogglePlayPause()
            return .success
        }
        center.playCommand.addTarget { [weak self] _ in
            self?.onTogglePlayPause()
            return .success
        }
        center.pauseCommand.addTarget { [weak self] _ in
            self?.onTogglePlayPause()
            return .success
        }
        center.stopCommand.addTarget { [weak self] _ in
            self?.onStop()
            return .success
        }
        center.nextTrackCommand.addTarget { [weak self] _ in
            self?.onNext()
            return .success
        }
        center.previousTrackCommand.addTarget { [weak self] _ in
            self?.onPrevious()
            return .success
        }
    }
}
