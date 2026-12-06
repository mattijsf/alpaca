// SPDX-License-Identifier: GPL-3.0-or-later

import AVFoundation
import Foundation
import MediaPlayer

private struct EffectEnvelope: Decodable {
    let type: String
    let tracks: [EffectTrack]?
    let from: Int?
}

private struct EffectTrack: Decodable {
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

/// Thin iOS audio playback + Now Playing / lock-screen controls host driven by `core/mobile` effects.
final class IosAudioPlayer: @unchecked Sendable {
    private let player = AVPlayer()
    private let streamResolver: @Sendable (String) -> (URL, [String: String])?
    private var queue: [EffectTrack] = []
    private var currentIndex: Int = 0
    private var isPlaying: Bool = false
    private var shuffleEnabled: Bool = false
    private var repeatEnabled: Bool = false
    private var timeObserver: Any?

    var onStateChanged: ((String?, String?, String?, Bool) -> Void)?
    var onSkinSync: ((String, Int32, Int32, UInt8) -> Void)?
    var onPlaylistSync: (([(String, Int32)], Int32) -> Void)?

    init(streamResolver: @escaping @Sendable (String) -> (URL, [String: String])?) {
        self.streamResolver = streamResolver
        configureAudioSession()
        configureRemoteCommands()
        NotificationCenter.default.addObserver(
            forName: .AVPlayerItemDidPlayToEndTime,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.next()
        }
        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.25, preferredTimescale: 600),
            queue: .main
        ) { [weak self] _ in
            self?.emitSkinSync()
        }
    }

    func handleEffectJson(_ json: String) {
        guard let data = json.data(using: .utf8),
              let envelope = try? JSONDecoder().decode(EffectEnvelope.self, from: data)
        else { return }

        switch envelope.type {
        case "play_tracks":
            guard let tracks = envelope.tracks, !tracks.isEmpty else { return }
            queue = tracks
            currentIndex = min(max(0, envelope.from ?? 0), tracks.count - 1)
            emitPlaylistSync()
            playCurrent()
        case "enqueue_tracks":
            guard let tracks = envelope.tracks, !tracks.isEmpty else { return }
            queue.append(contentsOf: tracks)
            emitPlaylistSync()
            if !isPlaying && queue.count == tracks.count {
                currentIndex = 0
                playCurrent()
            }
        default:
            break
        }
    }

    func togglePlayPause() {
        if isPlaying {
            player.pause()
            isPlaying = false
        } else if currentIndex < queue.count {
            player.play()
            isPlaying = true
        }
        emitState()
    }

    func stop() {
        player.pause()
        player.seek(to: .zero)
        isPlaying = false
        emitState()
    }

    func next() {
        guard !queue.isEmpty else { return }
        if shuffleEnabled && queue.count > 1 {
            var nextIdx = Int.random(in: 0..<queue.count)
            if nextIdx == currentIndex {
                nextIdx = (currentIndex + 1) % queue.count
            }
            currentIndex = nextIdx
            playCurrent()
        } else if currentIndex + 1 < queue.count {
            currentIndex += 1
            playCurrent()
        } else if repeatEnabled {
            currentIndex = 0
            playCurrent()
        } else {
            player.pause()
            isPlaying = false
            emitState()
        }
    }

    func previous() {
        guard !queue.isEmpty else { return }
        if currentIndex > 0 {
            currentIndex -= 1
            playCurrent()
        } else if repeatEnabled && queue.count > 1 {
            currentIndex = queue.count - 1
            playCurrent()
        } else {
            player.seek(to: .zero)
            emitSkinSync()
        }
    }

    func seek(toMs ms: Int32) {
        let clamped = max(0, ms)
        let target = CMTime(value: CMTimeValue(clamped), timescale: 1000)
        player.seek(to: target) { [weak self] _ in
            self?.emitSkinSync()
        }
    }

    func playTrack(at index: Int32) {
        let idx = Int(index)
        guard idx >= 0, idx < queue.count else { return }
        currentIndex = idx
        playCurrent()
    }

    func setShuffle(_ enabled: Bool) {
        shuffleEnabled = enabled
    }

    func setRepeat(_ enabled: Bool) {
        repeatEnabled = enabled
    }

    func setVolume(_ raw: Int32) {
        player.volume = Float(min(max(0, raw), 255)) / 255.0
    }

    private func playCurrent() {
        guard currentIndex >= 0, currentIndex < queue.count else { return }
        let track = queue[currentIndex]
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self, let (url, headers) = self.streamResolver(track.location) else { return }
            let options: [String: Any] = headers.isEmpty ? [:] : ["AVURLAssetHTTPHeaderFieldsKey": headers]
            let asset = AVURLAsset(url: url, options: options)
            let item = AVPlayerItem(asset: asset)
            DispatchQueue.main.async {
                self.player.replaceCurrentItem(with: item)
                self.player.play()
                self.isPlaying = true
                self.emitState()
            }
        }
    }

    private func emitState() {
        let track = (currentIndex >= 0 && currentIndex < queue.count) ? queue[currentIndex] : nil
        onStateChanged?(track?.location, track?.title, track?.artist, isPlaying)

        var info: [String: Any] = [:]
        if let track {
            info[MPMediaItemPropertyTitle] = track.title
            info[MPMediaItemPropertyArtist] = track.artist
            if let len = track.lengthMs, len > 0 {
                info[MPMediaItemPropertyPlaybackDuration] = Double(len) / 1000.0
            }
        }
        info[MPNowPlayingInfoPropertyPlaybackRate] = isPlaying ? 1.0 : 0.0
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        emitPlaylistSync()
        emitSkinSync()
    }

    private func emitPlaylistSync() {
        let rows: [(String, Int32)] = queue.map { track in
            let label = track.artist.isEmpty ? track.title : "\(track.artist) - \(track.title)"
            return (label, Int32(track.lengthMs ?? 0))
        }
        let idx: Int32 = queue.isEmpty ? -1 : Int32(currentIndex)
        onPlaylistSync?(rows, idx)
    }

    private func emitSkinSync() {
        let track = (currentIndex >= 0 && currentIndex < queue.count) ? queue[currentIndex] : nil
        let title: String
        if let track {
            title = track.artist.isEmpty ? track.title : "\(track.artist) - \(track.title)"
        } else {
            title = "Alpaca"
        }
        let posSec = player.currentTime().seconds
        let posMs = posSec.isFinite && posSec >= 0 ? Int32(posSec * 1000.0) : 0
        let itemDur = player.currentItem?.duration.seconds ?? 0
        let lenMs: Int32 =
            if itemDur.isFinite && itemDur > 0 {
                Int32(itemDur * 1000.0)
            } else {
                Int32(track?.lengthMs ?? 0)
            }
        let status: UInt8 =
            if isPlaying {
                1
            } else if track != nil {
                2
            } else {
                0
            }
        onSkinSync?(title, posMs, lenMs, status)
    }

    private func configureAudioSession() {
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        try? session.setActive(true)
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            self?.togglePlayPause()
            return .success
        }
        center.nextTrackCommand.addTarget { [weak self] _ in
            self?.next()
            return .success
        }
        center.previousTrackCommand.addTarget { [weak self] _ in
            self?.previous()
            return .success
        }
    }
}
