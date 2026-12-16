package saneai.rain.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import saneai.rain.AppTools

/**
 * A connection wants to change something, and RAIN stops for the person's
 * yes. The green pill and the green Allow are the only green on screen, so
 * green always means "this waits for you". Saying no is the safe answer, so
 * it is a plain button, never red.
 */
@Composable
fun AskFirstDialog() {
    val asking by AppTools.asking.collectAsState()
    asking?.let { ask ->
        Dialog(onDismissRequest = { ask.refuse() }) {
            if (ask.request.connection == "Order") {
                OrderCard(ask.request.action, ask.request.details, { ask.allow() }, { ask.refuse() })
                return@Dialog
            }
            Surface(color = Rain.s1, shape = RoundedCornerShape(30.dp)) {
                Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    WaitsForYou()
                    Text(ask.request.connection, color = Rain.muted, fontSize = 15.sp)
                    Text(actionTitle(ask.request.action), color = Rain.ink, fontWeight = Heavy, fontSize = 24.sp)
                    // What will be sent, as the connection will receive it.
                    Text(
                        ask.request.details,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        color = Rain.ink2,
                        maxLines = 10,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(Rain.field, RoundedCornerShape(18.dp))
                            .padding(14.dp),
                    )
                    // Stacked, full width: both labels fit at any text size,
                    // and the yes sits where the thumb lands first.
                    Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Pill("Allow", { ask.allow() }, Modifier.fillMaxWidth(), PillKind.Go)
                        Pill("Don't allow", { ask.refuse() }, Modifier.fillMaxWidth(), PillKind.Outline)
                    }
                }
            }
        }
    }
}

/** "create_issue" reads as "Create issue". */
private fun actionTitle(action: String): String =
    action.replace('_', ' ').replace('-', ' ').trim().replaceFirstChar { it.uppercase() }

/**
 * One card before an order is placed: the item, the seller, how they pay and the total,
 * read from the page and checked against it. Only a tap on Pay places it.
 */
@Composable
private fun OrderCard(action: String, details: String, pay: () -> Unit, notNow: () -> Unit) {
    val lines = details.lines().filter { it.isNotBlank() }
    val item = lines.firstOrNull().orEmpty()
    val seller = lines.firstOrNull { it.startsWith("Sold by") || it == "Seller not shown" }
    val total = lines.firstOrNull { it.startsWith("Total ") }?.removePrefix("Total ")
    val site = lines.firstOrNull { it.startsWith("On ") }
    val method = lines.firstOrNull { it.startsWith("Pay with ") }
    Surface(color = Rain.s1, shape = RoundedCornerShape(30.dp)) {
        Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            WaitsForYou()
            Text("Your order" + (site?.let { " · " + it.removePrefix("On ") } ?: ""), color = Rain.muted, fontSize = 15.sp)
            Column(
                Modifier
                    .fillMaxWidth()
                    .background(Rain.field, RoundedCornerShape(18.dp))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(item, color = Rain.ink, fontSize = 17.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
                seller?.let { Text(it, color = Rain.muted, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                method?.let { Text(it, color = Rain.muted, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                total?.let { Text(it, color = Rain.ink, fontWeight = Heavy, fontSize = 28.sp) }
            }
            Text("RAIN places the order only after you tap Pay.", color = Rain.ink2, fontSize = 14.sp)
            Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Pill(action, pay, Modifier.fillMaxWidth(), PillKind.Go)
                Pill("Not now", notNow, Modifier.fillMaxWidth(), PillKind.Outline)
            }
        }
    }
}
