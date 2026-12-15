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
    @StateObject private var milkdropModel = AlpacaMilkdropModel()

    init() {
        let bridge = IosCoreBridge()
        let player = IosAudioPlayer(
            onPlayTracks: { [weak bridge] json, start in bridge?.playTracksJson(json, startIndex: start) },
            onEnqueueTracks: { [weak bridge] json in bridge?.enqueueTracksJson(json) },
            onTogglePlayPause: { [weak bridge] in bridge?.togglePlayPause() },
            onPlay: { [weak bridge] in bridge?.play() },
            onPause: { [weak bridge] in bridge?.pause() },
            onStop: { [weak bridge] in bridge?.stopPlayback() },
            onNext: { [weak bridge] in bridge?.nextTrack() },
            onPrevious: { [weak bridge] in bridge?.previousTrack() },
            onSeekToMs: { [weak bridge] ms in bridge?.seekToMs(ms) },
            coverBytesProvider: { [weak bridge] loc in bridge?.coverBytesData(location: loc) }
        )
        let controller = IosPlaybackController(
            onTogglePlayPause: { [weak bridge] in bridge?.togglePlayPause() },
            onStop: { [weak bridge] in bridge?.stopPlayback() },
            onNext: { [weak bridge] in bridge?.nextTrack() },
            onPrevious: { [weak bridge] in bridge?.previousTrack() },
            onSeek: { [weak bridge] ms in bridge?.seekToMs(ms.int32Value) },
            onVolume: { _ in },
            onPlayTrack: { [weak bridge] idx in bridge?.playIndex(index: idx.int32Value) },
            onShuffle: { [weak bridge] on in bridge?.setShuffle(on: on.boolValue) },
            onRepeat: { [weak bridge] on in bridge?.setRepeat(on: on.boolValue) }
        )
        var lastControllerLoc: String?
        var lastControllerTitle = ""
        var lastControllerArtist = ""
        var lastControllerPlaying = false
        var hasSentControllerState = false
        bridge.onNowPlayingTick = { [weak player, weak controller] np in
            let playing = np.status == 1
            player?.syncFromCore(
                running: np.audioRunning,
                sampleRate: np.audioSampleRate,
                location: np.location,
                title: np.title,
                artist: np.artist,
                positionMs: np.positionMs,
                lengthMs: np.lengthMs,
                playing: playing
            )
            if !hasSentControllerState ||
                np.location != lastControllerLoc ||
                np.title != lastControllerTitle ||
                np.artist != lastControllerArtist ||
                playing != lastControllerPlaying
            {
                hasSentControllerState = true
                lastControllerLoc = np.location
                lastControllerTitle = np.title
                lastControllerArtist = np.artist
                lastControllerPlaying = playing
                DispatchQueue.main.async {
                    controller?.updateNowPlaying(
                        location: np.location,
                        title: np.title,
                        artist: np.artist,
                        active: playing
                    )
                }
            }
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
            ZStack {
                AlpacaComposeRootView(
                    core: core,
                    playback: playbackController,
                    onEffectJson: { [audio] json in
                        audio.handleEffectJson(json)
                    },
                    onOpenMilkdrop: {
                        milkdropModel.fullscreen = true
                    },
                    onVisSurfaceChanged: { x, y, w, h, inSkin in
                        milkdropModel.updateEmbeddedSurface(
                            rect: CGRect(x: CGFloat(x), y: CGFloat(y), width: CGFloat(w), height: CGFloat(h)),
                            inSkin: inSkin
                        )
                    },
                    onMilkdropStateJson: { json in
                        milkdropModel.applyJson(json)
                    }
                )
                .ignoresSafeArea()

                AlpacaMilkdropLayer(model: milkdropModel)
                    .zIndex(10)
            }
            .onAppear {
                milkdropModel.attach(core: core) { [playbackController] in
                    playbackController.requestOpenMilkdropPresets()
                }
                core.onMilkdropUpdated = { [weak playbackController, weak milkdropModel] json in
                    DispatchQueue.main.async {
                        milkdropModel?.applyJson(json)
                        playbackController?.bumpMilkdropRevision()
                    }
                }
                core.onVisEngineChanged = { [weak milkdropModel] engine in
                    DispatchQueue.main.async {
                        milkdropModel?.engine = engine
                    }
                }
            }
            .preferredColorScheme(.dark)
            .onOpenURL { url in
                core.handleOpenUrl(url)
            }
        }
    }
}

private struct AlpacaComposeRootView: UIViewControllerRepresentable {
    let core: IosCoreBridge
    let playback: IosPlaybackController
    let onEffectJson: (String) -> Void
    let onOpenMilkdrop: () -> Void
    let onVisSurfaceChanged: (Float, Float, Float, Float, Bool) -> Void
    let onMilkdropStateJson: (String) -> Void

    func makeUIViewController(context: Context) -> UIViewController {
        AlpacaIosHostKt.makeAlpacaRootViewController(
            callbacks: core,
            playback: playback,
            onEffectJson: onEffectJson,
            onOpenMilkdrop: onOpenMilkdrop,
            onVisSurfaceChanged: { x, y, w, h, inSkin in
                onVisSurfaceChanged(x.floatValue, y.floatValue, w.floatValue, h.floatValue, inSkin.boolValue)
            },
            onMilkdropStateJson: onMilkdropStateJson
        )
    }

    func updateUIViewController(_ uiViewController: UIViewController, context: Context) {}
}
