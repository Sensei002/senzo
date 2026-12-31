package com.senzo.app.torrent

import android.content.Context
import org.json.JSONObject
import java.io.File

/**
 * Persistent single-slot torrent cache.
 *
 * The active torrent's downloaded pieces live under app-private filesDir so
 * they survive process restarts and ordinary cache cleanup. Only one slot is
 * retained; stale slots are removed in the background after a different torrent
 * has been successfully started.
 */
object TorrentCache {
    private const val ROOT = "torrents"
    private const val ACTIVE_DIR = "active"
    private const val STALE_PREFIX = "stale-"
    private const val MANIFEST = "active-slot.json"

    data class ActiveSlot(
        val infoHash: String,
        val fileIndex: Int,
        val filePath: String,
        val displayName: String,
        val magnet: String,
        val updatedAtMs: Long,
    ) {
        fun identityKey(): String = "${infoHash.trim().lowercase()}|$fileIndex|${filePath.trim()}"
    }

    fun root(context: Context): File = File(context.filesDir, ROOT)

    fun activeDir(context: Context): File = File(root(context), ACTIVE_DIR).apply { mkdirs() }

    fun manifestFile(context: Context): File = File(root(context), MANIFEST)

    fun readActiveSlot(context: Context): ActiveSlot? {
        val file = manifestFile(context)
        if (!file.isFile) return null
        return runCatching {
            val obj = JSONObject(file.readText())
            val hash = obj.optString("infoHash", "").trim().lowercase()
            if (hash.isBlank()) return null
            ActiveSlot(
                infoHash = hash,
                fileIndex = obj.optInt("fileIndex", -1),
                filePath = obj.optString("filePath", ""),
                displayName = obj.optString("displayName", ""),
                magnet = obj.optString("magnet", ""),
                updatedAtMs = obj.optLong("updatedAtMs", 0L),
            )
        }.getOrNull()
    }

    fun writeActiveSlot(context: Context, slot: ActiveSlot) {
        val root = root(context).apply { mkdirs() }
        val file = manifestFile(context)
        val tmp = File(root, "$MANIFEST.tmp")
        val json = JSONObject()
            .put("infoHash", slot.infoHash.trim().lowercase())
            .put("fileIndex", slot.fileIndex)
            .put("filePath", slot.filePath)
            .put("displayName", slot.displayName)
            .put("magnet", slot.magnet)
            .put("updatedAtMs", slot.updatedAtMs)
        tmp.writeText(json.toString())
        if (!tmp.renameTo(file)) {
            file.writeText(json.toString())
            runCatching { tmp.delete() }
        }
    }

    fun clearManifest(context: Context) {
        runCatching { manifestFile(context).delete() }
    }

    /** Keep active slot data; only remove leftover stale directories. */
    fun cleanupStale(context: Context) {
        val root = root(context)
        val parent = root.parentFile ?: return
        parent.mkdirs()
        root.mkdirs()
        val stale = root.listFiles()?.filter { it.isDirectory && it.name.startsWith(STALE_PREFIX) }.orEmpty()
        // Migrate legacy cacheDir/torrents data by leaving it alone here; callers use filesDir now.
        removeInBackground(stale)
    }

    /**
     * Prepare a fresh directory for a new active slot. The previous active dir,
     * if any, is moved aside and deleted in the background only after the caller
     * confirms the new slot is ready.
     */
    fun stageReplacement(context: Context): Pair<File, File?> {
        val root = root(context).apply { mkdirs() }
        val active = File(root, ACTIVE_DIR)
        var previous: File? = null
        if (active.exists()) {
            val stale = uniqueStale(root)
            if (active.renameTo(stale)) {
                previous = stale
            } else {
                // Fall back to deleting in place only if we couldn't move it.
                previous = active
            }
        }
        val fresh = File(root, ACTIVE_DIR).apply { mkdirs() }
        return fresh to previous
    }

    fun discard(paths: List<File>) {
        removeInBackground(paths.filter { it.exists() })
    }

    fun discard(file: File) {
        removeInBackground(listOf(file))
    }

    fun clearAll(context: Context) {
        val root = root(context)
        clearManifest(context)
        if (root.exists()) {
            val stale = uniqueStale(root.parentFile ?: context.filesDir)
            if (root.renameTo(stale)) {
                removeInBackground(listOf(stale))
            } else {
                removeInBackground(listOf(root))
            }
        }
    }

    fun activeSizeBytes(context: Context): Long {
        val dir = File(root(context), ACTIVE_DIR)
        if (!dir.exists()) return 0L
        return runCatching { dir.walkTopDown().filter { it.isFile }.map { it.length() }.sum() }.getOrDefault(0L)
    }

    private fun uniqueStale(parent: File): File {
        var candidate = File(parent, "$STALE_PREFIX${System.currentTimeMillis()}")
        var i = 0
        while (candidate.exists() && i < 100) {
            i++
            candidate = File(parent, "$STALE_PREFIX${System.currentTimeMillis()}-$i")
        }
        return candidate
    }

    private fun removeInBackground(paths: List<File>) {
        if (paths.isEmpty()) return
        val work = ArrayList(paths)
        Thread({
            work.forEach { path -> runCatching { path.deleteRecursively() } }
        }, "senzo-torrent-cache-cleanup").apply { isDaemon = true }.start()
    }
}
