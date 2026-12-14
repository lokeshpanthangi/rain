package saneai.rain.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.dp
import saneai.rain.AppTools

/** Asks the person before a connection does something that changes things. */
@Composable
fun AskFirstDialog() {
    val asking by AppTools.asking.collectAsState()
    asking?.let { ask ->
        AlertDialog(
            onDismissRequest = { ask.refuse() },
            title = { Text("Let ${ask.request.connection} do this?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(ask.request.action, style = MaterialTheme.typography.titleSmall)
                    Text(ask.request.details, style = MaterialTheme.typography.bodySmall, color = Rain.inkSoft)
                }
            },
            confirmButton = { TextButton(onClick = { ask.allow() }) { Text("Allow", color = Rain.ink) } },
            dismissButton = { TextButton(onClick = { ask.refuse() }) { Text("Don't allow", color = Rain.danger) } },
            containerColor = Rain.paper,
        )
    }
}
