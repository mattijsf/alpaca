// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaFFI
import AlpacaSharedUI
import Foundation

/// Thin Swift adapter forwarding `AlpacaSharedUI` calls straight into the Rust UniFFI session.
final class IosCoreBridge: NSObject, IosMobileCoreCallbacks, @unchecked Sendable {
    private let session: AlpacaMobileSession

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
        super.init()
    }

    func dispatchJson(actionJson: String) -> IosDispatchPayload {
        do {
            let res = try session.dispatch(actionJson: actionJson)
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
        let array = KotlinByteArray(size: Int32(data.count))
        for (index, byte) in data.enumerated() {
            array.set(index: Int32(index), value: Int8(bitPattern: byte))
        }
        return array
    }
}
