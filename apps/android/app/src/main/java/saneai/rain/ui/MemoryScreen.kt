package saneai.rain.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import saneai.rain.RainApp
import uniffi.rain_core.MemoryNote

@Composable
fun MemoryScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf<List<MemoryNote>?>(null) }
    var query by remember { mutableStateOf("") }
    var draft by remember { mutableStateOf("") }
    var editing by remember { mutableStateOf<String?>(null) }
    var editText by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }

    suspend fun reload() {
        val q = query.trim()
        io { if (q.isEmpty()) app.core.memoryNotes() else app.core.searchMemory(q) }
            .onSuccess { notes = it; error = null }
            .onFailure { error = it.friendly() }
    }

    LaunchedEffect(query) { reload() }

    fun act(block: () -> Unit) {
        scope.launch {
            io(block).onSuccess { reload() }.onFailure { error = it.friendly() }
        }
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = top, bottom = bottom),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { PageTitle("Memory") }
            item {
                Note("Notes $name reads before every reply. They stay on this phone.")
            }
            item {
                Card {
                    OutlinedTextField(
                        value = draft,
                        onValueChange = { draft = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Something $name should remember") },
                        minLines = 2,
                        colors = fieldColors(),
                    )
                    PrimaryButton("Remember it", onClick = {
                        val text = draft.trim()
                        if (text.isNotEmpty()) {
                            draft = ""
                            act { app.core.addMemory(text) }
                        }
                    }, enabled = draft.isNotBlank())
                }
            }
            item {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Search notes") },
                    singleLine = true,
                    colors = fieldColors(),
                )
            }
            item { ErrorLine(error) }
            val list = notes.orEmpty()
            if (notes != null && list.isEmpty()) {
                item {
                    Note(if (query.isBlank()) "No notes yet." else "No notes match that search.")
                }
            }
            items(list, key = { it.id }) { note ->
                Card {
                    if (editing == note.id) {
                        OutlinedTextField(
                            value = editText,
                            onValueChange = { editText = it },
                            modifier = Modifier.fillMaxWidth(),
                            minLines = 2,
                            colors = fieldColors(),
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            PrimaryButton("Save", onClick = {
                                val text = editText.trim()
                                editing = null
                                act { app.core.updateMemory(note.id, text) }
                            }, enabled = editText.isNotBlank())
                            QuietButton("Cancel", onClick = { editing = null })
                        }
                    } else {
                        Text(note.text, style = MaterialTheme.typography.bodyLarge)
                        Text("Updated " + whenText(note.updatedAt), style = MaterialTheme.typography.labelSmall, color = Rain.muted)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            QuietButton("Edit", onClick = {
                                editing = note.id
                                editText = note.text
                            })
                            QuietButton("Forget", onClick = { act { app.core.deleteMemory(note.id) } }, danger = true)
                        }
                    }
                }
            }
        }
}
