package com.senzo.app

import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

class ApiException(message: String) : IOException(message)

/**
 * SENZO account and cloud API. Stremio is not contacted here: it remains an
 * add-on protocol only.
 */
class SenzoApi(private val client: OkHttpClient = Http.client) {
    private val json = Http.json
    private val mediaType = "application/json; charset=utf-8".toMediaType()
    private val base = BuildConfig.SENZO_SUPABASE_URL.trim().trimEnd('/')
    private val anonKey = BuildConfig.SENZO_SUPABASE_ANON_KEY.trim()

    val isConfigured: Boolean
        get() = base.isNotEmpty() && anonKey.isNotEmpty()

    suspend fun signIn(email: String, password: String): Session = withContext(Dispatchers.IO) {
        requireConfigured()
        val body = json.encodeToString(AuthRequest(email = email.trim(), password = password))
        val response = request(
            url = "$base/auth/v1/token?grant_type=password",
            method = "POST",
            body = body,
        )
        sessionFrom(response)
    }

    /** Returns null when Supabase requires the address to be confirmed first. */
    suspend fun signUp(email: String, password: String): Session? = withContext(Dispatchers.IO) {
        requireConfigured()
        val body = json.encodeToString(
            AuthRequest(
                email = email.trim(),
                password = password,
                emailRedirectTo = BuildConfig.SENZO_WEB_URL.trimEnd('/') + "/auth/callback?next=/login",
                data = mapOf(
                    "source" to "senzo-android",
                    "terms_accepted_at" to java.time.Instant.now().toString(),
                    "privacy_accepted_at" to java.time.Instant.now().toString(),
                ),
            ),
        )
        val response = request(
            url = "$base/auth/v1/signup",
            method = "POST",
            body = body,
        )
        if (response.contains("\"access_token\"")) sessionFrom(response) else null
    }

    suspend fun refresh(session: Session): Session = withContext(Dispatchers.IO) {
        requireConfigured()
        val body = json.encodeToString(RefreshRequest(refreshToken = session.refreshToken))
        val response = request(
            url = "$base/auth/v1/token?grant_type=refresh_token",
            method = "POST",
            body = body,
        )
        sessionFrom(response, fallbackEmail = session.email, fallbackId = session.userId)
    }

    suspend fun validSession(session: Session): Session {
        val now = System.currentTimeMillis() / 1000
        return if (session.expiresAt > now + 60) session else refresh(session)
    }

    suspend fun pull(session: Session): CloudState? = withContext(Dispatchers.IO) {
        requireConfigured()
        val url = "$base/rest/v1/senzo_account_state" +
            "?user_id=eq.${session.userId}&profile_key=eq.${SessionStore.PROFILE_KEY}" +
            "&select=state,updated_at"
        val text = request(url = url, method = "GET", token = session.accessToken)
        runCatching { json.decodeFromString<List<CloudRow>>(text) }.getOrElse {
            throw ApiException("SENZO returned an unreadable cloud snapshot.")
        }.firstOrNull()?.state
    }

    suspend fun push(session: Session, state: CloudState) = withContext(Dispatchers.IO) {
        requireConfigured()
        val body = json.encodeToString(
            listOf(
                CloudRowWrite(
                    userId = session.userId,
                    profileKey = SessionStore.PROFILE_KEY,
                    state = state,
                ),
            ),
        )
        request(
            url = "$base/rest/v1/senzo_account_state?on_conflict=user_id,profile_key",
            method = "POST",
            body = body,
            token = session.accessToken,
            prefer = "resolution=merge-duplicates,return=minimal",
        )
        Unit
    }

    suspend fun signOut(session: Session) = withContext(Dispatchers.IO) {
        runCatching {
            request(
                url = "$base/auth/v1/logout",
                method = "POST",
                body = "{}",
                token = session.accessToken,
            )
        }
        Unit
    }

    suspend fun requestPasswordReset(email: String) = withContext(Dispatchers.IO) {
        requireConfigured()
        val body = json.encodeToString(
            ResetRequest(
                email = email.trim(),
                redirectTo = BuildConfig.SENZO_WEB_URL.trimEnd('/') + "/auth/callback?next=/reset-password",
            ),
        )
        request(url = "$base/auth/v1/recover", method = "POST", body = body)
        Unit
    }

    private fun sessionFrom(
        text: String,
        fallbackEmail: String = "",
        fallbackId: String = "",
    ): Session {
        val decoded = runCatching { json.decodeFromString<AuthResponse>(text) }.getOrElse {
            throw ApiException("SENZO returned an unreadable account response.")
        }
        val access = decoded.accessToken?.takeIf { it.isNotBlank() }
            ?: throw ApiException("This account did not return a session. Confirm your email, then sign in.")
        val refresh = decoded.refreshToken?.takeIf { it.isNotBlank() }
            ?: throw ApiException("This account did not return a refresh token.")
        return Session(
            accessToken = access,
            refreshToken = refresh,
            expiresAt = System.currentTimeMillis() / 1000 + (decoded.expiresIn ?: 3600),
            email = decoded.user?.email ?: fallbackEmail,
            userId = decoded.user?.id ?: fallbackId,
        )
    }

    private fun requireConfigured() {
        if (!isConfigured) {
            throw ApiException("SENZO accounts are not configured in this build.")
        }
    }

    private fun request(
        url: String,
        method: String,
        body: String? = null,
        token: String? = null,
        prefer: String? = null,
    ): String {
        val builder = Request.Builder()
            .url(url)
            .header("apikey", anonKey)
            .header("Accept", "application/json")
        token?.let { builder.header("Authorization", "Bearer $it") }
        prefer?.let { builder.header("Prefer", it) }
        when (method) {
            "GET" -> builder.get()
            else -> builder.method(
                method,
                (body ?: "{}").toRequestBody(mediaType),
            )
        }
        client.newCall(builder.build()).execute().use { response ->
            val text = response.body?.string().orEmpty()
            if (!response.isSuccessful) {
                throw ApiException(errorMessage(text, response.code))
            }
            return text
        }
    }

    private fun errorMessage(text: String, code: Int): String {
        val parsed = runCatching { json.decodeFromString<JsonObject>(text) }.getOrNull()
        val message = listOf("msg", "message", "error_description", "error")
            .firstNotNullOfOrNull { key ->
                runCatching { parsed?.get(key)?.jsonPrimitive?.content }.getOrNull()
                    ?.takeIf { it.isNotBlank() }
            }
        return message ?: "SENZO answered HTTP $code."
    }

    @Serializable
    private data class AuthRequest(
        val email: String,
        val password: String,
        @SerialName("email_redirect_to") val emailRedirectTo: String? = null,
        val data: Map<String, String>? = null,
    )

    @Serializable
    private data class RefreshRequest(
        @SerialName("refresh_token") val refreshToken: String,
    )

    @Serializable
    private data class ResetRequest(
        val email: String,
        @SerialName("redirect_to") val redirectTo: String,
    )

    @Serializable
    private data class AuthResponse(
        @SerialName("access_token") val accessToken: String? = null,
        @SerialName("refresh_token") val refreshToken: String? = null,
        @SerialName("expires_in") val expiresIn: Long? = null,
        val user: AuthUser? = null,
    )

    @Serializable
    private data class AuthUser(val id: String = "", val email: String = "")

    @Serializable
    private data class CloudRow(
        val state: CloudState = CloudState(),
        @SerialName("updated_at") val updatedAt: String = "",
    )

    @Serializable
    private data class CloudRowWrite(
        @SerialName("user_id") val userId: String,
        @SerialName("profile_key") val profileKey: String,
        val state: CloudState,
    )
}
