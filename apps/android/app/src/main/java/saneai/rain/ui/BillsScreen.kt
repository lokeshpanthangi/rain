package saneai.rain.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.RainApp
import uniffi.rain_core.DueKind
import uniffi.rain_core.DuesRadar
import uniffi.rain_core.Due as Bill

/**
 * Bills, renewals and dues coming up, soonest first, from texts, mail and
 * payments that repeat. Ticking one paid stops its heads-ups. Nothing here
 * pays: the open button only opens the biller's own page.
 */
@Composable
fun BillsScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val scope = rememberCoroutineScope()
    var radar by remember { mutableStateOf<DuesRadar?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var bump by remember { mutableIntStateOf(0) }
    val now = minuteTick()

    LaunchedEffect(now, bump) {
        io { app.core.dues(AppTools(app)) }.onSuccess { radar = it; error = null }.onFailure { error = it.friendly() }
    }

    fun paid(bill: Bill, value: Boolean) {
        // Moves at once; the core then settles the heads-ups behind it.
        radar = radar?.let { r -> r.copy(items = r.items.map { if (it.key == bill.key) it.copy(paid = value) else it }) }
        scope.launch {
            io { app.core.setDuePaid(AppTools(app), bill.key, value) }.onFailure { error = it.friendly() }
            bump++
        }
    }

    PageList(top, bottom) {
        item { ErrorLine(error) }
        val r = radar
        if (r == null) {
            item { Note("Looking through your texts and mail…") }
            return@PageList
        }
        val open = r.items.filter { !it.paid }
        val done = r.items.filter { it.paid }
        val month = open.filter { it.daysLeft in 0L..30L }.mapNotNull { it.amount }.sum()

        item(key = "sum") {
            Card {
                Text("Coming up", color = Rain.muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                if (open.isEmpty()) {
                    Text("Nothing due", color = Rain.ink, fontSize = 30.sp, fontWeight = FontWeight(800))
                    Note("$name looks again each time you open this page.")
                } else {
                    Text(
                        if (month > 0) rupees(month) else "${open.size} to pay",
                        color = Rain.ink,
                        fontSize = 34.sp,
                        fontWeight = FontWeight(800),
                    )
                    val soon = open.count { it.daysLeft in 0L..3L }
                    val late = open.count { it.daysLeft < 0 }
                    Text(
                        listOfNotNull(
                            if (month > 0) "in the next 30 days" else null,
                            if (late > 0) "$late past the date" else null,
                            if (soon > 0) "$soon in the next 3 days" else null,
                        ).joinToString(" · ").ifEmpty { "Nothing in the next 3 days" },
                        color = Rain.ink2,
                        fontSize = 15.sp,
                    )
                }
                HorizontalLine()
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Heads-ups", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                        Text("3 days before and on the day", color = Rain.muted, fontSize = 14.sp)
                    }
                    Toggle(r.alerts, { on ->
                        radar = r.copy(alerts = on)
                        scope.launch { io { app.core.setDueAlerts(AppTools(app), on) }.onFailure { error = it.friendly() } }
                    }, "Heads-ups before a bill")
                }
            }
        }

        open.forEach { bill -> item(key = "o-${bill.key}") { BillRow(bill, onPaid = { paid(bill, it) }) } }

        if (done.isNotEmpty()) {
            item(key = "done-label") { GroupLabel("Paid") }
            done.forEach { bill -> item(key = "d-${bill.key}") { BillRow(bill, onPaid = { paid(bill, it) }) } }
        }

        if (r.note.isNotBlank()) item(key = "note") { Note(r.note) }
    }
}

@Composable
private fun HorizontalLine() = androidx.compose.material3.HorizontalDivider(color = Rain.line)

@Composable
private fun BillRow(bill: Bill, onPaid: (Boolean) -> Unit) {
    val context = LocalContext.current
    val tint = when {
        bill.paid -> Rain.faint
        bill.daysLeft < 0 -> Rain.danger
        else -> Rain.ink
    }
    Card {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            // The round tick: empty while it waits, filled once paid.
            Box(
                Modifier
                    .size(30.dp)
                    .press(role = Role.Checkbox, onClick = { onPaid(!bill.paid) })
                    .clip(CircleShape)
                    .background(if (bill.paid) Rain.ink else Rain.s2)
                    .semantics {
                        contentDescription = "Paid: ${bill.name}"
                        stateDescription = if (bill.paid) "Paid" else "Not paid"
                    },
                contentAlignment = Alignment.Center,
            ) {
                if (bill.paid) Icon(RainIcons.Check, null, tint = Rain.bg, modifier = Modifier.size(18.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    bill.name,
                    color = tint,
                    fontWeight = FontWeight.Bold,
                    fontSize = 17.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textDecoration = if (bill.paid) TextDecoration.LineThrough else null,
                )
                Text(bill.line, color = if (bill.daysLeft < 0 && !bill.paid) Rain.danger else Rain.ink2, fontSize = 15.sp)
                Text(
                    (listOf(kindWord(bill.kind)) + bill.sources).joinToString(" · ") + if (bill.guessed) " · guessed from past payments" else "",
                    color = Rain.muted,
                    fontSize = 13.sp,
                )
            }
            if (!bill.paid) {
                Text(
                    whenWord(bill.daysLeft),
                    color = if (bill.daysLeft <= 1) Rain.bg else Rain.ink,
                    fontWeight = FontWeight.Bold,
                    fontSize = 13.sp,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(50))
                        .background(if (bill.daysLeft <= 1) Rain.ink else Rain.s2)
                        .padding(horizontal = 10.dp, vertical = 6.dp),
                )
            }
        }
        bill.link?.takeIf { !bill.paid }?.let { link ->
            Pill(
                "Open",
                onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link))) } },
                kind = PillKind.Soft,
                height = 40.dp,
                padH = 18.dp,
            )
        }
    }
}

private fun kindWord(kind: DueKind) = when (kind) {
    DueKind.SUBSCRIPTION -> "Subscription"
    DueKind.BILL -> "Bill"
    DueKind.CARD -> "Card"
    DueKind.LOAN -> "Loan"
    DueKind.INSURANCE -> "Insurance"
    DueKind.RECHARGE -> "Recharge"
}

private fun whenWord(days: Long) = when {
    days < 0 -> "Late"
    days == 0L -> "Today"
    days == 1L -> "Tomorrow"
    else -> "$days days"
}
