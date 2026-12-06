// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaSharedUI
import SwiftUI
import UIKit

extension IosPlaybackController: @unchecked @retroactive Sendable {}

@main
struct AlpacaApp: App {
    private let core: IosCoreBridge
    private let audio: IosAudioPlayer
    private let playbackController: IosPlaybackController

    init() {
        let bridge = IosCoreBridge()
        let player = IosAudioPlayer { [weak bridge] location in
            bridge?.resolveStream(location: location)
        }
        let controller = IosPlaybackController(
            onTogglePlayPause: { [weak player] in player?.togglePlayPause() },
            onStop: { [weak player] in player?.stop() },
            onNext: { [weak player] in player?.next() },
            onPrevious: { [weak player] in player?.previous() },
            onSeek: { [weak player] ms in player?.seek(toMs: ms.int32Value) },
            onVolume: { [weak player] raw in player?.setVolume(raw.int32Value) },
            onPlayTrack: { [weak player] idx in player?.playTrack(at: idx.int32Value) },
            onShuffle: { [weak player] on in player?.setShuffle(on.boolValue) },
            onRepeat: { [weak player] on in player?.setRepeat(on.boolValue) }
        )
        player.onStateChanged = { [weak controller] location, title, artist, active in
            DispatchQueue.main.async {
                controller?.updateNowPlaying(location: location, title: title, artist: artist, active: active)
            }
        }
        player.onSkinSync = { [weak bridge] title, posMs, lenMs, status in
            bridge?.syncSkinPlayback(title: title, positionMs: posMs, lengthMs: lenMs, status: status)
        }
        player.onPlaylistSync = { [weak bridge] tracks, currentIndex in
            bridge?.syncSkinPlaylist(tracks: tracks, currentIndex: currentIndex)
        }
        bridge.onLibraryUpdated = { [weak controller] in
            DispatchQueue.main.async {
                controller?.bumpRevision()
            }
        }
        bridge.syncSourcesInBackground()

        self.core = bridge
        self.audio = player
        self.playbackController = controller
    }

    var body: some Scene {
        WindowGroup {
            AlpacaComposeRootView(
                core: core,
                playback: playbackController,
                onEffectJson: { [audio] json in
                    audio.handleEffectJson(json)
                }
            )
            .ignoresSafeArea()
        }
    }
}

private struct AlpacaComposeRootView: UIViewControllerRepresentable {
    let core: IosCoreBridge
    let playback: IosPlaybackController
    let onEffectJson: (String) -> Void

    func makeUIViewController(context: Context) -> UIViewController {
        AlpacaIosHostKt.makeAlpacaRootViewController(
            callbacks: core,
            playback: playback,
            onEffectJson: onEffectJson
        )
    }

    func updateUIViewController(_ uiViewController: UIViewController, context: Context) {}
}
