// SPDX-License-Identifier: GPL-3.0-or-later

import AlpacaFFI
import AlpacaSharedUI
import Foundation
import UIKit
import UniformTypeIdentifiers

private struct ResolvedStreamDto: Decodable {
    let url: String
    let headers: [String: String]?
}

private final class LocalMusicPickerDelegate: NSObject, UIDocumentPickerDelegate {
    private let onPick: @Sendable ([URL]) -> Void

    init(onPick: @escaping @Sendable ([URL]) -> Void) {
        self.onPick = onPick
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        onPick(urls)
    }
}

/// Thin Swift adapter forwarding `AlpacaSharedUI` calls straight into Rust UniFFI sessions.
final class IosCoreBridge: NSObject, IosMobileCoreCallbacks, @unchecked Sendable {
    private let session: AlpacaMobileSession
    private let skinSession: AlpacaSkinSession
    private let documentsDir: URL
    private let bookmarksLock = NSLock()
    private var activeFolderUrls: [URL] = []
    private var pickerDelegate: LocalMusicPickerDelegate?
    private static let folderBookmarksKey = "alpaca.music_folder_bookmarks"
    private static let visEngineKey = "alpaca.vis_engine"
    var onLibraryUpdated: (@Sendable () -> Void)?
    var onMilkdropUpdated: (@Sendable (String) -> Void)?
    var onVisEngineChanged: (@Sendable (String) -> Void)?
    var onNowPlayingTick: ((FfiNowPlaying) -> Void)?

    override init() {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
        let dataDir = appSupport.appendingPathComponent("alpaca", isDirectory: true)
        try? FileManager.default.createDirectory(at: dataDir, withIntermediateDirectories: true)
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first!
        try? FileManager.default.createDirectory(at: docs, withIntermediateDirectories: true)
        self.documentsDir = docs
        let dbPath = dataDir.appendingPathComponent("music.db").path
        do {
            self.session = try AlpacaMobileSession.open(dataDir: dataDir.path, musicDbPath: dbPath)
        } catch {
            fatalError("Failed to open AlpacaMobileSession: \(error)")
        }
        self.skinSession = AlpacaSkinSession.open(dataDir: dataDir.path)
        self.skinSession.attachMobileSources(mobile: self.session)
        let savedVis = UserDefaults.standard.string(forKey: Self.visEngineKey) ?? "milkdrop"
        self.skinSession.setVisTitle(title: savedVis == "avs" ? "AVS" : "Milkdrop")
        super.init()
        restoreMusicFolderBookmarks()
    }

    deinit {
        bookmarksLock.lock()
        let urls = activeFolderUrls
        activeFolderUrls.removeAll()
        bookmarksLock.unlock()
        for url in urls {
            url.stopAccessingSecurityScopedResource()
        }
    }

    private func restoreMusicFolderBookmarks() {
        let stored = UserDefaults.standard.array(forKey: Self.folderBookmarksKey) as? [Data] ?? []
        var refreshed: [Data] = []
        var resolved: [URL] = []
        var seenPaths = Set<String>()
        for data in stored {
            var stale = false
            guard let url = try? URL(
                resolvingBookmarkData: data,
                options: [],
                relativeTo: nil,
                bookmarkDataIsStale: &stale
            ) else { continue }
            guard url.startAccessingSecurityScopedResource() else { continue }
            let path = url.standardizedFileURL.path
            guard seenPaths.insert(path).inserted else {
                url.stopAccessingSecurityScopedResource()
                continue
            }
            resolved.append(url)
            if stale, let fresh = try? url.bookmarkData(
                options: .minimalBookmark,
                includingResourceValuesForKeys: nil,
                relativeTo: nil
            ) {
                refreshed.append(fresh)
            } else {
                refreshed.append(data)
            }
        }
        if refreshed.count != stored.count {
            UserDefaults.standard.set(refreshed, forKey: Self.folderBookmarksKey)
        }
        bookmarksLock.lock()
        activeFolderUrls = resolved
        bookmarksLock.unlock()
    }

    private func persistMusicFolderBookmark(_ url: URL) -> Bool {
        guard url.startAccessingSecurityScopedResource() else { return false }
        let stdPath = url.standardizedFileURL.path
        bookmarksLock.lock()
        if activeFolderUrls.contains(where: { $0.standardizedFileURL.path == stdPath }) {
            bookmarksLock.unlock()
            url.stopAccessingSecurityScopedResource()
            return true
        }
        bookmarksLock.unlock()
        guard let data = try? url.bookmarkData(
            options: .minimalBookmark,
            includingResourceValuesForKeys: nil,
            relativeTo: nil
        ) else {
            url.stopAccessingSecurityScopedResource()
            return false
        }
        var stored = UserDefaults.standard.array(forKey: Self.folderBookmarksKey) as? [Data] ?? []
        stored.append(data)
        UserDefaults.standard.set(stored, forKey: Self.folderBookmarksKey)
        bookmarksLock.lock()
        activeFolderUrls.append(url)
        bookmarksLock.unlock()
        return true
    }

    func syncSourcesInBackground() {
        bookmarksLock.lock()
        let bookmarked = activeFolderUrls.map(\.path)
        bookmarksLock.unlock()
        let folders = [documentsDir.path] + bookmarked
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            if (try? self.session.syncLibrary(localFolders: folders)) == true {
                self.onLibraryUpdated?()
            }
        }
    }

    func importLocalMusic() {
        presentDocumentPicker(types: [.audio, .folder], multiple: true) { [weak self] urls in
            self?.importPickedAudioUrls(urls)
        }
    }

    func importSkinFile() {
        presentDocumentPicker(types: [.item], multiple: false) { [weak self] urls in
            guard let self, let url = urls.first else { return }
            DispatchQueue.global(qos: .userInitiated).async {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                _ = try? self.skinSession.importSkinFile(path: url.path)
                self.onLibraryUpdated?()
            }
        }
    }

    func importLuaPlugin() {
        presentDocumentPicker(types: [.item], multiple: false) { [weak self] urls in
            guard let self, let url = urls.first else { return }
            DispatchQueue.global(qos: .userInitiated).async {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                _ = try? self.skinSession.importLuaPluginFile(path: url.path)
            }
        }
    }

    func importMilkdropPack() {
        presentDocumentPicker(types: [.zip, .item], multiple: false) { [weak self] urls in
            guard let self, let url = urls.first else { return }
            DispatchQueue.global(qos: .userInitiated).async {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                let ext = url.pathExtension.lowercased()
                if ext == "avs" || (self.visEngine() == "avs" && ext != "milk") {
                    if let json = try? self.skinSession.avsImportFile(path: url.path) {
                        self.onMilkdropUpdated?(json)
                    }
                } else if let json = try? self.skinSession.milkdropImportFile(path: url.path) {
                    self.onMilkdropUpdated?(json)
                }
            }
        }
    }

    private func presentDocumentPicker(
        types: [UTType],
        multiple: Bool,
        onPick: @escaping @Sendable ([URL]) -> Void
    ) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let delegate = LocalMusicPickerDelegate(onPick: onPick)
            self.pickerDelegate = delegate
            let picker = UIDocumentPickerViewController(forOpeningContentTypes: types, asCopy: false)
            picker.allowsMultipleSelection = multiple
            picker.delegate = delegate
            guard let scene = UIApplication.shared.connectedScenes
                .compactMap({ $0 as? UIWindowScene })
                .first(where: { $0.activationState == .foregroundActive }),
                let root = scene.windows.first(where: { $0.isKeyWindow })?.rootViewController
            else { return }
            var top = root
            while let presented = top.presentedViewController {
                top = presented
            }
            top.present(picker, animated: true)
        }
    }

    private func importPickedAudioUrls(_ urls: [URL]) {
        guard !urls.isEmpty else { return }
        let destRoot = documentsDir.appendingPathComponent("Music", isDirectory: true)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self else { return }
            let fm = FileManager.default
            try? fm.createDirectory(at: destRoot, withIntermediateDirectories: true)
            for url in urls {
                var isDir: ObjCBool = false
                let accessed = url.startAccessingSecurityScopedResource()
                let exists = fm.fileExists(atPath: url.path, isDirectory: &isDir)
                if accessed { url.stopAccessingSecurityScopedResource() }
                if url.hasDirectoryPath || (exists && isDir.boolValue) {
                    // Persist a security-scoped folder bookmark instead of duplicating audio files.
                    if self.persistMusicFolderBookmark(url) {
                        continue
                    }
                }
                let fileAccess = url.startAccessingSecurityScopedResource()
                defer {
                    if fileAccess { url.stopAccessingSecurityScopedResource() }
                }
                let target = destRoot.appendingPathComponent(url.lastPathComponent)
                if fm.fileExists(atPath: target.path) {
                    try? fm.removeItem(at: target)
                }
                try? fm.copyItem(at: url, to: target)
            }
            self.syncSourcesInBackground()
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
            skinSession.attachMobileSources(mobile: session)
            if actionJson.contains("\"sign_in_form\"") || res.effectsJson.contains("\"sync_phone_media\"") {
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

    func playTracksJson(_ json: String, startIndex: UInt32) {
        skinSession.attachMobileSources(mobile: session)
        skinSession.playTracksJson(tracksJson: json, startIndex: startIndex)
    }

    func enqueueTracksJson(_ json: String) {
        skinSession.attachMobileSources(mobile: session)
        skinSession.enqueueTracksJson(tracksJson: json)
    }

    func togglePlayPause() { skinSession.togglePlayPause() }
    func stopPlayback() { skinSession.stop() }
    func nextTrack() { skinSession.nextTrack() }
    func previousTrack() { skinSession.previousTrack() }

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

    func coverBytes(location: String) -> Data? {
        guard let data = try? session.coverBytes(location: location), !data.isEmpty else {
            return nil
        }
        return data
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
                bgra: w.bgra
            )
        }
        let actions = step.actions.map { a in
            IosSkinActionPayload(name: a.name, param: a.param)
        }
        let visArea = step.visArea.map { v in
            IosSkinVisAreaPayload(x: v.x, y: v.y, width: v.width, height: v.height)
        }
        onNowPlayingTick?(step.nowPlaying)
        return IosSkinStepPayload(
            windows: windows,
            nextDueMs: step.nextDueMs,
            actions: actions,
            visArea: visArea,
            libraryArea: step.libraryArea.map { v in
                IosSkinVisAreaPayload(x: v.x, y: v.y, width: v.width, height: v.height)
            },
            rackArea: step.rackArea.map { v in
                IosSkinVisAreaPayload(x: v.x, y: v.y, width: v.width, height: v.height)
            },
            rackAccent: step.rackAccent
        )
    }

    func skinPollNowPlaying() {
        let np = skinSession.pollNowPlaying()
        onNowPlayingTick?(np)
    }

    func skinActiveId() -> String {
        skinSession.activeSkinId()
    }

    func skinInstalledJson() -> String {
        skinSession.installedSkinsJson()
    }

    func skinMuseumPageJson(query: String?, offset: Int32, count: Int32, shuffleSeed: Int32) -> String {
        let seed: UInt32? = shuffleSeed < 0 ? nil : UInt32(shuffleSeed)
        return (try? skinSession.museumPageJson(
            query: query,
            offset: UInt32(max(0, offset)),
            count: UInt32(max(1, count)),
            shuffleSeed: seed
        )) ?? "{\"total\":0,\"offset\":0,\"more\":false,\"items\":[]}"
    }

    func skinMuseumThumbnail(md5: String, url: String) -> Data? {
        guard let data = try? skinSession.museumThumbnail(md5: md5, url: url), !data.isEmpty else {
            return nil
        }
        return data
    }

    func skinInstallMuseum(md5: String, filename: String, downloadUrl: String) -> String {
        (try? skinSession.installMuseumSkin(md5: md5, filename: filename, downloadUrl: downloadUrl)) ?? "{}"
    }

    func rackVmJson() -> String {
        skinSession.rackVmJson()
    }

    func setEffectOn(index: Int32, on: Bool) {
        skinSession.setEffectOn(index: UInt32(max(0, index)), on: on)
    }

    func setEffectParam(effectIndex: Int32, paramIndex: Int32, value: Float) {
        skinSession.setEffectParam(
            effectIndex: UInt32(max(0, effectIndex)),
            paramIndex: UInt32(max(0, paramIndex)),
            value: value
        )
    }

    func resetEffect(effectIndex: Int32) {
        skinSession.resetEffect(effectIndex: UInt32(max(0, effectIndex)))
    }

    func applyEffectPreset(effectIndex: Int32, presetIndex: Int32) {
        skinSession.applyEffectPreset(
            effectIndex: UInt32(max(0, effectIndex)),
            presetIndex: UInt32(max(0, presetIndex))
        )
    }

    func moveEffect(fromIndex: Int32, toIndex: Int32) {
        skinSession.moveEffect(
            fromIndex: UInt32(max(0, fromIndex)),
            toIndex: UInt32(max(0, toIndex))
        )
    }

    func rememberEffect(effectIndex: Int32) {
        skinSession.rememberEffect(effectIndex: UInt32(max(0, effectIndex)))
    }

    func restoreEffect(effectIndex: Int32) {
        skinSession.restoreEffect(effectIndex: UInt32(max(0, effectIndex)))
    }

    func applyEffectValuesJson(effectIndex: Int32, valuesJson: String) {
        skinSession.applyEffectValuesJson(
            effectIndex: UInt32(max(0, effectIndex)),
            valuesJson: valuesJson
        )
    }

    func setLimiterOn(on: Bool) {
        skinSession.setLimiterOn(on: on)
    }

    func peakReadingJson() -> String {
        skinSession.peakReadingJson()
    }

    func eqPresetsJson() -> String {
        skinSession.eqPresetsJson()
    }

    func applyEqPreset(index_ index: Int32) {
        skinSession.applyEqPreset(index: index < 0 ? nil : UInt32(index))
    }

    func eqPresetMenuStateJson() -> String {
        skinSession.eqPresetMenuStateJson()
    }

    func eqPresetAction(action: String, payload: String) {
        skinSession.eqPresetAction(action: action, payload: payload)
    }

    func playUrl(url: String, title: String?) {
        skinSession.playUrl(url: url, title: title)
    }

    func playlistAction(op: String) {
        skinSession.playlistAction(op: op)
    }

    func currentTrackInfoJson() -> String? {
        skinSession.currentTrackInfoJson()
    }

    func inspectFileInfoJson(location: String) -> String? {
        try? session.inspectFileInfoJson(location: location)
    }

    func fileInfoArtworkBytes(location: String, artId: String) -> Data? {
        guard let data = (try? session.fileInfoArtworkBytes(location: location, artId: artId)) ?? nil,
              !data.isEmpty
        else {
            return nil
        }
        return data
    }

    func saveFileInfoEditJson(location: String, editJson: String) -> String? {
        try? session.saveFileInfoEditJson(location: location, editJson: editJson)
    }

    func guessTagsFromFilenameJson(location: String) -> String? {
        try? session.guessTagsFromFilenameJson(location: location)
    }

    func crossfade() -> Bool {
        skinSession.crossfade()
    }

    func setCrossfade(on: Bool) {
        skinSession.setCrossfade(on: on)
    }

    func stopAfterCurrent() -> Bool {
        skinSession.stopAfterCurrent()
    }

    func bookmarksJson() -> String {
        skinSession.bookmarksJson()
    }

    func addBookmark(title: String, location: String) -> String {
        skinSession.addBookmark(title: title, location: location)
    }

    func removeBookmark(location: String) -> String {
        skinSession.removeBookmark(location: location)
    }

    func deleteInstalledSkin(md5: String) {
        try? skinSession.deleteInstalledSkin(md5: md5)
    }

    func userPluginsJson() -> String {
        skinSession.userPluginsJson()
    }

    func removeUserPlugin(id: String) -> Bool {
        skinSession.removeUserPlugin(id: id)
    }

    func playerPrefsJson() -> String {
        skinSession.playerPrefsJson()
    }

    func setPlayerPrefs(skinListFont: Bool, rowHeight: String, tapAssist: Bool) {
        skinSession.setPlayerPrefs(
            skinListFont: skinListFont,
            rowHeight: rowHeight,
            tapAssist: tapAssist
        )
    }

    func menuStateJson() -> String {
        skinSession.menuStateJson()
    }

    func toggleWindow(container: String) {
        skinSession.toggleWindow(container: container)
    }

    func selectColorTheme(name: String) {
        skinSession.selectColorTheme(name: name)
    }

    func setTimeRemaining(on: Bool) {
        skinSession.setTimeRemaining(on: on)
    }

    func setVisMode(mode: String) {
        skinSession.setVisMode(mode: mode)
    }

    func setRepeat(on: Bool) {
        skinSession.setRepeat(on: on)
    }

    func setShuffle(on: Bool) {
        skinSession.setShuffle(on: on)
    }

    func play() {
        skinSession.play()
    }

    func pause() {
        skinSession.pause()
    }

    func seekBySeconds(deltaS: Int32) {
        skinSession.seekBySeconds(deltaS: deltaS)
    }

    func seekToMs(_ positionMs: Int32) {
        skinSession.seekToMs(positionMs: positionMs)
    }

    func coverBytesData(location: String) -> Data? {
        try? session.coverBytes(location: location)
    }

    /// Handles files opened into Alpaca from Files, Safari, or AirDrop (`.wsz`, `.wal`, `.lua`, audio).
    func handleOpenUrl(_ url: URL) {
        let accessed = url.startAccessingSecurityScopedResource()
        defer {
            if accessed { url.stopAccessingSecurityScopedResource() }
        }
        let ext = url.pathExtension.lowercased()
        switch ext {
        case "wsz", "wal":
            _ = try? skinSession.importSkinFile(path: url.path)
            onLibraryUpdated?()
        case "lua":
            _ = try? skinSession.importLuaPluginFile(path: url.path)
            onLibraryUpdated?()
        case "milk":
            UserDefaults.standard.set("milkdrop", forKey: Self.visEngineKey)
            onVisEngineChanged?("milkdrop")
            if let letJson = try? skinSession.milkdropImportFile(path: url.path) {
                onMilkdropUpdated?(letJson)
            }
        case "avs":
            UserDefaults.standard.set("avs", forKey: Self.visEngineKey)
            onVisEngineChanged?("avs")
            if let letJson = try? skinSession.avsImportFile(path: url.path) {
                onMilkdropUpdated?(letJson)
            }
        case "m3u", "m3u8", "pls":
            _ = try? skinSession.loadPlaylistFile(path: url.path)
        default:
            let musicDir = documentsDir.appendingPathComponent("Music", isDirectory: true)
            try? FileManager.default.createDirectory(at: musicDir, withIntermediateDirectories: true)
            let dest = musicDir.appendingPathComponent(url.lastPathComponent)
            if url.standardizedFileURL != dest.standardizedFileURL {
                try? FileManager.default.removeItem(at: dest)
                try? FileManager.default.copyItem(at: url, to: dest)
            }
            let playPath = FileManager.default.fileExists(atPath: dest.path) ? dest.path : url.path
            skinSession.playUrl(url: playPath, title: url.deletingPathExtension().lastPathComponent)
            syncSourcesInBackground()
        }
    }

    func playIndex(index: Int32) {
        skinSession.playIndex(index: UInt32(max(0, index)))
    }

    func visEngine() -> String {
        let saved = UserDefaults.standard.string(forKey: Self.visEngineKey) ?? "milkdrop"
        return saved == "avs" ? "avs" : "milkdrop"
    }

    func setVisEngine(engine: String) -> String {
        let normalized = engine == "avs" ? "avs" : "milkdrop"
        UserDefaults.standard.set(normalized, forKey: Self.visEngineKey)
        skinSession.setVisTitle(title: normalized == "avs" ? "AVS" : "Milkdrop")
        onVisEngineChanged?(normalized)
        let json = milkdropStateJson()
        onMilkdropUpdated?(json)
        return json
    }

    func connectPeersJson() -> String {
        skinSession.connectPeersJson()
    }

    func handoffToPeer(peerId: String) -> String {
        skinSession.handoffToPeer(peerId: peerId)
    }

    func sendRemoteCommand(peerId: String, command: String, value: Int32) -> String {
        skinSession.sendRemoteCommand(peerId: peerId, command: command, value: value)
    }

    func milkdropStateJson() -> String {
        visEngine() == "avs" ? skinSession.avsStateJson() : skinSession.milkdropStateJson()
    }

    func milkdropSelectPreset(path: String) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsSelectPreset(path: path)
            : skinSession.milkdropSelectPreset(path: path)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropNextPreset() -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsNextPreset()
            : skinSession.milkdropNextPreset()
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropPreviousPreset() -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsPreviousPreset()
            : skinSession.milkdropPreviousPreset()
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropSelectPack(packName: String?) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsSelectPack(packName: packName)
            : skinSession.milkdropSelectPack(packName: packName)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropSelectFavorites() -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsSelectFavorites()
            : skinSession.milkdropSelectFavorites()
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropToggleFavorite(path: String) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsToggleFavorite(path: path)
            : skinSession.milkdropToggleFavorite(path: path)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropSetShuffle(on: Bool) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsSetShuffle(on: on)
            : skinSession.milkdropSetShuffle(on: on)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropSetLocked(locked: Bool) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsSetLocked(locked: locked)
            : skinSession.milkdropSetLocked(locked: locked)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropSetAutoCycleSeconds(seconds: Int32) -> String {
        let secs = UInt32(max(0, seconds))
        let json = visEngine() == "avs"
            ? skinSession.avsSetAutoCycleSeconds(seconds: secs)
            : skinSession.milkdropSetAutoCycleSeconds(seconds: secs)
        onMilkdropUpdated?(json)
        return json
    }

    func milkdropDeletePack(name: String) -> String {
        let json = visEngine() == "avs"
            ? skinSession.avsDeletePack(name: name)
            : skinSession.milkdropDeletePack(name: name)
        onMilkdropUpdated?(json)
        return json
    }

    func startSourceSignIn(id: String) {
        try? session.startSourceSignIn(id: id)
    }

    func pollSourceSignInJson() -> String {
        let json = (try? session.pollSourceSignInJson()) ?? "{}"
        if json.contains("\"completed\":true") {
            skinSession.attachMobileSources(mobile: session)
            syncSourcesInBackground()
        }
        return json
    }

    func cancelSourceSignIn() {
        session.cancelSourceSignIn()
    }

    func openExternalUrl(url: String) {
        guard let parsed = URL(string: url),
              let scheme = parsed.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else { return }
        DispatchQueue.main.async {
            UIApplication.shared.open(parsed)
        }
    }

    func importPlaylistFile() {
        presentDocumentPicker(types: [.m3uPlaylist, .item], multiple: false) { [weak self] urls in
            guard let self, let url = urls.first else { return }
            DispatchQueue.global(qos: .userInitiated).async {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                _ = try? self.skinSession.loadPlaylistFile(path: url.path)
            }
        }
    }

    func exportPlaylistFile() {
        let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("Alpaca.m3u8")
        guard (try? skinSession.savePlaylistFile(path: tmp.path)) != nil else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let delegate = LocalMusicPickerDelegate(onPick: { _ in })
            self.pickerDelegate = delegate
            let picker = UIDocumentPickerViewController(forExporting: [tmp], asCopy: true)
            picker.delegate = delegate
            guard let scene = UIApplication.shared.connectedScenes
                .compactMap({ $0 as? UIWindowScene })
                .first(where: { $0.activationState == .foregroundActive }),
                let root = scene.windows.first(where: { $0.isKeyWindow })?.rootViewController
            else { return }
            var top = root
            while let presented = top.presentedViewController {
                top = presented
            }
            top.present(picker, animated: true)
        }
    }

    func playlistEntriesJson() -> String {
        skinSession.playlistEntriesJson()
    }
}
