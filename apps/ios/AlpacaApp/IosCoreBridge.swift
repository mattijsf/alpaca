// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaFFI
import AlpacaSharedUI
import Foundation

private struct ResolvedStreamDto: Decodable {
    let url: String
    let headers: [String: String]?
}

/// Thin Swift adapter forwarding `AlpacaSharedUI` calls straight into Rust UniFFI sessions.
final class IosCoreBridge: NSObject, IosMobileCoreCallbacks, @unchecked Sendable {
    private let session: AlpacaMobileSession
    private let skinSession: AlpacaSkinSession
    var onLibraryUpdated: (@Sendable () -> Void)?

    override init() {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
        let dataDir = appSupport.appendingPathComponent("alpaca", isDirectory: true)
        try? FileManager.default.createDirectory(at: dataDir, withIntermediateDirectories: true)
        let dbPath = dataDir.appendingPathComponent("music.db").path
        do {
            self.session = try AlpacaMobileSession.open(dataDir: dataDir.path, musicDbPath: dbPath)
        } catch {
            fatalError("Failed to open AlpacaMobileSession: \(error)")
        }
        self.skinSession = AlpacaSkinSession.open(dataDir: dataDir.path)
        super.init()
    }

    func syncSourcesInBackground() {
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            if (try? self.session.syncSources()) == true {
                self.onLibraryUpdated?()
            }
        }
    }

    func resolveStream(location: String) -> (URL, [String: String])? {
        if let json = try? session.resolveStreamJson(location: location),
           let data = json.data(using: .utf8),
           let dto = try? JSONDecoder().decode(ResolvedStreamDto.self, from: data),
           let url = URL(string: dto.url)
        {
            return (url, dto.headers ?? [:])
        }
        if let url = URL(string: location), url.scheme != nil {
            return (url, [:])
        }
        return (URL(fileURLWithPath: location), [:])
    }

    func dispatchJson(actionJson: String) -> IosDispatchPayload {
        do {
            let res = try session.dispatch(actionJson: actionJson)
            if actionJson.contains("\"sign_in_form\"") {
                syncSourcesInBackground()
            }
            return IosDispatchPayload(
                libraryJson: res.libraryJson,
                sourcesJson: res.sourcesJson,
                settingsJson: res.settingsJson,
                effectsJson: res.effectsJson
            )
        } catch {
            return IosDispatchPayload(
                libraryJson: libraryVmJson(),
                sourcesJson: sourcesVmJson(),
                settingsJson: settingsVmJson(),
                effectsJson: "[]"
            )
        }
    }

    func setPlaying(location: String?, active: Bool) {
        try? session.setPlaying(location: location, active: active)
    }

    func syncSkinPlayback(title: String, positionMs: Int32, lengthMs: Int32, status: UInt8) {
        skinSession.syncPlayback(title: title, positionMs: positionMs, lengthMs: lengthMs, status: status)
    }

    func syncSkinPlaylist(tracks: [(String, Int32)], currentIndex: Int32) {
        let mapped = tracks.map { FfiSkinTrack(title: $0.0, lengthMs: $0.1) }
        skinSession.syncPlaylist(tracks: mapped, currentIndex: currentIndex)
    }

    func libraryVmJson() -> String {
        (try? session.libraryVmJson()) ?? "{}"
    }

    func sourcesVmJson() -> String {
        (try? session.sourcesVmJson()) ?? "{}"
    }

    func settingsVmJson() -> String {
        (try? session.settingsVmJson()) ?? "{}"
    }

    func albumsPageJson(offset: Int32, limit: Int32) -> String {
        (try? session.albumsPageJson(offset: UInt32(max(0, offset)), limit: UInt32(max(0, limit)))) ?? "[]"
    }

    func artistsPageJson(offset: Int32, limit: Int32) -> String {
        (try? session.artistsPageJson(offset: UInt32(max(0, offset)), limit: UInt32(max(0, limit)))) ?? "[]"
    }

    func groupsPageJson(offset: Int32, limit: Int32) -> String {
        (try? session.groupsPageJson(offset: UInt32(max(0, offset)), limit: UInt32(max(0, limit)))) ?? "[]"
    }

    func tracksPageJson(offset: Int32, limit: Int32) -> String {
        (try? session.tracksPageJson(offset: UInt32(max(0, offset)), limit: UInt32(max(0, limit)))) ?? "[]"
    }

    func coverBytes(location: String) -> KotlinByteArray? {
        guard let data = try? session.coverBytes(location: location), !data.isEmpty else {
            return nil
        }
        return Self.toKotlinByteArray(data)
    }

    func skinSetViewport(width: Int32, height: Int32) {
        skinSession.setViewport(width: width, height: height)
    }

    func skinSelect(name: String) {
        try? skinSession.selectSkin(name: name)
    }

    func skinPointerDown(x: Int32, y: Int32) {
        skinSession.pointerDown(x: x, y: y)
    }

    func skinPointerMove(x: Int32, y: Int32) {
        skinSession.pointerMove(x: x, y: y)
    }

    func skinPointerUp(x: Int32, y: Int32) {
        skinSession.pointerUp(x: x, y: y)
    }

    func skinStep(knownIds: [KotlinInt], knownGenerations: [KotlinLong]) -> IosSkinStepPayload {
        let ids = knownIds.map { UInt32(bitPattern: $0.int32Value) }
        let gens = knownGenerations.map { UInt64(bitPattern: $0.int64Value) }
        let step = skinSession.step(knownIds: ids, knownGenerations: gens)
        let windows = step.windows.map { w in
            IosSkinWindowPayload(
                id: Int32(bitPattern: w.id),
                x: w.x,
                y: w.y,
                width: Int32(w.width),
                height: Int32(w.height),
                generation: Int64(bitPattern: w.generation),
                bgra: w.bgra.map(Self.toKotlinByteArray)
            )
        }
        let actions = step.actions.map { a in
            IosSkinActionPayload(name: a.name, param: a.param)
        }
        return IosSkinStepPayload(windows: windows, nextDueMs: step.nextDueMs, actions: actions)
    }

    private static func toKotlinByteArray(_ data: Data) -> KotlinByteArray {
        let array = KotlinByteArray(size: Int32(data.count))
        data.withUnsafeBytes { raw in
            let ptr = raw.bindMemory(to: Int8.self)
            for i in 0..<ptr.count {
                array.set(index: Int32(i), value: ptr[i])
            }
        }
        return array
    }
}
