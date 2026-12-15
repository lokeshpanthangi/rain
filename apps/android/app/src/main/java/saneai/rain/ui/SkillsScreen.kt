package saneai.rain.ui

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlinx.coroutines.launch
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RainApp
import uniffi.rain_core.Skill

/** What the Skills page is showing: the list, or one skill being written. */
private sealed interface Editing {
    data object None : Editing
    /** A new skill, maybe drafted from a chat. */
    data class New(val name: String = "", val description: String = "", val steps: String = "") : Editing
    data class Existing(val skill: Skill) : Editing
}

/**
 * Skills: instructions the person keeps for jobs they ask for again, with
 * any files the steps need. They write one, have one made from a chat, or
 * bring in a Claude skill (.skill, .zip or SKILL.md).
 */
@Composable
fun SkillsScreen(app: RainApp, name: String, top: Dp, bottom: Dp, chatId: String?) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var skills by remember { mutableStateOf<List<Skill>?>(null) }
    var editing by remember { mutableStateOf<Editing>(Editing.None) }
    var error by remember { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf<String?>(null) }

    suspend fun reload() {
        io { app.core.listSkills() }.onSuccess { skills = it }.onFailure { error = it.friendly() }
    }
    LaunchedEffect(Unit) { reload() }

    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            working = "Bringing in the skill…"
            io {
                val (file, fileName) = copyIn(context, uri)
                try { app.core.importSkill(file.path, fileName) } finally { file.delete() }
            }.onSuccess { editing = Editing.Existing(it); error = null; reload() }
                .onFailure { error = it.friendly() }
            working = null
        }
    }

    when (val e = editing) {
        is Editing.New, is Editing.Existing -> {
            SkillEditor(app, name, top, bottom, e) { changed ->
                editing = Editing.None
                if (changed) scope.launch { reload() }
            }
            return
        }
        Editing.None -> Unit
    }

    PageList(top, bottom) {
        item {
            Note(
                "Steps $name follows for jobs you ask for again, with any files they need. " +
                    "$name picks the right one by itself. They stay on this phone.",
            )
        }
        item {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PrimaryButton("Write a skill", onClick = { editing = Editing.New() })
                if (chatId != null) {
                    QuietButton("Make one from this chat", onClick = {
                        scope.launch {
                            working = "$name is writing it from the chat…"
                            io { app.core.skillFromChat(chatId, Models.choice(app), OnDeviceModel) }
                                .onSuccess { draft ->
                                    if (draft == null) {
                                        error = "$name couldn't write a skill from this chat. Try writing it yourself."
                                    } else {
                                        error = null
                                        editing = Editing.New(draft.name, draft.description, draft.steps)
                                    }
                                }
                                .onFailure { error = it.friendly() }
                            working = null
                        }
                    })
                }
                QuietButton("Bring in a skill file", onClick = { importer.launch(arrayOf("*/*")) })
                Text(
                    "Claude skills work here: a .skill or .zip file, or a SKILL.md.",
                    color = Rain.faint,
                    fontSize = 13.sp,
                )
            }
        }
        working?.let { item { Note(it) } }
        error?.let { item { ErrorLine(it) } }
        val list = skills
        if (list != null && list.isEmpty()) {
            item { Note("No skills yet.") }
        }
        items(list.orEmpty(), key = { it.id }) { skill ->
            Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(
                        Modifier
                            .weight(1f)
                            .clickable { editing = Editing.Existing(skill) }
                            .padding(end = 12.dp),
                    ) {
                        Text(skill.name, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(skill.description, color = Rain.muted, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (skill.files.isNotEmpty()) {
                            Text(
                                if (skill.files.size == 1) "1 file" else "${skill.files.size} files",
                                color = Rain.faint,
                                fontSize = 13.sp,
                            )
                        }
                    }
                    Toggle(skill.enabled, { on ->
                        scope.launch {
                            io { app.core.setSkillEnabled(skill.id, on) }.onFailure { error = it.friendly() }
                            reload()
                        }
                    }, label = if (skill.enabled) "${skill.name} is on" else "${skill.name} is off")
                }
            }
        }
    }
}

@Composable
private fun SkillEditor(app: RainApp, name: String, top: Dp, bottom: Dp, editing: Editing, done: (Boolean) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val existing = (editing as? Editing.Existing)?.skill
    val start = editing as? Editing.New
    var skill by remember { mutableStateOf(existing) }
    var title by remember { mutableStateOf(existing?.name ?: start?.name.orEmpty()) }
    var description by remember { mutableStateOf(existing?.description ?: start?.description.orEmpty()) }
    var steps by remember { mutableStateOf(existing?.steps ?: start?.steps.orEmpty()) }
    var error by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf(false) }
    var changed by remember { mutableStateOf(false) }

    val adder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val id = skill?.id ?: return@rememberLauncherForActivityResult
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            io {
                val (file, fileName) = copyIn(context, uri)
                try { app.core.addSkillFile(id, file.path, fileName) } finally { file.delete() }
            }.onSuccess { skill = it; changed = true; error = null }.onFailure { error = it.friendly() }
        }
    }

    androidx.activity.compose.BackHandler { done(changed) }

    PageList(top, bottom) {
        item {
            Card {
                Field(title, { title = it.take(64) }, "Like: Weekly report", label = "Name")
                Field(description, { description = it.take(400) }, "When $name should use it", label = "When to use it", singleLine = false, minLines = 2)
                Field(steps, { steps = it }, "1. First, …", label = "Steps", singleLine = false, minLines = 6)
                ErrorLine(error)
                PrimaryButton(if (skill == null) "Save skill" else "Save changes", onClick = {
                    scope.launch {
                        io { app.core.saveSkill(skill?.id, title, description, steps) }
                            .onSuccess { skill = it; changed = true; error = null; if (existing == null) done(true) }
                            .onFailure { error = it.friendly() }
                    }
                }, enabled = title.isNotBlank() && description.isNotBlank() && steps.isNotBlank())
                QuietButton("Back to skills", onClick = { done(changed) })
            }
        }
        val current = skill
        if (current != null) {
            item { GroupLabel("Files") }
            item {
                Note("Notes, templates, data and scripts the steps use. Python and JavaScript run in a sealed box on this phone, with no internet.")
            }
            items(current.files, key = { it }) { file ->
                Card {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(file, color = Rain.ink, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        TextButton(onClick = {
                            scope.launch {
                                io { app.core.removeSkillFile(current.id, file) }
                                    .onSuccess { skill = it; changed = true }
                                    .onFailure { error = it.friendly() }
                            }
                        }) { Text("Remove", color = Rain.danger) }
                    }
                }
            }
            item {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    QuietButton("Add a file", onClick = { adder.launch(arrayOf("*/*")) })
                    QuietButton("Delete skill", onClick = { deleting = true }, danger = true)
                }
            }
        }
    }

    if (deleting && skill != null) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            containerColor = Rain.s1,
            title = { Text("Delete ${skill?.name}?", color = Rain.ink) },
            text = { Text("Its steps and files leave this phone. This can't be undone.", color = Rain.ink2) },
            confirmButton = {
                TextButton(onClick = {
                    val id = skill?.id ?: return@TextButton
                    deleting = false
                    scope.launch {
                        io { app.core.deleteSkill(id) }.onSuccess { done(true) }.onFailure { error = it.friendly() }
                    }
                }) { Text("Delete", color = Rain.danger) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Keep", color = Rain.ink) } },
        )
    }
}

/** Copy a picked file into the cache, keeping its own name. */
private fun copyIn(context: Context, uri: Uri): Pair<File, String> {
    val shown = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0) else null
    } ?: "file"
    val file = File(context.cacheDir, "skill-in-${System.nanoTime()}")
    context.contentResolver.openInputStream(uri)?.use { input -> file.outputStream().use { input.copyTo(it) } }
        ?: throw IllegalStateException("That file couldn't be opened.")
    return file to shown
}
