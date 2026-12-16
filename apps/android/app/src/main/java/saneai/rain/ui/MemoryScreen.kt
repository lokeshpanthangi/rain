package saneai.rain.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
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
import uniffi.rain_core.MemoryChange
import uniffi.rain_core.MemoryNote

/** What each kind of note is called on the Memory screen, in the order shown. */
private val kindNames = listOf(
    "plan" to "Plans and dates",
    "about" to "About you",
    "person" to "People",
    "place" to "Places",
    "like" to "Likes",
    "habit" to "Habits",
    "note" to "Notes",
)

@Composable
fun MemoryScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf<List<MemoryNote>?>(null) }
    var changes by remember { mutableStateOf<List<MemoryChange>>(emptyList()) }
    var history by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var draft by remember { mutableStateOf("") }
    var editing by remember { mutableStateOf<String?>(null) }
    var editText by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }

    suspend fun reload() {
        val q = query.trim()
        io { (if (q.isEmpty()) app.core.memoryNotes() else app.core.searchMemory(q)) to app.core.memoryChanges(60u) }
            .onSuccess { (n, c) -> notes = n; changes = c; error = null }
            .onFailure { error = it.friendly() }
    }

    LaunchedEffect(query) { reload() }

    fun act(block: () -> Unit) {
        scope.launch {
            io(block).onSuccess { reload() }.onFailure { error = it.friendly() }
        }
    }

    PageList(top, bottom) {
        item {
            Note("Notes $name reads before every reply. They stay on this phone.")
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("Notes", !history) { history = false }
                Chip("Changes", history) { history = true }
            }
        }
        item { ErrorLine(error) }
        if (history) {
            if (changes.isEmpty()) item { Note("No changes yet.") }
            items(changes, key = { "c${it.n}" }) { change -> ChangeCard(change, name) { act { app.core.undoMemoryChange(change.n) } } }
            return@PageList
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
        val list = notes.orEmpty()
        if (notes != null && list.isEmpty()) {
            item {
                Note(if (query.isBlank()) "No notes yet." else "No notes match that search.")
            }
        }
        // Grouped by kind, plans first, soonest first.
        kindNames.forEach { (kind, label) ->
            val group = list.filter { (it.kind.takeIf { k -> kindNames.any { n -> n.first == k } } ?: "note") == kind }
                .let { g -> if (kind == "plan") g.sortedBy { it.day ?: "9999" } else g }
            if (group.isEmpty()) return@forEach
            item(key = "label-$kind") { GroupLabel(label) }
            items(group, key = { it.id }) { note ->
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
                        val by = when (note.source) {
                            "rainmo" -> " by RAINMO"
                            "chat" -> " in a chat"
                            else -> ""
                        }
                        val day = note.day?.let { "For $it · " }.orEmpty()
                        Text(day + "Updated " + whenText(note.updatedAt) + by, style = MaterialTheme.typography.labelSmall, color = Rain.muted)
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
}

/** One change to memory: what it was, who made it, and Undo. */
@Composable
private fun ChangeCard(change: MemoryChange, name: String, onUndo: () -> Unit) {
    Card {
        val what = when (change.action) {
            "added" -> "Added"
            "changed" -> "Changed"
            else -> "Forgot"
        }
        val who = when (change.by) {
            "rainmo" -> "RAINMO"
            "chat" -> name
            else -> "You"
        }
        Text("$what by $who · ${whenText(change.at)}", style = MaterialTheme.typography.labelSmall, color = Rain.muted)
        Column(Modifier.padding(top = 2.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            when (change.action) {
                "changed" -> {
                    Text("Was: ${change.before.orEmpty()}", color = Rain.muted)
                    Text("Now: ${change.after.orEmpty()}", style = MaterialTheme.typography.bodyLarge)
                }
                "added" -> Text(change.after.orEmpty(), style = MaterialTheme.typography.bodyLarge)
                else -> Text(change.before.orEmpty(), style = MaterialTheme.typography.bodyLarge)
            }
        }
        if (change.undone) {
            Note("Undone")
        } else {
            QuietButton("Undo", onClick = onUndo)
        }
    }
}
