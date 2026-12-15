package saneai.rain.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.RainApp
import uniffi.rain_core.Trip
import uniffi.rain_core.TripMode
import uniffi.rain_core.TripsOverview
import uniffi.rain_core.flightKeySecretName

private val travelChoices = listOf(15, 30, 45, 60, 90, 120)

/**
 * Trains and flights from texts and mail: when to leave, seats, live
 * status where there is a source for it, and the booking itself. Reading
 * only; nothing here books, cancels or changes a ticket.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TripsScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val scope = rememberCoroutineScope()
    var overview by remember { mutableStateOf<TripsOverview?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var bump by remember { mutableIntStateOf(0) }
    var key by remember { mutableStateOf("") }
    val now = minuteTick()

    LaunchedEffect(now / 300, bump) {
        // Live status reads the network, so every five minutes is enough.
        io { app.core.trips(AppTools(app)) }.onSuccess { overview = it; error = null }.onFailure { error = it.friendly() }
    }

    PageList(top, bottom) {
        item { ErrorLine(error) }
        val o = overview
        if (o == null) {
            item { Note("Looking for tickets in your texts and mail…") }
            return@PageList
        }

        if (o.trips.isEmpty()) {
            item(key = "none") {
                Card {
                    Text("No trips coming up", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 19.sp)
                    Note("When a train or flight booking lands in your texts or mail, $name puts it here with when to leave.")
                }
            }
        }
        o.trips.forEach { trip ->
            item(key = trip.key) {
                TripCard(trip, now, onRemove = {
                    overview = o.copy(trips = o.trips.filter { it.key != trip.key })
                    scope.launch { io { app.core.removeTrip(AppTools(app), trip.key) }.onFailure { error = it.friendly() }; bump++ }
                })
            }
        }

        item(key = "travel") {
            Card {
                Text("Time to the station or airport", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    travelChoices.forEach { m ->
                        Chip(if (m < 60) "$m min" else if (m % 60 == 0) "${m / 60} h" else "${m / 60} h ${m % 60}", o.travelMinutes.toInt() == m) {
                            overview = o.copy(travelMinutes = m.toUInt())
                            scope.launch { io { app.core.setTravelMinutes(AppTools(app), m.toUInt()) }.onFailure { error = it.friendly() }; bump++ }
                        }
                    }
                }
                Note("$name reminds you when to leave, plus time to get through the gates.")
            }
        }

        if (o.trips.any { it.mode == TripMode.FLIGHT }) {
            item(key = "flight-key") {
                Card {
                    Text("Live flight status", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                    Note(
                        if (o.hasFlightKey) "Your AeroDataBox key is saved on this phone. Flights in the next day show live times and gates."
                        else "Optional. Add your own AeroDataBox key for live times and gates. Without it, $name shows the times as booked.",
                    )
                    OutlinedTextField(
                        value = key,
                        onValueChange = { key = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text(if (o.hasFlightKey) "Type a new key to replace it" else "AeroDataBox key") },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                        colors = fieldColors(),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (key.isNotBlank()) {
                            QuietButton("Save key", onClick = {
                                app.keys.put(flightKeySecretName(), key.trim())
                                key = ""
                                bump++
                            })
                        }
                        if (o.hasFlightKey) {
                            QuietButton("Remove key", danger = true, onClick = {
                                app.keys.put(flightKeySecretName(), null)
                                bump++
                            })
                        }
                    }
                }
            }
        }

        if (o.note.isNotBlank()) item(key = "note") { Note(o.note) }
    }
}

@Composable
private fun TripCard(trip: Trip, now: Long, onRemove: () -> Unit) {
    val context = LocalContext.current
    fun open(link: String) = runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link))) }
    var showTicket by remember(trip.key) { mutableStateOf(false) }

    Card {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(42.dp).clip(CircleShape).background(Rain.s2), contentAlignment = Alignment.Center) {
                Icon(if (trip.mode == TripMode.FLIGHT) RainIcons.Plane else RainIcons.Train, null, tint = Rain.ink, modifier = Modifier.size(22.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    listOf(trip.from, trip.to).filter { it.isNotBlank() }.joinToString(" to ").ifBlank { trip.title },
                    color = Rain.ink,
                    fontWeight = FontWeight.Bold,
                    fontSize = 17.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    listOf(if (trip.mode == TripMode.FLIGHT) "Flight" else "Train", trip.number).filter { it.isNotBlank() }.joinToString(" "),
                    color = Rain.muted,
                    fontSize = 14.sp,
                )
            }
        }

        trip.departsAt?.let { at ->
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                Fact("Leaves", dateTimeText(at))
                trip.arrivesAt?.let { Fact("Arrives", whenText(it)) }
            }
        }
        trip.leaveBy?.takeIf { it > now }?.let { Fact("Leave home by", dateTimeText(it), strong = true) }

        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (trip.live) Box(Modifier.size(8.dp).clip(CircleShape).background(Go))
            Text(trip.status, color = Rain.ink2, fontSize = 15.sp)
        }

        val details = listOfNotNull(
            trip.seats.takeIf { it.isNotBlank() }?.let { "Seats $it" },
            trip.`class`.takeIf { it.isNotBlank() },
            trip.gate.takeIf { it.isNotBlank() },
            trip.pnr.takeIf { it.isNotBlank() }?.let { "PNR $it" },
        )
        if (details.isNotEmpty()) Text(details.joinToString(" · "), color = Rain.ink, fontSize = 15.sp)
        Text("From ${trip.source}", color = Rain.muted, fontSize = 13.sp)

        if (showTicket && trip.ticket.isNotBlank()) {
            Text(
                trip.ticket,
                color = Rain.ink2,
                fontSize = 14.sp,
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Rain.s2).padding(14.dp),
            )
        }

        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (trip.checkLink.isNotBlank()) Pill("Check status", onClick = { open(trip.checkLink) }, kind = PillKind.Soft, height = 40.dp, padH = 16.dp)
            if (trip.ticket.isNotBlank()) {
                Pill(if (showTicket) "Hide ticket" else "Ticket", onClick = { showTicket = !showTicket }, kind = PillKind.Soft, height = 40.dp, padH = 16.dp)
            }
            trip.link?.let { link -> Pill("Open", onClick = { open(link) }, kind = PillKind.Soft, height = 40.dp, padH = 16.dp) }
            Pill("Remove", onClick = onRemove, kind = PillKind.Outline, height = 40.dp, padH = 16.dp)
        }
    }
}

@Composable
private fun Fact(label: String, value: String, strong: Boolean = false) {
    Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
        Text(label, color = Rain.muted, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        Text(value, color = Rain.ink, fontSize = if (strong) 18.sp else 16.sp, fontWeight = if (strong) FontWeight(800) else FontWeight.Normal)
    }
}
