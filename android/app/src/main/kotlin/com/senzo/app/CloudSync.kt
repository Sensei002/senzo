package com.senzo.app

import java.time.Instant
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject

/**
 * Translates between this device's stores and the cloud snapshot shared with
 * the desktop client. The desktop keeps library and plugin JSON opaque here;
 * Android only writes the fields it owns and preserves everything else.
 */
class CloudSync(private val prefs: PrefsStore, private val sessions: SessionStore) {
    data class Applied(
        val addons: List<AddonDescriptor>?,
        val library: List<LibraryEntry>?,
        val progress: List<WatchProgress>?,
    )

    fun apply(state: CloudState): Applied {
        sessions.saveCloud(state)
        // An explicitly empty `items` map means the account deleted its last
        // title. It must clear the local copy instead of being treated as a
        // missing snapshot, otherwise the next push resurrects those titles.
        val hasLibrary = runCatching {
            state.library?.jsonObject?.get("items") is JsonObject
        }.getOrDefault(false)
        val parsed = state.library?.let(::parseLibrary)
        val library = parsed?.takeIf { hasLibrary }
        if (library != null) prefs.saveLibrary(library)
        val current = prefs.progress()
        val merged = mergeProgress(state.watchProgress, current, library ?: prefs.library())
        if (merged != current) prefs.replaceProgress(merged)
        return Applied(
            addons = state.addons,
            library = library,
            progress = merged.takeIf { merged != current },
        )
    }

    /**
     * A desktop-shaped library. Existing rows are kept so fields written by a
     * newer desktop build survive, while additions and removals made on this
     * device are written into the same JSON.
     */
    fun libraryJson(existing: JsonElement? = null): JsonElement {
        val now = Instant.now().toString()
        val local = prefs.library()
        val rows = runCatching {
            existing?.jsonObject?.get("items")?.jsonObject.orEmpty().toMutableMap()
        }.getOrDefault(mutableMapOf())
        val active = local.associateBy { it.item.id }
        val next = mutableMapOf<String, JsonElement>()
        rows.forEach { (id, value) ->
            val row = runCatching { value.jsonObject }.getOrNull()
            when {
                row == null -> next[id] = value
                active.containsKey(id) && row.string("removed") == "true" -> {
                    next[id] = JsonObject(
                        row + mapOf("removed" to JsonPrimitive(false), "_mtime" to JsonPrimitive(now)),
                    )
                }
                !active.containsKey(id) && row.string("removed") != "true" -> {
                    next[id] = JsonObject(
                        row + mapOf("removed" to JsonPrimitive(true), "_mtime" to JsonPrimitive(now)),
                    )
                }
                else -> next[id] = value
            }
        }
        local.forEach { entry ->
            if (!next.containsKey(entry.item.id)) {
                next[entry.item.id] = libraryRow(entry, now)
            }
        }
        val old = runCatching { existing?.jsonObject }.getOrNull()
        return buildJsonObject {
            put("items", JsonObject(next))
            put("removed", old?.get("removed") ?: buildJsonObject { })
            put("temp", old?.get("temp") ?: buildJsonObject { })
        }
    }

    private fun libraryRow(entry: LibraryEntry, now: String): JsonObject {
        val progress = prefs.progress()
            .filter { it.metaId == entry.item.id }
            .maxByOrNull { it.updatedAt }
        val added = if (entry.addedAt > 0) entry.addedAt else System.currentTimeMillis()
        val addedAt = Instant.ofEpochMilli(added).toString()
        return buildJsonObject {
            put("_id", JsonPrimitive(entry.item.id))
            put("_ctime", JsonPrimitive(addedAt))
            put("_mtime", JsonPrimitive(now))
            put("name", JsonPrimitive(entry.item.name))
            put("type", JsonPrimitive(entry.item.type))
            put("poster", entry.item.poster?.let(::JsonPrimitive) ?: JsonNull)
            put("posterShape", JsonPrimitive(entry.item.posterShape ?: "poster"))
            put("removed", JsonPrimitive(false))
            put("temp", JsonPrimitive(false))
            put(
                "state",
                buildJsonObject {
                    put("lastWatched", progress?.let { JsonPrimitive(Instant.ofEpochMilli(it.updatedAt).toString()) } ?: JsonNull)
                    put("timeWatched", JsonPrimitive(progress?.positionMs ?: 0L))
                    put("timeOffset", JsonPrimitive(progress?.positionMs ?: 0L))
                    put("overallTimeWatched", JsonPrimitive(progress?.positionMs ?: 0L))
                    put("timesWatched", JsonPrimitive(0))
                    put("flaggedWatched", JsonPrimitive(0))
                    put("duration", JsonPrimitive(progress?.durationMs ?: 0L))
                    put("video_id", JsonPrimitive(progress?.videoId ?: entry.item.id))
                    put("watched", JsonNull)
                    put("noNotif", JsonPrimitive(false))
                },
            )
        }
    }

    /** Merge local resume points into the snapshot without losing desktop rows. */
    fun progressJson(existing: List<CloudProgress>): List<CloudProgress> {
        val existingByKey = existing.associateBy { "${it.metaId}|${it.videoId}" }
        val local = prefs.progress().map { progress ->
            val key = "${progress.metaId}|${progress.videoId}"
            val old = existingByKey[key]
            if (old != null && old.updatedAt > progress.updatedAt * 1000) {
                old
            } else {
                CloudProgress(
                    metaId = progress.metaId,
                    videoId = progress.videoId,
                    position = progress.positionMs,
                    duration = progress.durationMs,
                    updatedAt = progress.updatedAt * 1000,
                    type = progress.type,
                    name = progress.name,
                    poster = progress.poster,
                    season = progress.season,
                    episode = progress.episode,
                    episodeTitle = progress.episodeTitle,
                )
            }
        }
        val localKeys = local.map { "${it.metaId}|${it.videoId}" }.toSet()
        val untouched = existing.filterNot { "${it.metaId}|${it.videoId}" in localKeys }
        return (local + untouched)
            .sortedByDescending { it.updatedAt }
            .take(80)
    }

    fun addons(): List<AddonDescriptor>? = sessions.cloud()?.addons

    private fun mergeProgress(
        cloud: List<CloudProgress>,
        local: List<WatchProgress>,
        library: List<LibraryEntry>,
    ): List<WatchProgress> {
        val merged = local.associateBy { it.key }.toMutableMap()
        for (saved in cloud) {
            val existing = merged.values.firstOrNull {
                it.metaId == saved.metaId && it.videoId == saved.videoId
            }
            val updatedAt = saved.updatedAt / 1000
            if (existing != null && existing.updatedAt >= updatedAt) continue
            val item = library.firstOrNull { it.item.id == saved.metaId }
            val type = saved.type.ifBlank { existing?.type ?: item?.item?.type ?: "movie" }
            val name = saved.name.ifBlank { existing?.name ?: item?.item?.name.orEmpty() }
            if (name.isBlank()) continue
            val key = WatchProgress.key(type, saved.metaId, saved.videoId)
            merged[key] = WatchProgress(
                key = key,
                type = type,
                metaId = saved.metaId,
                videoId = saved.videoId,
                name = name,
                poster = saved.poster ?: existing?.poster ?: item?.item?.poster,
                background = existing?.background ?: item?.item?.background,
                season = saved.season ?: existing?.season,
                episode = saved.episode ?: existing?.episode,
                episodeTitle = saved.episodeTitle ?: existing?.episodeTitle,
                positionMs = saved.position,
                durationMs = saved.duration,
                updatedAt = updatedAt,
            )
        }
        return merged.values
            .sortedByDescending { it.updatedAt }
            .take(80)
    }

    private fun parseLibrary(element: JsonElement): List<LibraryEntry> {
        val items = runCatching { element.jsonObject["items"]?.jsonObject }.getOrNull()
            ?: return emptyList()
        return items.mapNotNull { (fallbackId, value) ->
            val row = runCatching { value.jsonObject }.getOrNull() ?: return@mapNotNull null
            if (row.string("removed") == "true") return@mapNotNull null
            val id = row.string("_id") ?: fallbackId
            val name = row.string("name") ?: return@mapNotNull null
            val type = row.string("type") ?: return@mapNotNull null
            val added = row.string("_mtime")
                ?.let { runCatching { Instant.parse(it).toEpochMilli() }.getOrNull() }
                ?: 0L
            LibraryEntry(
                item = MetaPreview(
                    id = id,
                    type = type,
                    name = name,
                    poster = row.string("poster"),
                    posterShape = row.string("posterShape"),
                    background = row.string("background"),
                    description = row.string("description"),
                    releaseInfo = row.string("releaseInfo"),
                ),
                addedAt = added,
            )
        }
    }

    private fun JsonObject.string(key: String): String? =
        (this[key] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
}
