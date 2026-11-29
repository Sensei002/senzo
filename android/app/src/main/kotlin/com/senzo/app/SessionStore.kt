package com.senzo.app

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString

/**
 * SENZO session, cached add-ons and the last cloud snapshot, kept in private
 * preferences. The snapshot is cached so the board paints on the next start
 * without waiting for Supabase.
 */
class SessionStore(private val context: Context) {
    init {
        // The pre-SENZO client kept a Stremio auth key in a plain XML file.
        runCatching { context.deleteSharedPreferences("senzo.session") }
    }

    private val preferences: SharedPreferences by lazy {
        val masterKey = MasterKey.Builder(context)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()
        EncryptedSharedPreferences.create(
            context,
            "senzo.session.v2",
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }

    fun session(): Session? {
        val encoded = preferences.getString(KEY_SESSION, null) ?: return null
        return runCatching { Http.json.decodeFromString<Session>(encoded) }.getOrNull()
    }

    fun saveSession(session: Session) {
        val encoded = runCatching { Http.json.encodeToString(session) }.getOrNull() ?: return
        preferences.edit()
            .putString(KEY_SESSION, encoded)
            // Remove the retired Stremio key from older installations.
            .remove(KEY_LEGACY_AUTH)
            .apply()
    }

    /** The Supabase user id this device last signed in with. */
    fun accountId(): String? = preferences.getString(KEY_ACCOUNT, null)

    fun saveAccountId(userId: String) {
        preferences.edit().putString(KEY_ACCOUNT, userId).apply()
    }

    fun clearSession() {
        preferences.edit()
            .remove(KEY_SESSION)
            .remove(KEY_LEGACY_AUTH)
            .remove(KEY_ADDONS)
            .remove(KEY_CLOUD)
            .apply()
    }

    fun addons(): List<AddonDescriptor> {
        val cached = preferences.getString(KEY_ADDONS, null) ?: return emptyList()
        return runCatching {
            Http.json.decodeFromString<List<AddonDescriptor>>(cached)
        }.getOrDefault(emptyList())
    }

    fun saveAddons(addons: List<AddonDescriptor>) {
        val encoded = runCatching { Http.json.encodeToString(addons) }.getOrNull() ?: return
        preferences.edit().putString(KEY_ADDONS, encoded).apply()
    }

    fun cloud(): CloudState? {
        val cached = preferences.getString(KEY_CLOUD, null) ?: return null
        return runCatching { Http.json.decodeFromString<CloudState>(cached) }.getOrNull()
    }

    fun saveCloud(state: CloudState) {
        val encoded = runCatching { Http.json.encodeToString(state) }.getOrNull() ?: return
        preferences.edit().putString(KEY_CLOUD, encoded).apply()
    }

    fun clearCloud() {
        preferences.edit().remove(KEY_CLOUD).apply()
    }

    companion object {
        /** The owner profile's cloud key, shared with the desktop client. */
        const val PROFILE_KEY = "default"

        private const val KEY_SESSION = "session"
        private const val KEY_LEGACY_AUTH = "authKey"
        private const val KEY_ADDONS = "addons"
        private const val KEY_CLOUD = "cloud"
        private const val KEY_ACCOUNT = "account"
    }
}
