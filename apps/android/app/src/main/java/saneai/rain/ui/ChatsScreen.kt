package saneai.rain.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import saneai.rain.RainApp
import uniffi.rain_core.Conversation

@Composable
fun ChatsScreen(app: RainApp, onOpen: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var chats by remember { mutableStateOf<List<Conversation>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        io { app.core.listConversations() }
            .onSuccess { chats = it }
            .onFailure { error = it.friendly() }
    }

    val newChat: () -> Unit = {
        scope.launch {
            io { app.core.createConversation() }
                .onSuccess { onOpen(it.id) }
                .onFailure { error = it.friendly() }
        }
    }

    Column(Modifier.fillMaxSize()) {
        Header(title = { Wordmark() }, actions = { PrimaryButton("New chat", newChat) })
        ErrorLine(error)
        val list = chats
        when {
            list == null -> Unit
            list.isEmpty() -> Column(
                Modifier.padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("No chats on this phone yet", style = MaterialTheme.typography.titleMedium)
                Note("Start one and RAIN keeps it on this phone. Nothing leaves it unless you pick a cloud model in Settings.")
            }
            else -> LazyColumn(contentPadding = PaddingValues(bottom = 12.dp)) {
                items(list, key = { it.id }) { chat ->
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clickable { onOpen(chat.id) }
                            .padding(horizontal = 20.dp, vertical = 16.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(chat.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        chat.preview?.let {
                            Text(it, style = MaterialTheme.typography.bodyMedium, color = Rain.inkSoft, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Text(whenText(chat.updatedAt), style = MaterialTheme.typography.labelSmall, color = Rain.inkSoft)
                    }
                    HorizontalDivider(color = Rain.line)
                }
            }
        }
    }
}
