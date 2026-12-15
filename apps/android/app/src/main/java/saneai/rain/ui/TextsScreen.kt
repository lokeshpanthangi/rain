package saneai.rain.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import saneai.rain.AppTools
import saneai.rain.Phone
import saneai.rain.RainApp
import uniffi.rain_core.SpendPeriod
import uniffi.rain_core.SpendSummary
import uniffi.rain_core.TextGroup
import uniffi.rain_core.TextGroupList
import uniffi.rain_core.TextItem
import uniffi.rain_core.TextsOverview

private val periods = listOf(
    SpendPeriod.TODAY to "Today",
    SpendPeriod.WEEK to "7 days",
    SpendPeriod.MONTH to "This month",
    SpendPeriod.LAST_MONTH to "Last month",
)

/** Asks for the phone's permission, then turns reading texts on. */
@Composable
fun rememberTurnOnTexts(app: RainApp): () -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        app.prefs.setReadTexts(ok)
    }
    return {
        when {
            Phone.textsAllowed(context) -> app.prefs.setReadTexts(true)
            // Android lets only the digital assistant app read texts here, so
            // the Texts page walks the person through picking it first.
            !Phone.isDefaultAssistant(context) -> app.prefs.setReadTexts(true)
            else -> ask.launch(Manifest.permission.READ_SMS)
        }
    }
}

/**
 * The phone's texts, read only: spending added up from bank and UPI texts,
 * then every text sorted into groups. Texts with one-time codes never show.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TextsScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val on by app.prefs.readTexts.collectAsState()
    val turnOn = rememberTurnOnTexts(app)
    val context = LocalContext.current
    // Checked again each time the person comes back from the phone's settings.
    var assistant by remember { mutableStateOf(Phone.isDefaultAssistant(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { assistant = Phone.isDefaultAssistant(context) }
    // Back from picking RAIN as the assistant after asking for texts: ask for texts now.
    LaunchedEffect(assistant) {
        if (assistant && on && !Phone.textsAllowed(context)) turnOn()
    }
    var period by remember { mutableStateOf(SpendPeriod.MONTH) }
    var spend by remember { mutableStateOf<SpendSummary?>(null) }
    var overview by remember { mutableStateOf<TextsOverview?>(null) }
    var open by remember { mutableStateOf<Set<TextGroup>>(emptySet()) }
    var error by remember { mutableStateOf<String?>(null) }
    val now = minuteTick()

    LaunchedEffect(on, now) {
        if (!on) return@LaunchedEffect
        io { app.core.textsOverview(AppTools(app), 30u) }.onSuccess { overview = it; error = null }.onFailure { error = it.friendly() }
    }
    LaunchedEffect(on, period, overview) {
        if (!on) return@LaunchedEffect
        io { app.core.spendSummary(AppTools(app), period) }.onSuccess { spend = it }.onFailure { error = it.friendly() }
    }

    PageList(top, bottom) {
        if (!on || !Phone.textsAllowed(app)) {
            item {
                Card {
                    Text("Let $name read your texts", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 19.sp)
                    Note(
                        "$name sorts your texts into groups, adds up spending from bank and UPI texts, " +
                            "and finds bills and deliveries for your day. Reading only: $name never sends a text. " +
                            "Texts with one-time codes are skipped and never shown or saved.",
                    )
                    val stopped by app.prefs.textsStopped.collectAsState()
                    if (!assistant && stopped) {
                        Note("$name stopped reading your texts because it's no longer your digital assistant app. Android lets only that app read texts. Make $name your assistant again to turn texts back on.")
                        Pill("Choose assistant app", onClick = { Phone.openAssistantSettings(context) }, height = 48.dp)
                    } else if (!assistant) {
                        Note("First, make $name your digital assistant app. Android lets only that app read texts.")
                        Pill("Choose assistant app", onClick = { Phone.openAssistantSettings(context) }, height = 48.dp)
                    } else {
                        Pill("Turn on", onClick = turnOn, height = 48.dp, icon = RainIcons.Texts)
                    }
                }
            }
            return@PageList
        }
        item { ErrorLine(error) }
        spend?.let { s ->
            item(key = "spend") {
                Card {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        periods.forEach { (p, label) -> Chip(label, period == p) { period = p } }
                    }
                    Text(s.label, color = Rain.muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                    Text(rupees(s.spent), color = Rain.ink, fontSize = 34.sp, fontWeight = FontWeight(800))
                    Text(
                        "spent in ${s.count} payment" + (if (s.count == 1u) "" else "s") +
                            if (s.received > 0) " · ${rupees(s.received)} came in" else "",
                        color = Rain.ink2,
                        fontSize = 15.sp,
                    )
                    if (s.byCategory.isNotEmpty()) {
                        HorizontalDivider(color = Rain.line)
                        val most = s.byCategory.maxOf { it.amount }.coerceAtLeast(1)
                        s.byCategory.forEach { line -> SpendBar(line.name, line.amount, line.count, most) }
                    }
                    if (s.byMerchant.isNotEmpty()) {
                        HorizontalDivider(color = Rain.line)
                        Text("Paid most", color = Rain.muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                        s.byMerchant.forEach { line ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(line.name, color = Rain.ink, fontSize = 15.sp, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(rupees(line.amount), color = Rain.ink, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                            }
                        }
                    }
                    Note(s.note)
                }
            }
        }
        overview?.let { o ->
            if (o.groups.isEmpty()) item { Note("No texts in the last 30 days.") }
            o.groups.forEach { g ->
                item(key = "g-${g.group}") {
                    GroupCard(g, expanded = g.group in open) {
                        open = if (g.group in open) open - g.group else open + g.group
                    }
                }
            }
            item(key = "foot") {
                Note(
                    (if (o.hiddenCodes > 0u) "${o.hiddenCodes} texts with one-time codes are hidden. " else "") +
                        "Texts from the last 30 days. Ask $name things like \"my spend summary this month\".",
                )
            }
        }
        item(key = "off") {
            Pill("Stop reading texts", onClick = { app.prefs.setReadTexts(false) }, kind = PillKind.Outline, height = 44.dp)
        }
    }
}

@Composable
private fun SpendBar(name: String, amount: Long, count: UInt, most: Long) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(name, color = Rain.ink, fontSize = 15.sp, modifier = Modifier.weight(1f))
            Text("${rupees(amount)} · $count", color = Rain.ink, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }
        Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(Rain.s3)) {
            Box(
                Modifier
                    .fillMaxWidth((amount.toFloat() / most).coerceIn(0.02f, 1f))
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(3.dp))
                    .background(Rain.ink),
            )
        }
    }
}

@Composable
private fun GroupCard(g: TextGroupList, expanded: Boolean, onToggle: () -> Unit) {
    Card {
        Row(
            Modifier.fillMaxWidth().press(onClick = onToggle),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(g.title, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 18.sp, modifier = Modifier.weight(1f))
            Text("${g.count}", color = Rain.muted, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        }
        val shown = if (expanded) g.items else g.items.take(3)
        shown.forEachIndexed { i, item ->
            if (i > 0) HorizontalDivider(color = Rain.line)
            TextRow(item)
        }
        if (g.items.size > 3) {
            Pill(if (expanded) "Show less" else "Show all ${g.items.size}", onClick = onToggle, kind = PillKind.Soft, height = 40.dp)
        }
    }
}

@Composable
private fun TextRow(item: TextItem) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                item.merchant ?: item.from,
                color = Rain.ink,
                fontWeight = FontWeight.Bold,
                fontSize = 15.sp,
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            item.amount?.let { Text(rupees(it), color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 15.sp) }
        }
        Text(
            listOfNotNull(whenText(item.at), item.category, item.from.takeIf { item.merchant != null }).joinToString(" · "),
            color = Rain.muted,
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(item.body, color = Rain.ink2, fontSize = 14.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
    }
}
