package com.senzo.app.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import com.senzo.app.BuildConfig
import com.senzo.app.R
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp

/** SENZO sign-in and sign-up shared by every client. */
@Composable
fun LoginScreen(
    signingIn: Boolean,
    message: String?,
    onSignIn: (String, String) -> Unit,
    onSignUp: (String, String) -> Unit,
    onGuest: () -> Unit,
) {
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var creating by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val web = BuildConfig.SENZO_WEB_URL.trimEnd('/')

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    0f to Color(0xFF1A0B2E),
                    0.5f to Background,
                    1f to Background,
                ),
            ),
    ) {
        // The glow bleeds off the top-right corner. It moves with offset,
        // because Compose rejects a negative padding outright.
        Box(
            Modifier
                .align(Alignment.TopEnd)
                .offset(x = 70.dp, y = (-40).dp)
                .width(220.dp)
                .height(220.dp)
                .clip(CircleShape)
                .background(Accent.copy(alpha = 0.18f)),
        )
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 26.dp),
            horizontalAlignment = Alignment.Start,
        ) {
            Spacer(Modifier.height(56.dp))
            Image(
                painter = painterResource(R.drawable.senzo_lockup),
                contentDescription = "SENZO",
                contentScale = ContentScale.Fit,
                modifier = Modifier.height(112.dp),
            )
            Spacer(Modifier.height(10.dp))
            Text(
                text = "Your addons, your library, on every screen.",
                style = MaterialTheme.typography.bodyMedium,
                color = TextMuted,
            )
            Spacer(Modifier.height(40.dp))
            Text(
                text = if (creating) "Create a SENZO account" else "Sign in",
                style = MaterialTheme.typography.titleLarge,
                color = TextPrimary,
            )
            Spacer(Modifier.height(4.dp))
            Text(
                text = if (creating) {
                    "One account for every screen: your addons, library and progress follow you."
                } else {
                    "Sign in with the same SENZO account you use on the desktop app."
                },
                style = MaterialTheme.typography.bodySmall,
                color = TextDim,
            )
            Spacer(Modifier.height(22.dp))
            OutlinedTextField(
                value = email,
                onValueChange = { email = it },
                label = { Text("Email") },
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Email,
                    imeAction = ImeAction.Next,
                ),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password") },
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Password,
                    imeAction = ImeAction.Done,
                ),
                modifier = Modifier.fillMaxWidth(),
            )
            if (!creating) {
                TextButton(
                    onClick = {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$web/reset-password")))
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Forgot your password?", color = TextDim) }
            }
            if (creating) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                ) {
                    TextButton(
                        onClick = {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$web/terms")))
                        },
                    ) { Text("Terms of Service", color = TextDim) }
                    TextButton(
                        onClick = {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("$web/privacy")))
                        },
                    ) { Text("Privacy Policy", color = TextDim) }
                }
                Text(
                    text = "By creating an account you accept both documents.",
                    style = MaterialTheme.typography.bodySmall,
                    color = TextDim,
                )
            }
            if (message != null) {
                Spacer(Modifier.height(12.dp))
                Text(
                    text = message,
                    style = MaterialTheme.typography.bodySmall,
                    color = Color(0xFFFF8A8A),
                )
            }
            Spacer(Modifier.height(22.dp))
            Button(
                onClick = { if (creating) onSignUp(email, password) else onSignIn(email, password) },
                enabled = !signingIn,
                shape = RoundedCornerShape(50),
                colors = ButtonDefaults.buttonColors(containerColor = Accent),
                modifier = Modifier.fillMaxWidth().height(50.dp),
            ) {
                if (signingIn) {
                    CircularProgressIndicator(
                        color = Color.White,
                        strokeWidth = 2.dp,
                        modifier = Modifier.height(18.dp).width(18.dp),
                    )
                } else {
                    Text(
                        if (creating) "Create account" else "Sign in",
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }
            Spacer(Modifier.height(10.dp))
            TextButton(
                onClick = { creating = !creating },
                modifier = Modifier.fillMaxWidth().height(46.dp),
            ) {
                Text(
                    text = if (creating) "I already have an account" else "Create a SENZO account",
                    style = MaterialTheme.typography.labelLarge,
                    color = TextPrimary,
                )
            }
            // The desktop client can be used without an account, so this one
            // can be too: same official addons, everything saved on the device.
            Spacer(Modifier.height(10.dp))
            TextButton(
                onClick = onGuest,
                modifier = Modifier.fillMaxWidth().height(46.dp),
            ) {
                Text(
                    text = "Continue without an account",
                    style = MaterialTheme.typography.labelLarge,
                    color = TextPrimary,
                )
            }
            Text(
                text = "Browses the official addons and keeps your library, progress and searches on this device.",
                style = MaterialTheme.typography.bodySmall,
                color = TextDim,
            )
            Spacer(Modifier.height(18.dp))
            Text(
                text = "Passwords are sent only to SENZO and are never stored on the device.",
                style = MaterialTheme.typography.bodySmall,
                color = TextDim,
            )
            Spacer(Modifier.height(40.dp))
        }
    }
}
