package saneai.rain.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import saneai.rain.AppTools

/**
 * A connection wants to change something, and RAIN stops for the person's
 * yes. The green pill and the green Allow are the only green on screen, so
 * green always means "this waits for you". Saying no is the safe answer, so
 * it is a plain button, never red.
 */
@Composable
fun AskFirstDialog() {
    val asking by AppTools.asking.collectAsState()
    asking?.let { ask ->
        Dialog(onDismissRequest = { ask.refuse() }) {
            Surface(color = Rain.s1, shape = RoundedCornerShape(30.dp)) {
                Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    WaitsForYou()
                    Text(ask.request.connection, color = Rain.muted, fontSize = 15.sp)
                    Text(actionTitle(ask.request.action), color = Rain.ink, fontWeight = Heavy, fontSize = 24.sp)
                    // What will be sent, as the connection will receive it.
                    Text(
                        ask.request.details,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        color = Rain.ink2,
                        maxLines = 10,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(Rain.field, RoundedCornerShape(18.dp))
                            .padding(14.dp),
                    )
                    // Stacked, full width: both labels fit at any text size,
                    // and the yes sits where the thumb lands first.
                    Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Pill("Allow", { ask.allow() }, Modifier.fillMaxWidth(), PillKind.Go)
                        Pill("Don't allow", { ask.refuse() }, Modifier.fillMaxWidth(), PillKind.Outline)
                    }
                }
            }
        }
    }
}

/** "create_issue" reads as "Create issue". */
private fun actionTitle(action: String): String =
    action.replace('_', ' ').replace('-', ' ').trim().replaceFirstChar { it.uppercase() }
