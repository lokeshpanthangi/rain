package saneai.rain.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.rain_core.RainException
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Run a core call off the main thread. */
suspend fun <T> io(block: () -> T): Result<T> = withContext(Dispatchers.IO) { runCatching(block) }

/** Text that can be shown as is: the core's own words, or a plain fallback. */
fun Throwable.friendly(): String {
    val text = when (this) {
        is RainException.Storage -> reason
        is RainException.InvalidInput -> reason
        is RainException.RateLimited -> reason
        is RainException.Model -> reason
        is RainException.Network -> reason
        is RainException.Callback -> reason
        is RainException.NotFound -> "That item no longer exists."
        is RainException.NoLocalModel -> "This phone has no on-device model. Pick a cloud model in Settings."
        else -> null
    }
    return text?.takeIf { it.isNotBlank() } ?: "Something went wrong. Try again."
}

private val timeOnly = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)
private val dateOnly = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)

/** "9:30 AM" today, otherwise the date. */
fun whenText(unixSeconds: Long): String {
    val at = Instant.ofEpochSecond(unixSeconds).atZone(ZoneId.systemDefault())
    return if (at.toLocalDate() == LocalDate.now()) at.format(timeOnly) else at.format(dateOnly)
}

/** "Mon, Dec 15 at 9:30 AM" style, for routine times. */
fun dateTimeText(unixSeconds: Long): String {
    val at = Instant.ofEpochSecond(unixSeconds).atZone(ZoneId.systemDefault())
    return at.format(dateOnly) + " at " + at.format(timeOnly)
}

/** A plain header row: optional back, a title, optional actions on the right. */
@Composable
fun Header(
    title: @Composable () -> Unit,
    onBack: (() -> Unit)? = null,
    actions: @Composable () -> Unit = {},
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 8.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onBack != null) {
            TextButton(onClick = onBack) {
                Icon(RainIcons.Back, contentDescription = null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text("Chats", color = Rain.ink)
            }
        } else {
            Box(Modifier.padding(start = 12.dp))
        }
        Box(Modifier.weight(1f)) { title() }
        actions()
    }
}

@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier,
        colors = ButtonDefaults.buttonColors(
            containerColor = Rain.ink,
            contentColor = Rain.paper,
            disabledContainerColor = Rain.mistDeep,
            disabledContentColor = Rain.inkSoft,
        ),
        shape = MaterialTheme.shapes.small,
        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 12.dp),
    ) { Text(text, fontWeight = FontWeight.Medium) }
}

@Composable
fun QuietButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, danger: Boolean = false) {
    OutlinedButton(
        onClick = onClick,
        modifier = modifier,
        border = BorderStroke(1.dp, if (danger) Rain.danger else Rain.line),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = if (danger) Rain.danger else Rain.ink),
        shape = MaterialTheme.shapes.small,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
    ) { Text(text) }
}

/** A paper card with a hairline edge. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = Rain.paper,
        shape = MaterialTheme.shapes.medium,
        border = BorderStroke(1.dp, Rain.line),
    ) { Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() } }
}

@Composable
fun fieldColors() = OutlinedTextFieldDefaults.colors(
    focusedBorderColor = Rain.ink,
    unfocusedBorderColor = Rain.line,
    focusedContainerColor = Rain.paper,
    unfocusedContainerColor = Rain.paper,
    cursorColor = Rain.ink,
    focusedLabelColor = Rain.ink,
    unfocusedLabelColor = Rain.inkSoft,
)

@Composable
fun Note(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier = modifier, style = MaterialTheme.typography.bodyMedium, color = Rain.inkSoft)
}

/**
 * The one signature mark: a small new-leaf dot beside anything that waits
 * for the person's yes. Used nowhere else, so it always means the same thing.
 */
@Composable
fun LeafDot(modifier: Modifier = Modifier) {
    Box(modifier.size(8.dp).background(Rain.accent, CircleShape))
}

/** "Waits for your yes" with the leaf dot, for a step that has stopped for the person. */
@Composable
fun WaitsForYou(text: String = "Waits for your yes", modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        LeafDot()
        Text(text, style = MaterialTheme.typography.labelLarge, color = Rain.accentDeep)
    }
}

@Composable
fun ErrorLine(text: String?) {
    if (text != null) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = Rain.danger, modifier = Modifier.padding(vertical = 4.dp))
    }
}
