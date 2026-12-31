package com.senzo.app.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * SENZO's mobile palette, aligned with the desktop brand identity.
 *
 * The desktop app uses a cyan-on-navy cinematic palette. Mobile keeps the same
 * identity, with deeper surfaces tuned for OLED screens and touch-first UI.
 */
val Background = Color(0xFF05070B)
val BackgroundElevated = Color(0xFF0A1018)
val Surface = Color(0xFF0D1420)
val SurfaceHigh = Color(0xFF161D2B)
val SurfaceRaised = Color(0xFF1A2231)
val Accent = Color(0xFF3AD7F2)
val AccentDeep = Color(0xFF17A8C4)
val OnAccent = Color(0xFF041015)
val TextPrimary = Color(0xFFE9EEF7)
val TextMuted = Color(0xFF97A4B8)
val TextDim = Color(0xFF6F7C8F)
val Gold = Color(0xFFFBBF24)
val Success = Color(0xFF34D399)
val Danger = Color(0xFFFB7185)
val Outline = Color(0xFF1D2836)
val OutlineStrong = Color(0xFF2A374A)

private val SenzoColors = darkColorScheme(
    primary = Accent,
    onPrimary = OnAccent,
    primaryContainer = Accent.copy(alpha = 0.16f),
    onPrimaryContainer = TextPrimary,
    secondary = Success,
    onSecondary = Color(0xFF062016),
    background = Background,
    onBackground = TextPrimary,
    surface = Surface,
    onSurface = TextPrimary,
    surfaceVariant = SurfaceHigh,
    onSurfaceVariant = TextMuted,
    surfaceContainer = BackgroundElevated,
    surfaceContainerHigh = SurfaceRaised,
    outline = Outline,
    outlineVariant = OutlineStrong,
    error = Danger,
    onError = Color(0xFF2A0B10),
)

private val SenzoTypography = Typography(
    displaySmall = TextStyle(
        fontSize = 34.sp,
        lineHeight = 38.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-0.5).sp,
    ),
    headlineMedium = TextStyle(fontSize = 26.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.2).sp),
    headlineSmall = TextStyle(fontSize = 22.sp, fontWeight = FontWeight.SemiBold),
    titleLarge = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold),
    titleSmall = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium),
    bodyLarge = TextStyle(fontSize = 15.sp, lineHeight = 22.sp),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 20.sp),
    bodySmall = TextStyle(fontSize = 12.sp, lineHeight = 16.sp),
    labelLarge = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium),
    labelSmall = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.Medium),
)

private val SenzoShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(22.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/** Applies the palette, type scale and rounded shapes the app is drawn with. */
@Composable
fun SenzoTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = SenzoColors,
        typography = SenzoTypography,
        shapes = SenzoShapes,
        content = content,
    )
}

/** The wordmark used in headers, drawn instead of shipped as an image. */
val SenzoWordmark = TextStyle(
    fontFamily = FontFamily.SansSerif,
    fontWeight = FontWeight.Black,
    fontSize = 22.sp,
    letterSpacing = 4.sp,
)
