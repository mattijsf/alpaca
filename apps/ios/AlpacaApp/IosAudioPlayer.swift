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
}

/// Thin iOS audio playback + Now Playing / lock-screen controls host driven by `core/mobile` effects.
final class IosAudioPlayer: @unchecked Sendable {
    private let player = AVPlayer()
    private var queue: [EffectTrack] = []
    private var currentIndex: Int = 0
    private var isPlaying: Bool = false

    var onStateChanged: ((String?, String?, String?, Bool) -> Void)?

    init() {
        configureAudioSession()
        configureRemoteCommands()
        NotificationCenter.default.addObserver(
            forName: .AVPlayerItemDidPlayToEndTime,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.next()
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
            playCurrent()
        case "enqueue_tracks":
            guard let tracks = envelope.tracks, !tracks.isEmpty else { return }
            queue.append(contentsOf: tracks)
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

    func next() {
        guard !queue.isEmpty else { return }
        if currentIndex + 1 < queue.count {
            currentIndex += 1
            playCurrent()
        } else {
            player.pause()
            isPlaying = false
            emitState()
        }
    }

    private func playCurrent() {
        guard currentIndex >= 0, currentIndex < queue.count else { return }
        let track = queue[currentIndex]
        guard let url = URL(string: track.location) ?? URL(fileURLWithPath: track.location) as URL? else {
            return
        }
        let item = AVPlayerItem(url: url)
        player.replaceCurrentItem(with: item)
        player.play()
        isPlaying = true
        emitState()
    }

    private func emitState() {
        let track = (currentIndex >= 0 && currentIndex < queue.count) ? queue[currentIndex] : nil
        onStateChanged?(track?.location, track?.title, track?.artist, isPlaying)

        var info: [String: Any] = [:]
        if let track {
            info[MPMediaItemPropertyTitle] = track.title
            info[MPMediaItemPropertyArtist] = track.artist
        }
        info[MPNowPlayingInfoPropertyPlaybackRate] = isPlaying ? 1.0 : 0.0
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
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
    }
}
