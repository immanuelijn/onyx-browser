package io.github.immanuelijn.onyx

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The look of desktop Onyx (ui/onyx.css): black, flat panels, thin lines, small corners. */
object Look {
    val text = Color(0xFFF5F5F7)
    val muted = Color(0xFF9A9AA0)
    val panel = Color(0xFF121215)
    val raised = Color(0xFF1C1C21)
    val line = Color(0x14FFFFFF)
    val accent = Color(0xFF0A84FF)
    val gold = Color(0xFFE0AD45)
    val danger = Color(0xFFFF6961)
    val corner = RoundedCornerShape(8.dp)
    val colors = darkColorScheme(
        primary = accent, onPrimary = Color.White, background = Color.Black, onBackground = text, surface = panel, onSurface = text,
        surfaceContainerHigh = panel, surfaceContainerLow = panel, onSurfaceVariant = muted, outline = line,
    )
}

/** Onyx's own line icons (ui/icons.js), drawn on a 16 by 16 grid. */
object Icons {
    private fun icon(path: String): ImageVector = ImageVector.Builder(defaultWidth = 22.dp, defaultHeight = 22.dp, viewportWidth = 16f, viewportHeight = 16f)
        .addPath(PathParser().parsePathString(path).toNodes(), stroke = SolidColor(Color.White), strokeLineWidth = 1.4f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
        .build()

    val back = icon("M10 3L5 8l5 5")
    val forward = icon("M6 3l5 5-5 5")
    val plus = icon("M8 3.5v9M3.5 8h9")
    val close = icon("M4.5 4.5l7 7M11.5 4.5l-7 7")
    val more = icon("M3 4.5h10M3 8h10M3 11.5h10")
    val shield = icon("M8 1.8l5 2v4c0 3.2-2.2 5.3-5 6.4-2.8-1.1-5-3.2-5-6.4v-4zM5.8 8l1.6 1.6L10.4 6.6")
    val shieldOff = icon("M8 1.8l5 2v4c0 3.2-2.2 5.3-5 6.4-2.8-1.1-5-3.2-5-6.4v-4z")
    val star = icon("M8 2.2l1.8 3.7 4 .6-2.9 2.8.7 4L8 11.4l-3.6 1.9.7-4L2.2 6.5l4-.6z")
    val history = icon("M2 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0M8 4.5V8l2.5 1.5")
    val reload = icon("M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3")
    val search = icon("M2.5 7a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0M10.5 10.5L14 14")
    val download = icon("M8 2.5v8M4.5 7L8 10.5 11.5 7M3 13.5h10")
    val settings = icon("M2.5 4.5h7M12.5 4.5h1M2.5 11.5h1M6.5 11.5h7M9.4 4.5a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0M3.4 11.5a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0")
    val mask = icon("M1 6.5c2-1.5 4.5-1.6 7-.3 2.5-1.3 5-1.2 7 .3-.3 3-2 4.3-4 4.3-1.4 0-2.3-.8-3-1.8-.7 1-1.6 1.8-3 1.8-2 0-3.7-1.3-4-4.3z")
    val open = icon("M9 2.5h4.5V7M13.5 2.5L7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3")
    val desktop = icon("M2 3h12v8H2zM5.5 13.5h5")
    val down = icon("M4 6l4 4 4-4")
    val up = icon("M4 10l4-4 4 4")
    val trash = icon("M2.5 4.5h11M6 4.5V3a.5.5 0 0 1 .5-.5h3a.5.5 0 0 1 .5.5v1.5M4 4.5l.7 8.2a1 1 0 0 0 1 .8h4.6a1 1 0 0 0 1-.8l.7-8.2")
}

/** An icon that can be pressed: at least 48 dp, with a name for screen readers. */
@Composable
fun Press(icon: ImageVector, name: String, modifier: Modifier = Modifier, on: Boolean = true, tint: Color = Look.text, press: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    Box(modifier.size(48.dp).clickable(touch, ripple(bounded = false, radius = 24.dp), enabled = on, role = Role.Button, onClick = press), Alignment.Center) {
        Icon(icon, name, tint = if (on) tint else tint.copy(alpha = .3f))
    }
}

/** One line in a menu or list. */
@Composable
fun Line(title: String, modifier: Modifier = Modifier, icon: ImageVector? = null, below: String? = null, tint: Color = Look.text, end: @Composable () -> Unit = {}, press: () -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button, onClick = press).padding(start = 20.dp, end = 8.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        icon?.let { Icon(it, null, tint = tint) }
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(title, color = tint, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            below?.let { Text(it, color = Look.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        end()
    }
}

/** A setting that is on or off. */
@Composable
fun Toggle(title: String, below: String, on: Boolean, change: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).toggleable(on, role = Role.Switch, onValueChange = change).padding(horizontal = 20.dp, vertical = 10.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, color = Look.text, fontSize = 16.sp)
            Text(below, color = Look.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
        Switch(on, null, colors = SwitchDefaults.colors(checkedTrackColor = Look.accent, checkedThumbColor = Color.White, uncheckedTrackColor = Look.raised, uncheckedThumbColor = Look.muted, uncheckedBorderColor = Look.line))
    }
}

@Composable
fun Heading(text: String) = Text(text, Modifier.padding(start = 20.dp, top = 24.dp, bottom = 6.dp), color = Look.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)

@Composable
fun Solid(text: String, modifier: Modifier = Modifier, press: () -> Unit) = Box(
    modifier.heightIn(min = 48.dp).clip(Look.corner).background(Look.accent).clickable(role = Role.Button, onClick = press).padding(horizontal = 22.dp),
    Alignment.Center,
) { Text(text, color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Medium) }

@Composable
fun Quiet(text: String, modifier: Modifier = Modifier, press: () -> Unit) = Box(
    modifier.heightIn(min = 48.dp).clip(Look.corner).border(1.dp, Look.line, Look.corner).clickable(role = Role.Button, onClick = press).padding(horizontal = 22.dp),
    Alignment.Center,
) { Text(text, color = Look.text, fontSize = 16.sp) }
