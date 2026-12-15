package saneai.rain.ui

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import saneai.rain.Attachments

/** The three ways to add something to the next message, kept together so the sheet can use them. */
class Attachers(val photos: () -> Unit, val camera: () -> Unit, val files: () -> Unit)

@Composable
fun rememberAttachers(chat: ChatController): Attachers {
    val context = LocalContext.current
    val pickPhotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(8)) { uris ->
        chat.attach(context, uris)
    }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        chat.attach(context, uris)
    }
    var shot by remember { mutableStateOf<java.io.File?>(null) }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { saved ->
        val file = shot ?: return@rememberLauncherForActivityResult
        shot = null
        if (saved && file.length() > 0) chat.attachPhoto(context, file) else file.delete()
    }
    return remember(chat) {
        Attachers(
            photos = { pickPhotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
            camera = {
                val file = Attachments.cameraFile(context)
                shot = file
                val uri = androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".files", file)
                runCatching { takePhoto.launch(uri) }.onFailure {
                    shot = null
                    chat.error = "This phone has no camera app to take a photo with."
                }
            },
            files = { pickFiles.launch(arrayOf("*/*")) },
        )
    }
}

/** A row under the tiles: somewhere to go from the chat. */
class AddRow(val icon: ImageVector, val title: String, val note: String, val onPick: () -> Unit)

/**
 * "Add to chat": Camera, Photos and Files as big tiles, then rows for the
 * rest. It rises from the bottom over a scrim and closes on any pick.
 */
@Composable
fun AddSheet(open: Boolean, onClose: () -> Unit, pick: Attachers, rows: List<AddRow>) {
    val reduced = LocalReducedMotion.current
    BackHandler(enabled = open, onBack = onClose)
    AnimatedVisibility(open, enter = fadeIn(tween(if (reduced) 0 else 220)), exit = fadeOut(tween(if (reduced) 0 else 180))) {
        Box(
            Modifier
                .fillMaxSize()
                .background(Rain.scrim)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose),
        )
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(
            open,
            enter = slideInVertically(tween(if (reduced) 0 else 340, easing = RainEase)) { it },
            exit = slideOutVertically(tween(if (reduced) 0 else 240, easing = RainEase)) { it },
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(topStart = 32.dp, topEnd = 32.dp))
                    .background(Rain.sheet2)
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                    .navigationBarsPadding()
                    .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            ) {
                Box(Modifier.fillMaxWidth().padding(top = 10.dp), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(width = 40.dp, height = 5.dp).clip(CircleShape).background(Rain.line2))
                }
                Row(
                    Modifier.fillMaxWidth().padding(start = 6.dp, top = 10.dp, bottom = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Add to chat", color = Rain.ink, fontWeight = FontWeight(800), fontSize = 24.sp, modifier = Modifier.weight(1f))
                    CircleButton(RainIcons.Close, "Close", onClose, size = 40.dp, edge = null, iconSize = 18.dp)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Tile(RainIcons.Camera, "Camera", Modifier.weight(1f)) { onClose(); pick.camera() }
                    Tile(RainIcons.Photo, "Photos", Modifier.weight(1f)) { onClose(); pick.photos() }
                    Tile(RainIcons.Clip, "Files", Modifier.weight(1f)) { onClose(); pick.files() }
                }
                Spacer(Modifier.height(12.dp))
                Column(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).background(Rain.s1),
                ) {
                    rows.forEachIndexed { i, row ->
                        if (i > 0) Box(Modifier.fillMaxWidth().padding(start = 60.dp).height(1.dp).background(Rain.line))
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable(role = Role.Button) { onClose(); row.onPick() }
                                .padding(horizontal = 18.dp, vertical = 14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(row.icon, null, tint = Rain.ink, modifier = Modifier.size(24.dp))
                            HGap(18.dp)
                            Column(Modifier.weight(1f)) {
                                Text(row.title, color = Rain.ink, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                                Text(row.note, color = Rain.muted, fontSize = 14.sp, lineHeight = 18.sp)
                            }
                            Icon(RainIcons.Forward, null, tint = Rain.faint, modifier = Modifier.size(18.dp))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Tile(icon: ImageVector, label: String, modifier: Modifier, onClick: () -> Unit) {
    Column(
        modifier
            .height(104.dp)
            .clip(RoundedCornerShape(22.dp))
            .background(Rain.s1)
            .clickable(role = Role.Button, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(28.dp))
        Spacer(Modifier.height(10.dp))
        Text(label, color = Rain.ink, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
    }
}
