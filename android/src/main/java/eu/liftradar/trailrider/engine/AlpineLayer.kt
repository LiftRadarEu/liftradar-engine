package eu.liftradar.trailrider.engine

import android.opengl.GLES30.*
import eu.liftradar.trailrider.core.AlpineInfo
import eu.liftradar.trailrider.core.AlpineMap
import eu.liftradar.trailrider.core.Frame
import eu.liftradar.trailrider.core.PlotSeen
import java.nio.ByteBuffer
import kotlin.math.ceil

/**
 * Draws the alpine map's land and forest (the core's AlpineMap, docs/alpine-plan.md) in place of DayRenderer's own
 * grid, as the web's alpineLayer.ts: the land in pieces, each in the detail its distance needs, and the trees near
 * the camera, planted plot by plot as it comes. DayRenderer gives it terrain.wgsl's uniforms and textures.
 */
internal class AlpineLayer(private val map: AlpineMap) {
    val info: AlpineInfo = map.info()

    /** How much of the quality's detail to draw, 1 all of it (AlpinePace): less brings the trees and the finest land closer in. */
    var detail = 1.0

    /** There are plots in view not planted yet, so the next frame is worth drawing though nothing moved. */
    var growing = false
        private set

    /** The trees drawn in the last frame, and its triangles. */
    var trees = 0
        private set
    var triangles = 0
        private set

    private class Model(val vertices: Int, val count: Int)
    private class Plot(val trees: Int, val count: Int, var usedAt: Int)

    /** The land's shadows into the light map (alpine_shadow.wgsl), in place of shadow.wgsl's. */
    private lateinit var shadow: Program
    private lateinit var land: Program
    private lateinit var tree: Program
    private val shadowParams = GeneratedShaders.AlpineShadow.AlpineShadowParams()
    private lateinit var shadowBuffer: UniformBuffer
    private val params = GeneratedShaders.Alpine.AlpineParams()
    private lateinit var buffer: UniformBuffer
    private var normals = 0
    private var cover = 0

    /** Stands in for the mountains round the land, which the phones don't draw. */
    private var nothingFar = 0
    private var landArray = 0
    private var treeArray = 0
    private var landInstances = 0

    /** A piece's triangles at each detail: its index buffer and how many indices. */
    private lateinit var pieces: List<Model>
    private lateinit var fineTree: Model
    private lateinit var plainTree: Model
    private val plots = HashMap<UInt, Plot>()
    private var frame = 0

    /** Puts it all on the GPU, a step at a time (DayRenderer's setUp). */
    fun setUp() = sequence {
        shadow = Program(GeneratedShaders.AlpineShadow.FULL_SCREEN, GeneratedShaders.AlpineShadow.SHADOW_FRAGMENT)
        shadowBuffer = UniformBuffer(shadowParams.floats.size)
        yield(Unit)
        land = Program(GeneratedShaders.Alpine.NEAR_VERTEX, GeneratedShaders.Alpine.NEAR_FRAGMENT)
        yield(Unit)
        tree = Program(GeneratedShaders.Alpine.TREE_VERTEX, GeneratedShaders.Alpine.TREE_FRAGMENT)
        buffer = UniformBuffer(params.floats.size)
        params.halfM = info.halfM
        params.hazeM = HAZE_M
        params.treeBase = info.treeBase
        params.treeScale = info.treeScale
        params.cut = 1f
        params.cutM(floatArrayOf(info.cutEastM, info.cutSouthM))
        yield(Unit)

        // The slopes, read through their levels; their rows are two bytes a texel, so not always whole words.
        normals = newTexture()
        glBindTexture(GL_TEXTURE_2D, normals)
        glPixelStorei(GL_UNPACK_ALIGNMENT, 1)
        val levels = map.normals()
        levels.forEachIndexed { k, level ->
            glTexImage2D(GL_TEXTURE_2D, k, GL_RG8_SNORM, level.n.toInt(), level.n.toInt(), 0, GL_RG, GL_BYTE, direct(level.data))
        }
        glPixelStorei(GL_UNPACK_ALIGNMENT, 4)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAX_LEVEL, levels.size - 1)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE)
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE)
        yield(Unit)
        val picture = map.cover()
        cover = colorTexture(picture.n.toInt(), picture.n.toInt(), direct(picture.rgba))
        nothingFar = floatTexture(2, 2, 1, direct(ByteArray(16)))
        yield(Unit)

        // A piece of land: its instance alone, its points numbered.
        pieces = map.pieceIndices().map { Model(vertexBuffer(it, GL_ELEMENT_ARRAY_BUFFER), it.size / 2) }
        landArray = newVertexArray()
        landInstances = newBuffer()
        glBindVertexArray(landArray)
        glEnableVertexAttribArray(0)
        glVertexAttribDivisor(0, 1)
        // A tree: the spruce's points, and where and how tall it stands, 8 bytes.
        fineTree = model(true)
        plainTree = model(false)
        treeArray = newVertexArray()
        glBindVertexArray(treeArray)
        for (k in 0..2) glEnableVertexAttribArray(k)
        glVertexAttribDivisor(2, 1)
        glBindVertexArray(0)
        yield(Unit)
    }

    private fun model(fine: Boolean): Model = map.spruce(fine).let { Model(vertexBuffer(it), it.size / SPRUCE_BYTES) }

    /** Readies the shadows' program, for a light map `size` texels a side: a triangle over it draws them. */
    fun useShadow(sun: FloatArray, heights: Int, n: Int, spacing: Float, size: Int) {
        shadowParams.sunDir(sun)
        shadowParams.litHalf = info.halfM
        shadowParams.nearHalf = info.halfM
        shadowParams.farHalf = info.halfM
        shadowParams.nearN = n.toFloat()
        shadowParams.farN = 2f
        shadowParams.size = size.toFloat()
        shadowParams.top = info.top
        shadowParams.startM = spacing
        shadowParams.reachM(floatArrayOf(info.cutEastM, info.cutSouthM))
        shadowBuffer.write(shadowParams.floats)
        shadow.use()
        shadow.block(GeneratedShaders.AlpineShadow.BLOCK_SHADOW, 0, shadowBuffer)
        shadow.texture(GeneratedShaders.AlpineShadow.TEXTURE_NEAR_HEIGHTS, 0, heights)
        shadow.texture(GeneratedShaders.AlpineShadow.TEXTURE_FAR_HEIGHTS, 1, nothingFar)
    }

    /** The land and the trees a camera sees; `terrain` binds terrain.wgsl's own (alpine.wgsl has the same names). */
    fun draw(f: Frame, terrain: (Program) -> Unit) {
        val seen = map.seen(f.viewProjUnitDepth, f.eye, detail)
        params.treesM = seen.treesM
        buffer.write(params.floats)
        triangles = 0
        land.use()
        terrain(land)
        land.block(GeneratedShaders.Alpine.BLOCK_ALPINE, 2, buffer)
        land.texture(GeneratedShaders.Alpine.TEXTURE_NORMALS, 7, normals)
        land.texture(GeneratedShaders.Alpine.TEXTURE_COVER, 8, cover)
        glBindVertexArray(landArray)
        glBindBuffer(GL_ARRAY_BUFFER, landInstances)
        glBufferData(GL_ARRAY_BUFFER, seen.pieces.size, direct(seen.pieces), GL_STREAM_DRAW)
        var first = 0
        for ((piece, n) in pieces.zip(seen.counts)) {
            val count = n.toInt()
            if (count == 0) continue
            // OpenGL ES 3.0 can't start at an instance of its own: the attribute does.
            glVertexAttribPointer(0, 4, GL_FLOAT, false, PIECE_BYTES, first * PIECE_BYTES)
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, piece.vertices)
            glDrawElementsInstanced(GL_TRIANGLES, piece.count, GL_UNSIGNED_SHORT, 0, count)
            triangles += piece.count / 3 * count
            first += count
        }
        drawTrees(seen.plots, terrain)
        glBindVertexArray(0)
    }

    private fun drawTrees(seen: List<PlotSeen>, terrain: (Program) -> Unit) {
        frame++
        growing = false
        trees = 0
        val until = System.nanoTime() + PLANT_NS
        tree.use()
        terrain(tree)
        tree.block(GeneratedShaders.Alpine.BLOCK_ALPINE, 2, buffer)
        glBindVertexArray(treeArray)
        var using: Model? = null
        for (s in seen) {
            var plot = plots[s.plot]
            if (plot == null) {
                // The nearest few a frame; the first always, however slow the phone.
                if (!info.atOnce && (growing || System.nanoTime() > until)) {
                    growing = true
                    continue
                }
                val planted = map.plant(s.plot)
                plot = Plot(if (planted.isEmpty()) 0 else vertexBuffer(planted), planted.size / TREE_BYTES, frame)
                plots[s.plot] = plot
            }
            plot.usedAt = frame
            val count = ceil(plot.count * s.share).toInt()
            if (count == 0) continue
            val model = if (s.fine) fineTree else plainTree
            if (using !== model) {
                using = model
                glBindBuffer(GL_ARRAY_BUFFER, model.vertices)
                glVertexAttribPointer(0, 3, GL_FLOAT, false, SPRUCE_BYTES, 0)
                glVertexAttribPointer(1, 2, GL_FLOAT, false, SPRUCE_BYTES, 12)
            }
            glBindBuffer(GL_ARRAY_BUFFER, plot.trees)
            glVertexAttribIPointer(2, 4, GL_UNSIGNED_SHORT, TREE_BYTES, 0)
            glDrawArraysInstanced(GL_TRIANGLES, 0, model.count, count)
            trees += count
            triangles += model.count / 3 * count
        }
        // Those not seen for the longest make room.
        if (plots.size > PLOTS_KEPT) {
            val old = plots.entries.filter { it.value.usedAt != frame }.sortedBy { it.value.usedAt }.take(plots.size - PLOTS_KEPT)
            for ((id, plot) in old.map { it.key to it.value }) {
                if (plot.trees != 0) glDeleteBuffers(1, intArrayOf(plot.trees), 0)
                plots.remove(id)
            }
        }
    }

    /** Bytes from the core in a buffer on the GPU. */
    private fun vertexBuffer(bytes: ByteArray, target: Int = GL_ARRAY_BUFFER): Int {
        val data: ByteBuffer = direct(bytes)
        val id = newBuffer()
        glBindBuffer(target, id)
        glBufferData(target, bytes.size, data, GL_STATIC_DRAW)
        glBindBuffer(target, 0)
        return id
    }

    private companion object {
        /** How far the air is seen through over a square cut out alone, before look.json's haze (alpineLayer.ts). */
        const val HAZE_M = 52_500f

        /** A frame's time for planting, so a new view fills in without a stutter, and the plots kept planted. */
        const val PLANT_NS = 4_000_000L
        const val PLOTS_KEPT = 700
        const val PIECE_BYTES = 16
        const val SPRUCE_BYTES = 20
        const val TREE_BYTES = 8
    }
}
