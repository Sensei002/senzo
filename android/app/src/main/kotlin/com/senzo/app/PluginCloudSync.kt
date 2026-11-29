package com.senzo.app

import com.senzo.app.plugins.PluginConfig
import com.senzo.app.plugins.PluginProvider
import com.senzo.app.plugins.PluginRepository
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull

/**
 * Bridges the desktop plugin snapshot and Android's PluginConfig.
 *
 * Both clients persist a differently named JSON shape. Desktop fields that
 * Android does not know are kept while merging, so a plugin installed on
 * desktop is not erased by an update from a phone.
 */
object PluginCloudSync {
    fun fromCloud(raw: JsonElement?): PluginConfig? {
        val root = raw as? JsonObject ?: return null
        val repositories = root["repositories"]?.jsonArray.orEmpty().mapNotNull { element ->
            val item = element as? JsonObject ?: return@mapNotNull null
            val url = item.text("manifest_url") ?: return@mapNotNull null
            PluginRepository(
                url = url,
                name = item.text("name").orEmpty(),
                version = item.text("version").orEmpty(),
                addedAt = item.long("last_updated")?.takeIf { it > 0 }?.times(1000)
                    ?: System.currentTimeMillis(),
            )
        }
        val providers = root["providers"]?.jsonArray.orEmpty().mapNotNull { element ->
            val item = element as? JsonObject ?: return@mapNotNull null
            val key = item.text("key") ?: return@mapNotNull null
            val repository = item.text("repository_url").orEmpty()
            PluginProvider(
                key = key,
                repository = repository,
                id = item.text("id").orEmpty(),
                name = item.text("name").orEmpty(),
                description = item.text("description").orEmpty(),
                version = item.text("version").orEmpty(),
                sourceUrl = item.text("source_url").orEmpty(),
                types = item.strings("supported_types").map(::androidType)
                    .ifEmpty { listOf("movie", "tv") },
                enabled = item.bool("enabled") ?: false,
                hasSettings = item.bool("has_settings") ?: false,
                settings = item.text("settings") ?: "{}",
                logo = item.text("logo").orEmpty(),
            )
        }
        return PluginConfig(repositories, providers)
    }

    fun mergeInto(existing: JsonElement?, config: PluginConfig): JsonObject {
        val root = existing?.let { runCatching { it.jsonObject }.getOrNull() }
            ?.toMutableMap() ?: mutableMapOf()
        root.putIfAbsent("enabled", JsonPrimitive(true))
        root.putIfAbsent("group_by_repository", JsonPrimitive(false))

        val repositories = linkedMapOf<String, MutableMap<String, JsonElement>>()
        root["repositories"]?.let { raw ->
            runCatching { raw.jsonArray }.getOrNull()?.forEach { element ->
                val item = element as? JsonObject ?: return@forEach
                val url = item.text("manifest_url") ?: return@forEach
                repositories[url] = item.toMutableMap()
            }
        }
        for (repository in config.repositories) {
            val merged = repositories[repository.url] ?: mutableMapOf()
            merged["manifest_url"] = JsonPrimitive(repository.url)
            merged["name"] = JsonPrimitive(repository.name)
            merged["version"] = JsonPrimitive(repository.version)
            merged["last_updated"] = JsonPrimitive(repository.addedAt / 1000)
            repositories[repository.url] = merged
        }
        root["repositories"] = JsonArray(
            repositories.values.map { JsonObject(it) },
        )

        val providers = linkedMapOf<String, MutableMap<String, JsonElement>>()
        root["providers"]?.let { raw ->
            runCatching { raw.jsonArray }.getOrNull()?.forEach { element ->
                val item = element as? JsonObject ?: return@forEach
                val key = item.text("key") ?: return@forEach
                providers[key] = item.toMutableMap()
            }
        }
        for (provider in config.providers) {
            val merged = providers[provider.key] ?: mutableMapOf()
            val types = provider.types.map(::desktopType)
            merged["key"] = JsonPrimitive(provider.key)
            merged["id"] = JsonPrimitive(provider.id)
            merged["repository_url"] = JsonPrimitive(provider.repository)
            merged["name"] = JsonPrimitive(provider.name)
            merged["description"] = JsonPrimitive(provider.description)
            merged["version"] = JsonPrimitive(provider.version)
            if (merged["filename"] == null) {
                merged["filename"] = JsonPrimitive(
                    provider.sourceUrl.substringAfterLast('/').substringBefore('?'),
                )
            }
            merged["source_url"] = JsonPrimitive(provider.sourceUrl)
            merged["supported_types"] = JsonArray(types.map(::JsonPrimitive))
            merged["enabled"] = JsonPrimitive(provider.enabled)
            merged.putIfAbsent("manifest_enabled", JsonPrimitive(true))
            merged["has_settings"] = JsonPrimitive(provider.hasSettings)
            merged["settings"] = JsonPrimitive(provider.settings)
            merged["logo"] = JsonPrimitive(provider.logo)
            providers[provider.key] = merged
        }
        root["providers"] = JsonArray(providers.values.map { JsonObject(it) })
        return JsonObject(root)
    }

    private fun androidType(value: String): String = if (value == "series") "tv" else value

    private fun desktopType(value: String): String = if (value == "tv") "series" else value

    private fun JsonObject.text(key: String): String? =
        runCatching { get(key)?.jsonPrimitive?.contentOrNull }.getOrNull()

    private fun JsonObject.bool(key: String): Boolean? =
        runCatching { get(key)?.jsonPrimitive?.booleanOrNull }.getOrNull()

    private fun JsonObject.long(key: String): Long? =
        runCatching { get(key)?.jsonPrimitive?.longOrNull }.getOrNull()

    private fun JsonObject.strings(key: String): List<String> =
        runCatching { get(key)?.jsonArray?.mapNotNull { it.jsonPrimitive.contentOrNull } }
            .getOrNull().orEmpty()
}
