// SPDX-License-Identifier: GPL-3.0-or-later

import AVFoundation
import Foundation
import MediaPlayer
import UIKit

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

/// Ultra-thin iOS `AVAudioEngine` + `AVAudioSourceNode` output & Lock Screen host.
///
/// All decoding (Symphonia), gapless playback, 10-band Winamp EQ, Lua DSP effects, peak limiter,
/// and 75-band FFT spectrum/waveform/VU analysis run in Rust (`alpaca-player` + `alpaca-dsp`).
final class IosAudioPlayer: @unchecked Sendable {
    private let engine = AVAudioEngine()
    private var sourceNode: AVAudioSourceNode?
    private let scratchCapacity = 8192
    private let audioScratch: UnsafeMutablePointer<Float>
    private var currentSampleRate: Double = 0
    private var isEngineRunning: Bool = false
    private var lastPlaying: Bool = false
    private var wasPlayingBeforeInterruption: Bool = false
    private var lastNpLocation: String?
    private var lastNpTitle: String = ""
    private var lastNpArtist: String = ""
    private var lastNpLengthMs: Int32 = -1
    private var lastNpPlaying: Bool = false
    private var lastNpHasArtwork: Bool = false
    private var lastNpPositionMs: Int32 = 0
    private var lastNpUpdateTime: TimeInterval = 0

    private let artQueue = DispatchQueue(label: "nl.mattix.alpaca.lockscreen-art", qos: .utility)
    private let artLock = NSLock()
    private var lastArtLocation: String?
    private var cachedArtwork: MPMediaItemArtwork?

    private let onPlayTracks: (String, UInt32) -> Void
    private let onEnqueueTracks: (String) -> Void
    private let onTogglePlayPause: () -> Void
    private let onPlay: () -> Void
    private let onPause: () -> Void
    private let onStop: () -> Void
    private let onNext: () -> Void
    private let onPrevious: () -> Void
    private let onSeekToMs: (Int32) -> Void
    private let coverBytesProvider: (String) -> Data?

    init(
        onPlayTracks: @escaping (String, UInt32) -> Void,
        onEnqueueTracks: @escaping (String) -> Void,
        onTogglePlayPause: @escaping () -> Void,
        onPlay: @escaping () -> Void,
        onPause: @escaping () -> Void,
        onStop: @escaping () -> Void,
        onNext: @escaping () -> Void,
        onPrevious: @escaping () -> Void,
        onSeekToMs: @escaping (Int32) -> Void,
        coverBytesProvider: @escaping (String) -> Data?
    ) {
        self.audioScratch = UnsafeMutablePointer<Float>.allocate(capacity: 8192)
        self.onPlayTracks = onPlayTracks
        self.onEnqueueTracks = onEnqueueTracks
        self.onTogglePlayPause = onTogglePlayPause
        self.onPlay = onPlay
        self.onPause = onPause
        self.onStop = onStop
        self.onNext = onNext
        self.onPrevious = onPrevious
        self.onSeekToMs = onSeekToMs
        self.coverBytesProvider = coverBytesProvider
        configureAudioSession()
        configureRemoteCommands()
        observeAudioSessionNotifications()
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
        engine.stop()
        audioScratch.deallocate()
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

    /// Synchronizes `AVAudioEngine` and `MPNowPlayingInfoCenter` (including album art & seek bar)
    /// with `alpaca-player`'s live state.
    func syncFromCore(
        running: Bool,
        sampleRate: UInt32,
        location: String?,
        title: String,
        artist: String,
        positionMs: Int32,
        lengthMs: Int32,
        playing: Bool
    ) {
        lastPlaying = playing
        let rate = Double(max(8000, sampleRate))
        if running {
            if !isEngineRunning || currentSampleRate != rate {
                startEngine(sampleRate: rate)
            }
        } else if isEngineRunning {
            engine.pause()
            isEngineRunning = false
        }

        let artwork = resolveArtwork(for: location)
        let hasArt = artwork != nil
        let now = ProcessInfo.processInfo.systemUptime
        let elapsedSincePush = now - lastNpUpdateTime
        let expectedPos = lastNpPlaying ? lastNpPositionMs + Int32(elapsedSincePush * 1000.0) : lastNpPositionMs
        let metadataChanged =
            location != lastNpLocation ||
            title != lastNpTitle ||
            artist != lastNpArtist ||
            lengthMs != lastNpLengthMs ||
            playing != lastNpPlaying ||
            hasArt != lastNpHasArtwork
        let seekJumped = abs(positionMs - expectedPos) > 1500
        guard metadataChanged || seekJumped || elapsedSincePush >= 5.0 else {
            return
        }
        lastNpLocation = location
        lastNpTitle = title
        lastNpArtist = artist
        lastNpLengthMs = lengthMs
        lastNpPlaying = playing
        lastNpHasArtwork = hasArt
        lastNpPositionMs = positionMs
        lastNpUpdateTime = now

        var info: [String: Any] = [
            MPMediaItemPropertyTitle: title,
            MPMediaItemPropertyArtist: artist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(max(0, positionMs)) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: playing ? 1.0 : 0.0,
        ]
        if lengthMs > 0 {
            info[MPMediaItemPropertyPlaybackDuration] = Double(lengthMs) / 1000.0
        }
        if let artwork {
            info[MPMediaItemPropertyArtwork] = artwork
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    private func resolveArtwork(for location: String?) -> MPMediaItemArtwork? {
        artLock.lock()
        let current = lastArtLocation
        let cached = cachedArtwork
        if current == location {
            artLock.unlock()
            return cached
        }
        lastArtLocation = location
        cachedArtwork = nil
        artLock.unlock()

        guard let loc = location, !loc.isEmpty else { return nil }
        let loader = coverBytesProvider
        artQueue.async { [weak self] in
            guard let self, let data = loader(loc), let image = UIImage(data: data) else { return }
            let art = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
            self.artLock.lock()
            if self.lastArtLocation == loc {
                self.cachedArtwork = art
            }
            self.artLock.unlock()
        }
        return nil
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
            interleaved: false
        ) else { return }

        // Pre-allocated scratch buffer owned by self (no heap allocation on CoreAudio render thread).
        let scratchCap = scratchCapacity
        let scratch = audioScratch
        let node = AVAudioSourceNode(format: format) { _, _, frameCount, audioBufferList -> OSStatus in
            let buffers = UnsafeMutableAudioBufferListPointer(audioBufferList)
            let frames = Int(frameCount)
            guard buffers.count >= 2,
                  let leftData = buffers[0].mData?.assumingMemoryBound(to: Float.self),
                  let rightData = buffers[1].mData?.assumingMemoryBound(to: Float.self)
            else { return noErr }

            var done = 0
            let maxChunkFrames = scratchCap / 2
            while done < frames {
                let chunk = min(frames - done, maxChunkFrames)
                _ = alpaca_mobile_audio_fill(scratch, UInt32(chunk * 2))
                for i in 0..<chunk {
                    leftData[done + i] = scratch[i * 2]
                    rightData[done + i] = scratch[i * 2 + 1]
                }
                done += chunk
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

    private func observeAudioSessionNotifications() {
        let nc = NotificationCenter.default
        nc.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: AVAudioSession.sharedInstance(),
            queue: nil
        ) { [weak self] notification in
            guard let self,
                  let raw = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: raw)
            else { return }
            switch type {
            case .began:
                self.wasPlayingBeforeInterruption = self.lastPlaying
                if self.lastPlaying {
                    self.onPause()
                }
            case .ended:
                try? AVAudioSession.sharedInstance().setActive(true)
                let optRaw = notification.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
                let options = AVAudioSession.InterruptionOptions(rawValue: optRaw)
                if options.contains(.shouldResume) && self.wasPlayingBeforeInterruption {
                    self.onPlay()
                }
                self.wasPlayingBeforeInterruption = false
            @unknown default:
                break
            }
        }

        nc.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: AVAudioSession.sharedInstance(),
            queue: nil
        ) { [weak self] notification in
            guard let self,
                  let raw = notification.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
                  let reason = AVAudioSession.RouteChangeReason(rawValue: raw)
            else { return }
            if reason == .oldDeviceUnavailable && self.lastPlaying {
                self.onPause()
            }
        }
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            self?.onTogglePlayPause()
            return .success
        }
        center.playCommand.addTarget { [weak self] _ in
            self?.onPlay()
            return .success
        }
        center.pauseCommand.addTarget { [weak self] _ in
            self?.onPause()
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
        center.changePlaybackPositionCommand.isEnabled = true
        center.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let posEvent = event as? MPChangePlaybackPositionCommandEvent else {
                return .commandFailed
            }
            self?.onSeekToMs(Int32(max(0, posEvent.positionTime * 1000.0)))
            return .success
        }
    }
}
