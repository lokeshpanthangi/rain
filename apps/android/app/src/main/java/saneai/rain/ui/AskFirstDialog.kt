package saneai.rain.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import saneai.rain.AppTools

/**
 * The one moment of colour in the app: a connection wants to change
 * something, and RAIN stops for the person's yes. The leaf-green band says
 * "this waits for you"; everything else on the card stays quiet. Saying no
 * is the safe answer, so it is a plain button, never red.
 */
@Composable
fun AskFirstDialog() {
    val asking by AppTools.asking.collectAsState()
    asking?.let { ask ->
        Dialog(onDismissRequest = { ask.refuse() }) {
            Surface(color = Rain.paper, shape = MaterialTheme.shapes.large) {
                Column {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .background(Rain.accentWash)
                            .padding(horizontal = 20.dp, vertical = 12.dp),
                    ) { WaitsForYou() }
                    Column(
                        Modifier.padding(20.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(ask.request.connection, style = MaterialTheme.typography.labelLarge, color = Rain.inkSoft)
                        Text(actionTitle(ask.request.action), style = MaterialTheme.typography.titleLarge)
                        // What will be sent, as the connection will receive it.
                        Text(
                            ask.request.details,
                            style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                            color = Rain.inkSoft,
                            maxLines = 10,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(Rain.mist, MaterialTheme.shapes.small)
                                .padding(12.dp),
                        )
                    }
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(start = 20.dp, end = 20.dp, bottom = 20.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    ) {
                        QuietButton("Don't allow", onClick = { ask.refuse() })
                        PrimaryButton("Allow", onClick = { ask.allow() })
                    }
                }
            }
        }
    }
}

/** "create_issue" reads as "Create issue". */
private fun actionTitle(action: String): String =
    action.replace('_', ' ').replace('-', ' ').trim().replaceFirstChar { it.uppercase() }
