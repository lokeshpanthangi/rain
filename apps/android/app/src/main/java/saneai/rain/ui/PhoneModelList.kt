package saneai.rain.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import saneai.rain.Models
import saneai.rain.PhoneModels
import saneai.rain.RainApp
import uniffi.rain_core.PhoneModel

/**
 * Open models to download and run on the phone. A download keeps going in
 * the background; when it's checked, [name] switches to it.
 */
@Composable
fun PhoneModelList(app: RainApp, name: String, chosen: String, onChoose: (String) -> Unit) {
    val changed by PhoneModels.changed.collectAsState()
    val states by PhoneModels.states.collectAsState()
    var models by remember { mutableStateOf<List<PhoneModel>>(emptyList()) }
    var asking by remember { mutableStateOf<PhoneModel?>(null) }
    var removing by remember { mutableStateOf<PhoneModel?>(null) }
    var note by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(changed) {
        io { PhoneModels.list(app) to Models.name(app.core) }.onSuccess { (list, saved) ->
            models = list
            // A download that just finished is now the model in use.
            if (changed > 0 && list.any { it.id == saved && it.downloaded }) onChoose(saved)
        }
    }
    // Progress comes from the phone's download manager while this is on screen.
    LaunchedEffect(Unit) {
        while (true) {
            io { PhoneModels.poll(app) }
            delay(1_000)
        }
    }

    fun start(model: PhoneModel, mobileData: Boolean) {
        error = PhoneModels.download(app, model, mobileData)
        if (error == null) {
            note = "Downloading in the background, so you can leave RAIN. $name switches to ${model.name} when it's ready."
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        GroupLabel("Download a model")
        Group {
            models.forEachIndexed { i, model ->
                if (i > 0) RowLine()
                ModelRow(
                    model = model,
                    state = states[model.id],
                    chosen = chosen == model.id,
                    onChoose = { onChoose(model.id) },
                    onDownload = {
                        error = null
                        if (model.sizeMb >= 500u && PhoneModels.onMobileData(app)) asking = model else start(model, false)
                    },
                    onStop = { PhoneModels.cancel(app, model.id) },
                    onRemove = { removing = model },
                )
            }
        }
        Note("These run on the phone: nothing you say leaves it. Bigger models answer better but take more room and memory.")
        note?.let { Note(it) }
        ErrorLine(error)
    }

    asking?.let { model ->
        AlertDialog(
            onDismissRequest = { asking = null },
            containerColor = Rain.s1,
            title = { Text("${model.name} is ${PhoneModels.size(model.sizeMb)}", color = Rain.ink, fontWeight = FontWeight.Bold) },
            text = { Text("You're on mobile data. Wait for Wi-Fi, or download it now on mobile data?", color = Rain.ink2) },
            confirmButton = {
                TextButton(onClick = { asking = null; start(model, false) }) {
                    Text("Wait for Wi-Fi", color = Rain.ink, fontWeight = FontWeight.Bold)
                }
            },
            dismissButton = {
                TextButton(onClick = { asking = null; start(model, true) }) {
                    Text("Use mobile data", color = Rain.ink2)
                }
            },
        )
    }

    removing?.let { model ->
        AlertDialog(
            onDismissRequest = { removing = null },
            containerColor = Rain.s1,
            title = { Text("Remove ${model.name}?", color = Rain.ink, fontWeight = FontWeight.Bold) },
            text = { Text("It frees ${PhoneModels.size(model.sizeMb)}. You can download it again later.", color = Rain.ink2) },
            confirmButton = {
                TextButton(onClick = {
                    removing = null
                    error = PhoneModels.delete(app, model.id)
                    if (chosen == model.id) onChoose("")
                }) { Text("Remove", color = Rain.danger, fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                TextButton(onClick = { removing = null }) { Text("Keep", color = Rain.ink2) }
            },
        )
    }
}

@Composable
private fun ModelRow(
    model: PhoneModel,
    state: PhoneModels.State?,
    chosen: Boolean,
    onChoose: () -> Unit,
    onDownload: () -> Unit,
    onStop: () -> Unit,
    onRemove: () -> Unit,
) {
    val facts = buildString {
        if (model.recommended) append("Best for this phone. ")
        append("${PhoneModels.size(model.sizeMb)}, needs ${model.ramGb} GB of memory. ${model.about}. ")
        append("${model.maker}, ${model.licence}.")
        if (!model.fits && model.runsHere) append(" This phone may be short of memory for it.")
        if (!model.runsHere) append(" RAIN can't run it yet.")
    }
    Column {
        GroupRow(
            title = model.name,
            sub = facts,
            titleColor = if (model.runsHere) Rain.ink else Rain.muted,
            onClick = if (model.downloaded) onChoose else null,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                when {
                    model.downloaded -> {
                        if (chosen) Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                        Pill("Remove", onClick = onRemove, kind = PillKind.Danger, height = 36.dp, padH = 14.dp)
                    }
                    state is PhoneModels.State.Downloading ->
                        Pill("Stop", onClick = onStop, kind = PillKind.Outline, height = 36.dp, padH = 14.dp)
                    state is PhoneModels.State.Checking -> Text("Checking", color = Rain.muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    !model.runsHere -> Text("Not yet", color = Rain.muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    else -> Pill("Download", onClick = onDownload, kind = PillKind.Ink, height = 36.dp, padH = 14.dp)
                }
            }
        }
        val line = when (state) {
            is PhoneModels.State.Downloading ->
                if (state.waitingForWifi) "Waiting for Wi-Fi" else "Downloading, ${state.percent}%"
            PhoneModels.State.Checking -> "Checking the file matches the maker's"
            is PhoneModels.State.Failed -> state.reason
            null -> null
        }
        if (line != null) {
            Column(Modifier.padding(start = 18.dp, end = 18.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (state is PhoneModels.State.Downloading) {
                    LinearProgressIndicator(
                        progress = { state.percent / 100f },
                        modifier = Modifier.fillMaxWidth(),
                        color = Rain.ink,
                        trackColor = Rain.line,
                    )
                }
                Text(line, color = if (state is PhoneModels.State.Failed) Rain.danger else Rain.muted, fontSize = 14.sp)
            }
        }
        model.licenceNote?.let {
            Text(it, color = Rain.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 12.dp))
        }
    }
}
