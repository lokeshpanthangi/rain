package saneai.rain.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import saneai.rain.AppTools
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RainApp
import uniffi.rain_core.Message
import uniffi.rain_core.ReplyListener
import uniffi.rain_core.Role

/** One line on screen: a saved message, or the reply still arriving. */
private data class Line(val key: String, val role: Role, val text: String)

@Composable
fun ChatScreen(app: RainApp, conversationId: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    var title by remember { mutableStateOf("") }
    var saved by remember { mutableStateOf<List<Message>>(emptyList()) }
    var pending by remember { mutableStateOf<String?>(null) }
    var streaming by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var draft by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }
    val tools = remember { AppTools(app) }
    val doing by AppTools.doing.collectAsState()
    val asking by AppTools.asking.collectAsState()

    suspend fun reload() {
        io {
            val chat = app.core.listConversations().firstOrNull { it.id == conversationId }
            chat?.title.orEmpty() to app.core.messages(conversationId)
        }.onSuccess { (t, m) ->
            title = t
            saved = m
        }.onFailure { error = it.friendly() }
    }

    LaunchedEffect(conversationId) { reload() }
    // Leaving the chat stops a reply that is still coming.
    DisposableEffect(conversationId) { onDispose { if (busy) app.core.cancel() } }

    val lines = buildList {
        saved.forEach { add(Line(it.id, it.role, it.text)) }
        pending?.let { add(Line("pending", Role.USER, it)) }
        streaming?.let { add(Line("streaming", Role.ASSISTANT, it.ifEmpty { "…" })) }
    }

    LaunchedEffect(lines.size, streaming?.length) {
        if (lines.isNotEmpty()) listState.scrollToItem(lines.lastIndex)
    }

    val send: () -> Unit = send@{
        val text = draft.trim()
        if (text.isEmpty() || busy) return@send
        draft = ""
        error = null
        busy = true
        pending = text
        streaming = ""
        AppTools.clearActivity()
        scope.launch {
            val listener = object : ReplyListener {
                private val sofar = StringBuilder()
                override fun onText(text: String): Boolean {
                    sofar.append(text)
                    val now = sofar.toString()
                    scope.launch(Dispatchers.Main) { streaming = now }
                    return true
                }
            }
            val result = io {
                app.core.sendMessage(conversationId, text, Models.choice(app), listener, OnDeviceModel, tools)
            }
            withContext(Dispatchers.Main) {
                result.onFailure { error = it.friendly() }
                reload()
                pending = null
                streaming = null
                busy = false
                AppTools.clearActivity()
            }
        }
    }

    Column(Modifier.fillMaxSize()) {
        Header(
            title = {
                Text(
                    title.ifEmpty { "Chat" },
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            },
            onBack = onBack,
            actions = { TextButton(onClick = { confirmDelete = true }) { Text("Delete", color = Rain.danger) } },
        )
        HorizontalDivider(color = Rain.line)

        Box(Modifier.weight(1f)) {
            if (lines.isEmpty()) {
                Column(Modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Say what you need done", style = MaterialTheme.typography.titleMedium)
                    Note("RAIN plans it, does the small steps and stops for your yes before anything is sent, paid or deleted.")
                    Note("Replies come from " + Models.label(Models.provider(app.core)) + ". You can change it in Settings.")
                }
            }
            LazyColumn(
                state = listState,
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(lines, key = { it.key }) { line -> Bubble(line) }
            }
        }

        when {
            asking != null -> WaitsForYou(modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
            busy -> doing?.let { Note(it, Modifier.padding(horizontal = 16.dp)) }
        }
        Box(Modifier.padding(horizontal = 16.dp)) { ErrorLine(error) }

        Row(
            Modifier
                .fillMaxWidth()
                .padding(12.dp),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = draft,
                onValueChange = { draft = it },
                modifier = Modifier.weight(1f),
                placeholder = { Text("Message RAIN") },
                maxLines = 6,
                colors = fieldColors(),
                shape = MaterialTheme.shapes.small,
            )
            if (busy) {
                QuietButton("Stop", onClick = { app.core.cancel() })
            } else {
                PrimaryButton("Send", send, enabled = draft.isNotBlank())
            }
        }
    }

    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Delete this chat?") },
            text = { Text("Its messages are removed from this phone. This can't be undone.") },
            confirmButton = {
                TextButton(onClick = {
                    confirmDelete = false
                    scope.launch {
                        io { app.core.deleteConversation(conversationId) }
                            .onSuccess { onBack() }
                            .onFailure { error = it.friendly() }
                    }
                }) { Text("Delete", color = Rain.danger) }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Keep it", color = Rain.ink) } },
            containerColor = Rain.paper,
        )
    }
}

@Composable
private fun Bubble(line: Line) {
    val mine = line.role == Role.USER
    Row(Modifier.fillMaxWidth(), horizontalArrangement = if (mine) Arrangement.End else Arrangement.Start) {
        Surface(
            color = if (mine) Rain.ink else Rain.paper,
            contentColor = if (mine) Rain.paper else Rain.ink,
            shape = MaterialTheme.shapes.medium,
            border = if (mine) null else BorderStroke(1.dp, Rain.line),
            modifier = Modifier.widthIn(max = 320.dp),
        ) {
            SelectionContainer {
                Text(line.text, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp))
            }
        }
    }
}
