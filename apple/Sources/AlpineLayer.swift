import Foundation
import Metal
import simd

/// Draws the alpine map's land and forest (the core's AlpineMap, docs/alpine-plan.md) in place of DayRenderer's own
/// grid, as the web's alpineLayer.ts: the land in pieces, each in the detail its distance needs, and the trees near
/// the camera, planted plot by plot as it comes. DayRenderer gives it terrain.wgsl's uniforms and textures.
final class AlpineLayer {
    let info: AlpineInfo
    /// The land's shadows into the light map (alpine_shadow.wgsl), in place of shadow.wgsl's.
    let shadowPipeline: MTLRenderPipelineState
    /// How much of the quality's detail to draw, 1 all of it (AlpinePace): less brings the trees and the finest land
    /// closer in.
    var detail = 1.0
    /// There are plots in view not planted yet, so the next frame is worth drawing though nothing moved.
    private(set) var growing = false
    /// The trees drawn in the last frame, and its triangles.
    private(set) var trees = 0
    private(set) var triangles = 0

    private struct Model {
        let vertices: MTLBuffer
        let count: Int
    }

    private struct Plot {
        let trees: MTLBuffer?
        let count: Int
        var usedAt: Int
    }

    private let map: AlpineMap
    private let device: MTLDevice
    private let landPipeline: MTLRenderPipelineState
    private let treePipeline: MTLRenderPipelineState
    private let normals: MTLTexture
    private let cover: MTLTexture
    /// Stands in for the mountains round the land, which the phones don't draw.
    private let nothingFar: MTLTexture
    private let pieces: [(indices: MTLBuffer, count: Int)]
    private let fineTree: Model
    private let plainTree: Model
    private var plots: [UInt32: Plot] = [:]
    private var frame = 0
    private var params = GeneratedShaders.Alpine.AlpineParams()

    /// The vertex and instance buffers, past the generated shaders' uniform slots.
    private static let vertexSlot = 8
    private static let instanceSlot = 9
    /// How far the air is seen through over a square cut out alone, before look.json's haze (alpineLayer.ts).
    private static let hazeM: Float = 52500
    /// A frame's time for planting, so a new view fills in without a stutter, and the plots kept planted.
    private static let plantS = 0.004
    private static let plotsKept = 700

    init(_ map: AlpineMap, device: MTLDevice, colorFormat: MTLPixelFormat, samples: Int) throws {
        self.map = map
        self.device = device
        info = map.info()
        let library = try device.makeLibrary(source: GeneratedShaders.Alpine.source, options: nil)
        func pipeline(_ vertex: String, _ fragment: String, _ attributes: MTLVertexDescriptor) throws -> MTLRenderPipelineState {
            let d = MTLRenderPipelineDescriptor()
            d.vertexFunction = library.makeFunction(name: vertex)
            d.fragmentFunction = library.makeFunction(name: fragment)
            d.vertexDescriptor = attributes
            d.colorAttachments[0].pixelFormat = colorFormat
            d.rasterSampleCount = samples
            d.depthAttachmentPixelFormat = .depth32Float
            return try device.makeRenderPipelineState(descriptor: d)
        }
        func attribute(_ d: MTLVertexDescriptor, _ k: Int, _ format: MTLVertexFormat, _ offset: Int, _ slot: Int) {
            d.attributes[k].format = format
            d.attributes[k].offset = offset
            d.attributes[k].bufferIndex = slot
        }
        // A piece of land: its instance alone, its points numbered.
        let piece = MTLVertexDescriptor()
        attribute(piece, 0, .float4, 0, Self.instanceSlot)
        piece.layouts[Self.instanceSlot].stride = 16
        piece.layouts[Self.instanceSlot].stepFunction = .perInstance
        landPipeline = try pipeline("nearVertex", "nearFragment", piece)
        // A tree: the spruce's points, and where and how tall it stands, 8 bytes.
        let tree = MTLVertexDescriptor()
        attribute(tree, 0, .float3, 0, Self.vertexSlot)
        attribute(tree, 1, .float2, 12, Self.vertexSlot)
        attribute(tree, 2, .ushort4, 0, Self.instanceSlot)
        tree.layouts[Self.vertexSlot].stride = 20
        tree.layouts[Self.instanceSlot].stride = 8
        tree.layouts[Self.instanceSlot].stepFunction = .perInstance
        treePipeline = try pipeline("treeVertex", "treeFragment", tree)

        let shadows = try device.makeLibrary(source: GeneratedShaders.AlpineShadow.source, options: nil)
        let shadow = MTLRenderPipelineDescriptor()
        shadow.vertexFunction = shadows.makeFunction(name: "fullScreen")
        shadow.fragmentFunction = shadows.makeFunction(name: "shadowFragment")
        shadow.colorAttachments[0].pixelFormat = .rgba8Unorm
        shadowPipeline = try device.makeRenderPipelineState(descriptor: shadow)

        let levels = map.normals()
        normals = Self.texture(device, .rg8Snorm, side: Int(levels[0].n), texelBytes: 2, levels.map(\.data))
        let picture = map.cover()
        cover = Self.texture(device, .rgba8Unorm, side: Int(picture.n), texelBytes: 4, [picture.rgba])
        nothingFar = Self.texture(device, .r32Float, side: 2, texelBytes: 4, [Data(count: 16)])
        pieces = map.pieceIndices().map { (Self.buffer(device, $0)!, $0.count / 2) }
        func model(_ fine: Bool) -> Model {
            let mesh = map.spruce(fine: fine)
            return Model(vertices: Self.buffer(device, mesh)!, count: mesh.count / 20)
        }
        (fineTree, plainTree) = (model(true), model(false))
        params.halfM = info.halfM
        params.hazeM = Self.hazeM
        params.treeBase = info.treeBase
        params.treeScale = info.treeScale
        params.cut = 1
        params.cutM = SIMD2(info.cutEastM, info.cutSouthM)
    }

    /// Binds what `shadowPipeline` reads, for a light map `size` texels a side.
    func setShadow(_ pass: MTLRenderCommandEncoder, sun: SIMD3<Float>, heights: MTLTexture, n: Int, spacing: Float, size: Int) {
        typealias Slot = GeneratedShaders.AlpineShadow.Slot
        var u = GeneratedShaders.AlpineShadow.AlpineShadowParams()
        u.sunDir = sun
        u.litHalf = info.halfM
        u.nearHalf = info.halfM
        u.farHalf = info.halfM
        u.nearN = Float(n)
        u.farN = 2
        u.size = Float(size)
        u.top = info.top
        u.startM = spacing
        u.reachM = SIMD2(info.cutEastM, info.cutSouthM)
        u.setFragment(pass, Slot.shadow)
        pass.setFragmentTexture(heights, index: Slot.nearHeights)
        pass.setFragmentTexture(nothingFar, index: Slot.farHeights)
    }

    /// The land and the trees a camera sees; `terrain` binds terrain.wgsl's own (alpine.wgsl has the same slots).
    func draw(_ pass: MTLRenderCommandEncoder, _ f: Frame, terrain: (MTLRenderCommandEncoder) -> Void) {
        typealias Slot = GeneratedShaders.Alpine.Slot
        let seen = map.seen(viewProjUnitDepth: f.viewProjUnitDepth, eye: f.eye, detail: detail)
        params.treesM = seen.treesM
        terrain(pass)
        params.setVertex(pass, Slot.alpine)
        params.setFragment(pass, Slot.alpine)
        pass.setFragmentTexture(normals, index: Slot.normals)
        pass.setFragmentTexture(cover, index: Slot.cover)
        triangles = 0
        if let instances = Self.buffer(device, seen.pieces) {
            pass.setRenderPipelineState(landPipeline)
            pass.setVertexBuffer(instances, offset: 0, index: Self.instanceSlot)
            var first = 0
            for (piece, count) in zip(pieces, seen.counts.map(Int.init)) where count > 0 {
                pass.drawIndexedPrimitives(
                    type: .triangle, indexCount: piece.count, indexType: .uint16, indexBuffer: piece.indices, indexBufferOffset: 0,
                    instanceCount: count, baseVertex: 0, baseInstance: first
                )
                triangles += piece.count / 3 * count
                first += count
            }
        }
        drawTrees(pass, seen.plots)
    }

    private func drawTrees(_ pass: MTLRenderCommandEncoder, _ seen: [PlotSeen]) {
        frame += 1
        growing = false
        trees = 0
        let until = CFAbsoluteTimeGetCurrent() + Self.plantS
        var using: Bool?
        pass.setRenderPipelineState(treePipeline)
        for s in seen {
            if plots[s.plot] == nil {
                // The nearest few a frame; the first always, however slow the phone.
                if !info.atOnce, growing || CFAbsoluteTimeGetCurrent() > until {
                    growing = true
                    continue
                }
                let planted = map.plant(plot: s.plot)
                plots[s.plot] = Plot(trees: Self.buffer(device, planted), count: planted.count / 8, usedAt: frame)
            }
            plots[s.plot]?.usedAt = frame
            guard let plot = plots[s.plot], let instances = plot.trees else { continue }
            let count = Int((Float(plot.count) * s.share).rounded(.up))
            guard count > 0 else { continue }
            let model = s.fine ? fineTree : plainTree
            if using != s.fine {
                using = s.fine
                pass.setVertexBuffer(model.vertices, offset: 0, index: Self.vertexSlot)
            }
            pass.setVertexBuffer(instances, offset: 0, index: Self.instanceSlot)
            pass.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: model.count, instanceCount: count)
            trees += count
            triangles += model.count / 3 * count
        }
        // Those not seen for the longest make room.
        if plots.count > Self.plotsKept {
            let old = plots.filter { $0.value.usedAt != frame }.sorted { $0.value.usedAt < $1.value.usedAt }
            for (plot, _) in old.prefix(plots.count - Self.plotsKept) { plots[plot] = nil }
        }
    }

    /// Bytes from the core as a GPU buffer; nil for none.
    private static func buffer(_ device: MTLDevice, _ data: Data) -> MTLBuffer? {
        data.isEmpty ? nil : data.withUnsafeBytes { device.makeBuffer(bytes: $0.baseAddress!, length: data.count) }
    }

    /// A texture of `levels`, the finest `side` a side, each next half that.
    private static func texture(_ device: MTLDevice, _ format: MTLPixelFormat, side: Int, texelBytes: Int, _ levels: [Data]) -> MTLTexture {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: format, width: side, height: side, mipmapped: false)
        d.mipmapLevelCount = levels.count
        d.usage = .shaderRead
        let texture = device.makeTexture(descriptor: d)!
        for (level, data) in levels.enumerated() {
            let n = max(1, side >> level)
            data.withUnsafeBytes { raw in
                texture.replace(region: MTLRegionMake2D(0, 0, n, n), mipmapLevel: level, withBytes: raw.baseAddress!, bytesPerRow: n * texelBytes)
            }
        }
        return texture
    }
}
