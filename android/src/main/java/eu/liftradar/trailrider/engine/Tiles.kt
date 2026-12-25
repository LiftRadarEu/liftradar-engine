package eu.liftradar.trailrider.engine

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import eu.liftradar.trailrider.core.AlpineQuality
import eu.liftradar.trailrider.core.CoreException
import eu.liftradar.trailrider.core.DayLoader
import eu.liftradar.trailrider.core.ResortLoader
import eu.liftradar.trailrider.core.TerrainFile
import eu.liftradar.trailrider.core.TileRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer

/** The tiles the core asks for, fetched and decoded for it (as web/src/animation/terrain.ts does): the elevation
 *  tiles' PNGs as RGBA, the ski tiles' JSON as text. Only the tiles' numbers leave the phone. */
object Tiles {
    const val TILE_TIMEOUT_MS = 15_000
    private const val PARALLEL = 6

    /** Where the elevation tiles are kept once fetched, if an app sets it (LiftRadar does, its cache folder):
     *  they never change, and a big resort needs a couple of hundred of them. Null: fetched each time. */
    @Volatile var cacheDir: java.io.File? = null

    /** An elevation tile couldn't be had: the land can't be made. */
    class Missing(val url: String) : IOException("no tile $url")

    /** The elevation tiles, round after round until the core wants no more: `wanted` asks the loader (DayLoader's
     *  or ResortLoader's heightTiles), `provide` hands each back. `progress` follows the first round. Call it off
     *  the main thread. */
    suspend fun heights(wanted: () -> List<TileRequest>, provide: (TileRequest, ByteArray) -> Unit, progress: (Double) -> Unit = {}) {
        val gate = Semaphore(PARALLEL)
        var round = 0
        while (true) {
            val tiles = wanted()
            if (tiles.isEmpty()) return
            var done = 0
            coroutineScope {
                tiles.map { tile ->
                    async {
                        gate.withPermit {
                            val rgba = png(tile.url) ?: throw Missing(tile.url)
                            provide(tile, rgba)
                            synchronized(this@Tiles) { done++ }
                            if (round == 0) progress(done.toDouble() / tiles.size)
                        }
                    }
                }.awaitAll()
            }
            round++
        }
    }

    /** How long the map's forest is waited for: the day plays without it rather than later. */
    const val FOREST_TIMEOUT_MS = 8_000

    /** A ski day's forest from OpenFreeMap's tiles, handed to `loader` before its `scene`: true once all of it is in,
     *  and its credit (OpenFreeMap, © OpenMapTiles, © OpenStreetMap contributors) is to be shown; false on a ride, or
     *  without a signal, and the forest is made up. Call it off the main thread. */
    suspend fun forest(loader: DayLoader): Boolean {
        val tilejson = loader.forestTilejsonUrl()?.let { fetch(it, FOREST_TIMEOUT_MS)?.second } ?: return false
        val tiles = try {
            loader.forestTiles(tilejson.decodeToString())
        } catch (_: CoreException) {
            return false
        }
        val gate = Semaphore(PARALLEL)
        return tiles.isNotEmpty() && coroutineScope {
            tiles.map { tile ->
                async {
                    gate.withPermit {
                        val pbf = fetch(tile.url, FOREST_TIMEOUT_MS)?.second
                        pbf != null && loader.provideForest(tile.zoom, tile.x, tile.y, pbf)
                    }
                }
            }.awaitAll().all { it }
        }
    }

    /** How long a newer pack, or one at this quality, is waited for when the phone has a copy at another. */
    const val PACK_WAIT_MS = 4_000L

    /** What goes on after a map has started from its copy. */
    private val behind = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /** The resort's terrain pack at `quality`, handed to `loader` before its `prepare`: true once all of it is in, and
     *  the land is the pack's; false without one (or without a signal), and the resort is drawn from elevation tiles.
     *  Its files are kept in `cacheDir` with the tiles, under the names `kept` hears (to keep them offline).
     *  Call it off the main thread.
     *
     *  A copy that's all there is used at once, and whether there's a newer pack asked meanwhile: that one is kept beside
     *  it, its meta.json as `.next` once all its files are in, and used the next time. A copy at another quality only
     *  waits [PACK_WAIT_MS] for this one. A pack is only ever the files one meta.json names, whose names have their
     *  contents' hash, so two are never mixed. */
    suspend fun terrain(loader: ResortLoader, quality: AlpineQuality, kept: (String) -> Unit = {}): Boolean {
        val address = loader.terrainMetaUrl()
        val current = cached(address)
        val next = cached("$address.next")
        fun stand(at: AlpineQuality): Boolean {
            for (file in listOf(next, current)) {
                val meta = read(file) ?: continue
                val files = copies(loader, meta, at) ?: continue
                if (!files.all { read(cached(it.url))?.let { data -> loader.provideTerrain(it.name, data) } == true }) continue
                if (file == next) {
                    keep(meta, current)
                    next?.delete()
                }
                kept(cacheName(address))
                files.forEach { kept(cacheName(it.url)) }
                return true
            }
            return false
        }
        val beside = loader.afresh()
        fun renewing() = behind.launch { runCatching { renew(beside, address, quality) } }
        if (stand(quality)) {
            renewing()
            return true
        }
        val others = listOf(AlpineQuality.MEDIUM, AlpineQuality.LOW, AlpineQuality.HIGH).filter { other ->
            other != quality && listOf(next, current).any { file -> read(file)?.let { copies(loader, it, other) } != null }
        }
        if (others.isNotEmpty()) {
            val renewed = renewing()
            withTimeoutOrNull(PACK_WAIT_MS) { renewed.join() }
            if (stand(quality) || others.any { stand(it) }) return true
        }

        val (status, meta) = fetch(address, TILE_TIMEOUT_MS) ?: return false
        if (status == HttpURLConnection.HTTP_NOT_FOUND) forget(address)
        if (meta == null) return false
        val files = loader.terrainFiles(meta.decodeToString(), quality)
        if (!provide(loader, files)) return false
        keep(meta, current)
        next?.delete()
        kept(cacheName(address))
        files.forEach { kept(cacheName(it.url)) }
        return true
    }

    /** The pack as it is on the server now, at `quality`, kept for the next time: under `.next` when it's another than
     *  the one kept, once all its files are in. Read by a loader of its own. */
    private suspend fun renew(loader: ResortLoader, address: String, quality: AlpineQuality) {
        val (status, meta) = fetch(address, TILE_TIMEOUT_MS) ?: return
        if (status == HttpURLConnection.HTTP_NOT_FOUND) forget(address)
        if (meta == null) return
        if (copies(loader, meta, quality) == null && !provide(loader, loader.terrainFiles(meta.decodeToString(), quality))) return
        val next = cached("$address.next")
        if (read(cached(address))?.contentEquals(meta) == true) next?.delete() else keep(meta, next)
    }

    /** The files of the pack `meta` describes, at `quality`; null when any isn't on the phone. */
    private fun copies(loader: ResortLoader, meta: ByteArray, quality: AlpineQuality): List<TerrainFile>? =
        loader.terrainFiles(meta.decodeToString(), quality).takeIf { files -> files.isNotEmpty() && files.all { cached(it.url)?.exists() == true } }

    /** `files` handed to `loader`, from their copies or fetched and kept; false without any one of them, or with none. */
    private suspend fun provide(loader: ResortLoader, files: List<TerrainFile>): Boolean = files.isNotEmpty() && coroutineScope {
        files.map { file ->
            async {
                val at = cached(file.url)
                if (read(at)?.let { loader.provideTerrain(file.name, it) } == true) return@async true
                val data = fetch(file.url, 4 * TILE_TIMEOUT_MS)?.second ?: return@async false
                loader.provideTerrain(file.name, data).also { if (it) keep(data, at) }
            }
        }.awaitAll().all { it }
    }

    /** The server has no pack for the resort any more: its copy isn't used either. */
    private fun forget(address: String) {
        cached(address)?.delete()
        cached("$address.next")?.delete()
    }

    /** The name a file is kept under in `cacheDir`. */
    fun cacheName(url: String): String = url.substringAfter("://").replace('/', '_')

    private fun cached(url: String): java.io.File? = cacheDir?.let { java.io.File(it, cacheName(url)) }

    private fun read(file: java.io.File?): ByteArray? = file?.let { runCatching { it.readBytes() }.getOrNull() }

    private fun keep(data: ByteArray, file: java.io.File?) {
        if (file == null) return
        runCatching {
            file.parentFile?.mkdirs()
            // One of its own: two may be writing the same file.
            val tmp = java.io.File.createTempFile(file.name, ".tmp", file.parentFile)
            tmp.writeBytes(data)
            if (!tmp.renameTo(file)) tmp.delete()
        }
    }

    /** What an address answers and, when that's a success, its body; null without an answer. */
    private fun fetch(url: String, timeoutMs: Int): Pair<Int, ByteArray?>? = try {
        val connection = open(url, timeoutMs)
        try {
            val status = connection.responseCode
            status to if (status in 200..299) connection.inputStream.use { it.readBytes() } else null
        } finally {
            connection.disconnect()
        }
    } catch (_: IOException) {
        null
    }

    private fun open(url: String, timeoutMs: Int): HttpURLConnection = (URL(url).openConnection() as HttpURLConnection).apply {
        connectTimeout = timeoutMs
        readTimeout = timeoutMs
    }

    /** A JSON file's text; null for a 404 (nothing there). */
    fun text(url: String, timeoutMs: Int): String? {
        val connection = open(url, timeoutMs)
        try {
            if (connection.responseCode == HttpURLConnection.HTTP_NOT_FOUND) return null
            if (connection.responseCode !in 200..299) throw IOException("$url: ${connection.responseCode}")
            return connection.inputStream.use { it.readBytes().decodeToString() }
        } finally {
            connection.disconnect()
        }
    }

    /** A PNG's pixels as RGBA, untouched by color management or premultiplying; from `cacheDir` when it's there. */
    fun png(url: String): ByteArray? {
        val kept = cached(url)
        val bytes = kept?.takeIf { it.exists() }?.readBytes() ?: try {
            val connection = open(url, TILE_TIMEOUT_MS)
            try {
                if (connection.responseCode !in 200..299) return null
                connection.inputStream.use { it.readBytes() }
            } finally {
                connection.disconnect()
            }
        } catch (_: IOException) {
            return null
        }.also { fetched ->
            keep(fetched, kept)
        }
        val options = BitmapFactory.Options().apply {
            inPreferredConfig = Bitmap.Config.ARGB_8888
            inPremultiplied = false
            inScaled = false
        }
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
        val buffer = ByteBuffer.allocate(bitmap.byteCount)
        bitmap.copyPixelsToBuffer(buffer) // ARGB_8888 is laid out R, G, B, A in memory
        bitmap.recycle()
        return buffer.array()
    }
}
