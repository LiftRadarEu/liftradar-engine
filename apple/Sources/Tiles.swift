import CoreGraphics
import Foundation
import ImageIO

/// The tiles the core asks for, fetched and decoded for it (as web/src/animation/terrain.ts does): the elevation
/// tiles' PNGs as RGBA, the ski tiles' JSON as text. Only the tiles' numbers leave the phone.
enum Tiles {
    static let tileTimeout: TimeInterval = 15
    /// Where the elevation tiles are kept once fetched, if an app sets it (LiftRadar does, in its caches): they never
    /// change, and a big resort needs a couple of hundred of them. Nil: fetched each time.
    nonisolated(unsafe) static var cacheDirectory: URL?

    enum Failure: Error {
        /// An elevation tile couldn't be had: the land can't be made.
        case tiles
    }

    /// The elevation tiles, round after round until the core wants no more: `wanted` asks the loader (DayLoader's
    /// or ResortLoader's heightTiles), `provide` hands each back. `progress` follows the first round.
    static func heights(
        wanted: () throws -> [TileRequest], provide: @escaping (TileRequest, Data) -> Void,
        progress: @escaping (Double) -> Void = { _ in }
    ) async throws {
        var round = 0
        while true {
            let tiles = try wanted()
            if tiles.isEmpty { return }
            var done = 0
            try await withThrowingTaskGroup(of: (TileRequest, Data).self) { group in
                for tile in tiles {
                    group.addTask {
                        guard let rgba = try await png(tile.url) else { throw Failure.tiles }
                        return (tile, rgba)
                    }
                }
                for try await (tile, rgba) in group {
                    provide(tile, rgba)
                    done += 1
                    if round == 0 { progress(Double(done) / Double(tiles.count)) }
                }
            }
            round += 1
        }
    }

    /// How long the map's forest is waited for: the day plays without it rather than later.
    static let forestTimeout: TimeInterval = 8

    /// A ski day's forest from OpenFreeMap's tiles, handed to `loader` before its `scene`: true once all of it is in,
    /// and its credit (OpenFreeMap, © OpenMapTiles, © OpenStreetMap contributors) is to be shown; false on a ride, or
    /// without a signal, and the forest is made up.
    static func forest(_ loader: DayLoader) async -> Bool {
        guard let address = loader.forestTilejsonUrl(),
              let tilejson = try? await text(address, timeout: forestTimeout),
              let tiles = try? loader.forestTiles(tilejson: tilejson), !tiles.isEmpty
        else { return false }
        return await withTaskGroup(of: Bool.self) { group in
            for tile in tiles {
                group.addTask {
                    guard let (pbf, status) = try? await fetch(tile.url, timeout: forestTimeout), (200..<300).contains(status) else { return false }
                    return loader.provideForest(zoom: tile.zoom, x: tile.x, y: tile.y, pbf: pbf)
                }
            }
            return await group.reduce(true) { $0 && $1 }
        }
    }

    /// How long a newer pack, or one at this quality, is waited for when the phone has a copy at another.
    static let packWait: TimeInterval = 4

    /// The resort's terrain pack at `quality`, handed to `loader` before its `prepare`: true once all of it is in, and
    /// the land is the pack's; false without one (or without a signal), and the resort is drawn from elevation tiles.
    /// Its files are kept in `cacheDirectory` with the tiles, under the names `kept` hears (to keep them offline).
    ///
    /// A copy that's all there is used at once, and whether there's a newer pack asked meanwhile: that one is kept beside
    /// it, its meta.json as `.next` once all its files are in, and used the next time. A copy at another quality only
    /// waits `packWait` for this one. A pack is only ever the files one meta.json names, whose names have their contents'
    /// hash, so two are never mixed.
    static func terrain(_ loader: ResortLoader, quality: AlpineQuality, kept: (String) -> Void = { _ in }) async -> Bool {
        let address = loader.terrainMetaUrl()
        let (current, next) = (cached(address), cached(address + ".next"))
        func stand(at quality: AlpineQuality) -> Bool {
            for meta in [next, current] {
                guard let meta, let data = try? Data(contentsOf: meta), let files = copies(loader, data, quality),
                      files.allSatisfy({ file, copy in (try? Data(contentsOf: copy)).map { loader.provideTerrain(name: file.name, data: $0) } ?? false })
                else { continue }
                if meta == next {
                    keep(data, current)
                    remove(next)
                }
                kept(cacheName(address))
                for (file, _) in files { kept(cacheName(file.url)) }
                return true
            }
            return false
        }
        let beside = loader.afresh()
        if stand(at: quality) {
            Task.detached(priority: .utility) { await renew(beside, address, quality) }
            return true
        }
        let others = [AlpineQuality.medium, .low, .high].filter { other in
            other != quality && [next, current].contains { meta in
                meta.flatMap { try? Data(contentsOf: $0) }.flatMap { copies(loader, $0, other) } != nil
            }
        }
        if !others.isEmpty {
            let renewing = Task.detached { await renew(beside, address, quality) }
            await wait(for: renewing, atMost: packWait)
            if stand(at: quality) || others.contains(where: stand) { return true }
        }

        guard let (meta, status) = try? await fetch(address, timeout: tileTimeout) else { return false }
        if status == 404 { forget(address) }
        guard (200..<300).contains(status) else { return false }
        let files = loader.terrainFiles(meta: String(decoding: meta, as: UTF8.self), quality: quality)
        guard await provide(loader, files) else { return false }
        keep(meta, current)
        remove(next)
        kept(cacheName(address))
        for file in files { kept(cacheName(file.url)) }
        return true
    }

    /// The pack as it is on the server now, at `quality`, kept for the next time: under `.next` when it's another than
    /// the one kept, once all its files are in. Read by a loader of its own.
    private static func renew(_ loader: ResortLoader, _ address: String, _ quality: AlpineQuality) async {
        guard let (meta, status) = try? await fetch(address, timeout: tileTimeout) else { return }
        if status == 404 { forget(address) }
        guard (200..<300).contains(status) else { return }
        if copies(loader, meta, quality) == nil {
            let files = loader.terrainFiles(meta: String(decoding: meta, as: UTF8.self), quality: quality)
            guard await provide(loader, files) else { return }
        }
        let (current, next) = (cached(address), cached(address + ".next"))
        if let current, (try? Data(contentsOf: current)) == meta { remove(next) } else { keep(meta, next) }
    }

    /// The files of the pack `meta` describes, at `quality`, with their copies; nil when any isn't on the phone.
    private static func copies(_ loader: ResortLoader, _ meta: Data, _ quality: AlpineQuality) -> [(TerrainFile, URL)]? {
        let files = loader.terrainFiles(meta: String(decoding: meta, as: UTF8.self), quality: quality)
        let there = files.compactMap { file in
            cached(file.url).flatMap { FileManager.default.fileExists(atPath: $0.path) ? (file, $0) : nil }
        }
        return files.isEmpty || there.count < files.count ? nil : there
    }

    /// `files` handed to `loader`, from their copies or fetched and kept; false without any one of them, or with none.
    private static func provide(_ loader: ResortLoader, _ files: [TerrainFile]) async -> Bool {
        await withTaskGroup(of: Bool.self) { group in
            for file in files {
                group.addTask {
                    let copy = cached(file.url)
                    if let copy, let data = try? Data(contentsOf: copy), loader.provideTerrain(name: file.name, data: data) { return true }
                    guard let (data, status) = try? await fetch(file.url, timeout: 4 * tileTimeout), (200..<300).contains(status),
                          loader.provideTerrain(name: file.name, data: data)
                    else { return false }
                    keep(data, copy)
                    return true
                }
            }
            return await group.reduce(!files.isEmpty) { $0 && $1 }
        }
    }

    /// The server has no pack for the resort any more: its copy isn't used either.
    private static func forget(_ address: String) {
        remove(cached(address))
        remove(cached(address + ".next"))
    }

    /// Till `task` is done, or `seconds` have gone by: the task goes on.
    private static func wait(for task: Task<Void, Never>, atMost seconds: TimeInterval) async {
        let (first, end) = AsyncStream.makeStream(of: Void.self)
        Task { await task.value; end.finish() }
        let clock = Task { try? await Task.sleep(for: .seconds(seconds)); end.finish() }
        for await _ in first {}
        clock.cancel()
    }

    /// The name a file is kept under in `cacheDirectory`.
    static func cacheName(_ url: String) -> String {
        url.replacingOccurrences(of: "https://", with: "").replacingOccurrences(of: "/", with: "_")
    }

    private static func cached(_ url: String) -> URL? { cacheDirectory?.appendingPathComponent(cacheName(url)) }

    private static func keep(_ data: Data, _ file: URL?) {
        guard let file else { return }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? data.write(to: file, options: .atomic)
    }

    private static func remove(_ file: URL?) {
        if let file { try? FileManager.default.removeItem(at: file) }
    }

    static func fetch(_ url: String, timeout: TimeInterval) async throws -> (Data, Int) {
        guard let url = URL(string: url) else { throw Failure.tiles }
        var request = URLRequest(url: url)
        request.timeoutInterval = timeout
        let (data, response) = try await URLSession.shared.data(for: request)
        return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
    }

    /// A JSON file's text; nil for a 404 (nothing there).
    static func text(_ url: String, timeout: TimeInterval) async throws -> String? {
        let (data, status) = try await fetch(url, timeout: timeout)
        if status == 404 { return nil }
        guard (200..<300).contains(status) else { throw Failure.tiles }
        return String(decoding: data, as: UTF8.self)
    }

    /// A PNG's pixels as RGBA, exactly as stored: heights are coded in them, so no color management.
    static func png(_ url: String) async throws -> Data? {
        let kept = cached(url)
        var data: Data
        if let kept, let cached = try? Data(contentsOf: kept) {
            data = cached
        } else {
            guard let (fetched, status) = try? await fetch(url, timeout: tileTimeout), (200..<300).contains(status) else { return nil }
            data = fetched
            keep(fetched, kept)
        }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              image.bitsPerComponent == 8, image.bitsPerPixel == 24 || image.bitsPerPixel == 32,
              let raw = image.dataProvider?.data as Data?
        else { return nil }
        let alpha = image.alphaInfo
        // RGB, or RGB then alpha (or padding); a decoder that puts alpha first isn't expected.
        guard image.bitsPerPixel == 24 || [.last, .noneSkipLast, .premultipliedLast].contains(alpha) else { return nil }
        let (width, height, row, step) = (image.width, image.height, image.bytesPerRow, image.bitsPerPixel / 8)
        var out = Data(count: width * height * 4)
        out.withUnsafeMutableBytes { (dst: UnsafeMutableRawBufferPointer) in
            raw.withUnsafeBytes { (src: UnsafeRawBufferPointer) in
                for y in 0..<height {
                    for x in 0..<width {
                        let s = y * row + x * step
                        let d = (y * width + x) * 4
                        dst[d] = src[s]
                        dst[d + 1] = src[s + 1]
                        dst[d + 2] = src[s + 2]
                        dst[d + 3] = step == 4 && alpha != .noneSkipLast ? src[s + 3] : 255
                    }
                }
            }
        }
        return out
    }
}
