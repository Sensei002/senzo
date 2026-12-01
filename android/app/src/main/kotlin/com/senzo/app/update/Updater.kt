package com.senzo.app.update

import android.os.Build
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/** A release that is newer than the build installed on the phone. */
data class UpdateInfo(
    val version: String,
    val notes: String,
    val pageUrl: String,
    val apkUrl: String?,
    val sizeBytes: Long,
    val sha256: String,
)

/** What the settings page knows about the update check right now. */
sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data class Available(val info: UpdateInfo) : UpdateState
    data object UpToDate : UpdateState
    data class Failed(val message: String) : UpdateState
}

/**
 * Reads the same stable SourceForge manifest the desktop updater uses. The
 * manifest publishes the APK for each phone ABI, so a desktop-only release
 * never advertises an unusable phone update.
 */
object Updater {
    private const val MANIFEST = "https://senzo.sourceforge.io/updates/latest.json"
    private const val RELEASES_PAGE = "https://github.com/Sensei002/senzo/releases"
    private const val MAX_MANIFEST_BYTES = 2 * 1024 * 1024
    private val stableVersion = Regex("^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)$")
    private val sha256 = Regex("^[0-9a-f]{64}$")

    private val client = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .build()

    fun check(currentVersion: String): UpdateState {
        val request = Request.Builder()
            .url(MANIFEST + "?ts=" + System.currentTimeMillis())
            .header("Accept", "application/json")
            .header("User-Agent", "SENZO-Android")
            .build()
        return try {
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) {
                    return UpdateState.Failed("SourceForge answered " + response.code + ".")
                }
                val body = response.body
                    ?: return UpdateState.Failed("SourceForge returned an empty update manifest.")
                val declared = body.contentLength()
                if (declared > MAX_MANIFEST_BYTES) {
                    return UpdateState.Failed("The update manifest is too large.")
                }
                val text = body.string()
                if (text.toByteArray(Charsets.UTF_8).size > MAX_MANIFEST_BYTES) {
                    return UpdateState.Failed("The update manifest is too large.")
                }
                val manifest = JSONObject(text)
                if (manifest.optInt("schema", 0) != 1) {
                    return UpdateState.Failed("The update manifest uses an unsupported schema.")
                }
                if (manifest.optString("channel") != "stable") {
                    return UpdateState.Failed("The update manifest is not on the stable channel.")
                }
                val version = stableVersion.find(manifest.optString("version"))?.value
                    ?: return UpdateState.Failed("The update manifest has an invalid version.")
                val current = normalizeVersion(currentVersion)
                if (compareVersions(version, current) <= 0) {
                    return UpdateState.UpToDate
                }
                val assets = manifest.optJSONObject("assets") ?: JSONObject()
                val asset = apkAsset(assets, version)
                    ?: return UpdateState.Failed(
                        "SourceForge release " + version + " has no APK for this device.",
                    )
                val apkUrl = asset.optString("url")
                val checksum = asset.optString("sha256").lowercase()
                val size = asset.optLong("size", 0L)
                if (asset.optString("kind") != "apk" ||
                    !apkUrl.isAllowedSourceForgeUrl(version) ||
                    size <= 0L ||
                    !sha256.matches(checksum)
                ) {
                    return UpdateState.Failed("The SourceForge manifest has an invalid APK entry.")
                }
                UpdateState.Available(
                    UpdateInfo(
                        version = version,
                        notes = manifest.optString("release_notes").trim(),
                        pageUrl = manifest.optString("release_url").ifBlank { RELEASES_PAGE },
                        apkUrl = apkUrl,
                        sizeBytes = size,
                        sha256 = checksum,
                    ),
                )
            }
        } catch (error: Exception) {
            UpdateState.Failed(error.message ?: "Could not reach SourceForge.")
        }
    }

    /** Picks the APK built for this phone, falling back to any Android build. */
    private fun apkAsset(assets: JSONObject, version: String): JSONObject? {
        val abi = Build.SUPPORTED_ABIS.firstOrNull {
            it.startsWith("arm64") || it.startsWith("armeabi")
        }.orEmpty()
        val preferred = when {
            abi.startsWith("arm64") -> listOf("android-arm64")
            abi.startsWith("armeabi") -> listOf("android-armv7")
            else -> emptyList()
        }
        for (key in preferred) {
            val asset = assets.optJSONObject(key) ?: continue
            if (validApk(asset, version)) return asset
        }
        val keys = assets.keys()
        while (keys.hasNext()) {
            val key = keys.next()
            if (!key.startsWith("android-")) continue
            val asset = assets.optJSONObject(key) ?: continue
            if (validApk(asset, version)) return asset
        }
        return null
    }

    private fun validApk(asset: JSONObject, version: String): Boolean =
        asset.optString("kind") == "apk" &&
            asset.optString("filename").endsWith(".apk", ignoreCase = true) &&
            asset.optLong("size", 0L) > 0L &&
            sha256.matches(asset.optString("sha256").lowercase()) &&
            asset.optString("url").isAllowedSourceForgeUrl(version)

    private fun String.isAllowedSourceForgeUrl(version: String): Boolean {
        val url = toHttpUrlOrNull() ?: return false
        return url.scheme == "https" &&
            url.host == "sourceforge.net" &&
            url.encodedPath.startsWith("/projects/senzo/files/releases/" + version + "/")
    }

    /** Strips the tag prefix and any build suffix before comparing. */
    private fun normalizeVersion(value: String): String {
        val trimmed = value.trim().removePrefix("v")
        val end = trimmed.indexOfAny(charArrayOf('-', '+'))
        return if (end > 0) trimmed.substring(0, end) else trimmed
    }

    private fun parts(version: String): List<Int> =
        version.split('.', '-', '+').mapNotNull { it.toIntOrNull() }

    private fun compareVersions(left: String, right: String): Int {
        val a = parts(left)
        val b = parts(right)
        for (index in 0 until maxOf(a.size, b.size)) {
            val value = a.getOrElse(index) { 0 }
            val other = b.getOrElse(index) { 0 }
            if (value != other) return value.compareTo(other)
        }
        return 0
    }
}
