package com.senzo.app

import android.content.Context
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString

/**
 * Everything the app remembers between launches: the saved library, the
 * resume points of the board, recent searches, addon state and preferences.
 *
 * Preferences are private to the app and small, so a single file is enough;
 * the desktop client writes the same kind of state to its own store.
 */
class PrefsStore(context: Context) {
    private val prefs = context.getSharedPreferences("senzo.state", Context.MODE_PRIVATE)

    fun library(): List<LibraryEntry> = decode(KEY_LIBRARY) ?: emptyList()

    fun saveLibrary(entries: List<LibraryEntry>) {
        encode(KEY_LIBRARY, entries)
    }

    fun progress(): List<WatchProgress> = decode(KEY_PROGRESS) ?: emptyList()

    fun progressFor(key: String): WatchProgress? = progress().firstOrNull { it.key == key }

    fun progressForTorrent(infoHash: String, fileIndex: Int?, filePath: String?): WatchProgress? {
        val hash = infoHash.trim().lowercase()
        if (hash.isBlank()) return null
        return progress().firstOrNull { p ->
            p.torrentInfoHash?.trim()?.lowercase() == hash &&
                (fileIndex == null || p.torrentFileIndex == null || p.torrentFileIndex == fileIndex) &&
                (filePath.isNullOrBlank() || p.torrentFilePath.isNullOrBlank() || p.torrentFilePath == filePath)
        }
    }

    /** Stores a resume point, replacing the older one for the same video. */
    fun saveProgress(entry: WatchProgress) {
        val existing = progress()
            .filterNot { it.key == entry.key }
            .plus(entry.copy(updatedAt = System.currentTimeMillis()))
            .sortedByDescending { it.updatedAt }
            .take(MAX_PROGRESS)
        encode(KEY_PROGRESS, existing)
    }

    fun removeProgress(key: String) {
        encode(KEY_PROGRESS, progress().filterNot { it.key == key })
    }

    fun replaceProgress(entries: List<WatchProgress>) {
        encode(KEY_PROGRESS, entries.sortedByDescending { it.updatedAt }.take(MAX_PROGRESS))
    }

    fun clearProgress() {
        prefs.edit().remove(KEY_PROGRESS).apply()
    }

    fun searches(): List<String> = decode(KEY_SEARCHES) ?: emptyList()

    fun addSearch(query: String) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return
        val next = (listOf(trimmed) + searches().filterNot { it.equals(trimmed, ignoreCase = true) })
            .take(MAX_SEARCHES)
        encode(KEY_SEARCHES, next)
    }

    fun clearSearches() {
        prefs.edit().remove(KEY_SEARCHES).apply()
    }

    fun settings(): AppSettings = decode(KEY_SETTINGS) ?: AppSettings()

    fun saveSettings(settings: AppSettings) {
        encode(KEY_SETTINGS, settings)
    }

    fun disabledAddons(): Set<String> = (decode<List<String>>(KEY_DISABLED) ?: emptyList()).toSet()

    fun saveDisabledAddons(ids: Set<String>) {
        encode(KEY_DISABLED, ids.toList())
    }

    fun addonOrder(): List<String> = decode(KEY_ORDER) ?: emptyList()

    fun saveAddonOrder(order: List<String>) {
        encode(KEY_ORDER, order)
    }

    /** Addons installed from a URL or the community directory on this device. */
    fun localAddons(): List<AddonDescriptor> = decode(KEY_LOCAL) ?: emptyList()

    fun saveLocalAddons(addons: List<AddonDescriptor>) {
        encode(KEY_LOCAL, addons)
    }

    /** True once the official set has been stored, even if the user removed all of it. */
    fun hasOfficialAddonsCache(): Boolean = prefs.contains(KEY_GUEST_ADDONS)

    /** The installed official addons, cached so the board starts offline. */
    fun guestAddons(): List<AddonDescriptor> = decode(KEY_GUEST_ADDONS) ?: emptyList()

    fun saveGuestAddons(addons: List<AddonDescriptor>) {
        encode(KEY_GUEST_ADDONS, addons)
    }

    private inline fun <reified T> decode(key: String): T? {
        val raw = prefs.getString(key, null) ?: return null
        return runCatching { Http.json.decodeFromString<T>(raw) }.getOrNull()
    }

    private inline fun <reified T> encode(key: String, value: T) {
        val raw = runCatching { Http.json.encodeToString(value) }.getOrNull() ?: return
        prefs.edit().putString(key, raw).apply()
    }

    private companion object {
        const val KEY_LIBRARY = "library"
        const val KEY_PROGRESS = "progress"
        const val KEY_SEARCHES = "searches"
        const val KEY_SETTINGS = "settings"
        const val KEY_DISABLED = "disabledAddons"
        const val KEY_ORDER = "addonOrder"
        const val KEY_LOCAL = "localAddons"
        const val KEY_GUEST_ADDONS = "guestAddons"
        const val MAX_PROGRESS = 80
        const val MAX_SEARCHES = 8
    }
}