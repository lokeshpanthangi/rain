package saneai.rain.ui

import android.Manifest
import android.app.AlarmManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import saneai.rain.Briefs
import saneai.rain.Phone
import saneai.rain.RainApp

/** One thing the phone has to allow, asked for once, during setup. */
internal data class Ask(
    val id: String,
    val title: String,
    val why: String,
    val icon: ImageVector,
    /** A runtime permission the system asks about, or null when it's a settings page. */
    val permission: String?,
    val allowed: Boolean,
)

/** The phone permissions RAIN uses, the ones that apply to this phone and build. */
internal fun setupAsks(context: Context, name: String): List<Ask> {
    fun has(p: String) = ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED
    return buildList {
        if (Build.VERSION.SDK_INT >= 33) {
            add(Ask("notes", "Notifications", "So reminders, scheduled tasks and $name's messages reach you.", RainIcons.Bell, Manifest.permission.POST_NOTIFICATIONS, has(Manifest.permission.POST_NOTIFICATIONS)))
        }
        add(Ask("mic", "Microphone", "So you can talk to $name instead of typing.", RainIcons.Mic, Manifest.permission.RECORD_AUDIO, has(Manifest.permission.RECORD_AUDIO)))
        add(Ask("calendar", "Calendar", "So your day brief lists today's events. Read only.", RainIcons.Calendar, Manifest.permission.READ_CALENDAR, has(Manifest.permission.READ_CALENDAR)))
        // Only "while using RAIN" here. "All the time" is asked only when nudges near places are turned on.
        add(Ask("location", "Location", "So $name can plan routes to your errands. Only while RAIN is open.", RainIcons.Pin, Manifest.permission.ACCESS_FINE_LOCATION, saneai.rain.Places.hasLocation(context)))
        // Android 12 asks for exact alarms on a settings page; 13 and later allow them for reminder apps.
        if (Build.VERSION.SDK_INT in 31..32) {
            val exact = context.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()
            add(Ask("alarms", "Alarms on time", "So reminders ring on the minute you set.", RainIcons.Routines, null, exact))
        }
        // Assistant mode: holding the home button opens a fresh chat. Android has no
        // pop-up for this, so Allow opens the phone's page for picking the assistant app.
        add(Ask("assistant", "Assistant app", "So holding the home button opens $name, ready to listen.", RainIcons.Phone, null, Phone.isDefaultAssistant(context)))
        if (Phone.readsTexts) {
            add(Ask("texts", "Texts", "To group your SMS and add up spending. $name never sends a text.", RainIcons.Texts, Manifest.permission.READ_SMS, Phone.textsAllowed(context)))
        }
    }
}

/** Location asks for precise and approximate together, so the person can pick either. */
private fun permissionsOf(ask: Ask): Array<String> = when (ask.id) {
    "location" -> arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)
    else -> listOfNotNull(ask.permission).toTypedArray()
}

/** Rows that open a settings page rather than a pop-up, so Allow all skips them. */
private val SETTINGS_PAGES = setOf("texts", "alarms", "assistant")

/** What setup's permission step needs: the list, one Allow, and Allow all. */
internal class SetupAsks(val asks: List<Ask>, val allow: (Ask) -> Unit, val allowAll: () -> Unit) {
    /** Everything that a button can still ask for is allowed. */
    val done: Boolean get() = asks.all { it.allowed || it.id in SETTINGS_PAGES }
}

@Composable
internal fun rememberSetupAsks(app: RainApp, name: String): SetupAsks {
    val context = LocalContext.current
    var seen by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { seen++ }
    val asks = remember(seen, name) { setupAsks(context, name) }
    // Texts wait on the assistant role; once the person comes back holding it, ask for texts once.
    var textsWaiting by remember { mutableStateOf(false) }

    val many = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { granted ->
        if (granted[Manifest.permission.READ_CALENDAR] == true) {
            app.prefs.setPhoneCalendar(true)
            Briefs.stale.value = true
        }
        if (granted[Manifest.permission.READ_SMS] == true) app.prefs.setReadTexts(true)
        seen++
    }

    fun allow(ask: Ask) {
        when {
            ask.id == "alarms" -> runCatching {
                context.startActivity(Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:${context.packageName}")))
            }
            // Android lets only the phone's assistant app read texts, so that comes first.
            ask.id == "assistant" -> Phone.openAssistantSettings(context)
            ask.id == "texts" && !Phone.isDefaultAssistant(context) -> {
                textsWaiting = true
                Phone.openAssistantSettings(context)
            }
            ask.permission != null -> many.launch(permissionsOf(ask))
        }
    }

    LaunchedEffect(seen) {
        if (textsWaiting && Phone.isDefaultAssistant(context)) {
            textsWaiting = false
            if (!Phone.textsAllowed(context)) many.launch(arrayOf(Manifest.permission.READ_SMS))
        }
    }

    return SetupAsks(asks, ::allow) {
        val open = asks.filter { !it.allowed && it.permission != null && it.id !in SETTINGS_PAGES }.flatMap { permissionsOf(it).toList() }
        if (open.isNotEmpty()) many.launch(open.toTypedArray())
    }
}

/**
 * Setup's permission step: every permission RAIN uses, each with a plain
 * reason and its own Allow button. Later screens only ask again when
 * something here was skipped.
 */
@Composable
internal fun PermissionsList(setup: SetupAsks, name: String) {
    Note("Allow these now and $name won't have to stop and ask later. You can change each one in your phone's settings.")
    Gap(16.dp)
    Group {
        setup.asks.forEachIndexed { i, ask ->
            if (i > 0) RowLine()
            GroupRow(ask.title, ask.why, ask.icon) {
                if (ask.allowed) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(RainIcons.Check, null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                        Text(" Allowed", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 15.sp)
                    }
                } else {
                    Pill("Allow", { setup.allow(ask) }, kind = PillKind.Soft, height = 40.dp, padH = 16.dp)
                }
            }
        }
    }
    Gap(12.dp)
    Note("Camera and files are asked for the first time you add a photo or a file, when Android shows them.")
}

