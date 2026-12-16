package saneai.rain

import android.Manifest
import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import com.google.android.gms.location.Geofence
import com.google.android.gms.location.GeofencingEvent
import com.google.android.gms.location.GeofencingRequest
import com.google.android.gms.location.LocationServices
import com.google.android.gms.location.Priority
import com.google.android.gms.tasks.CancellationTokenSource
import com.google.android.gms.tasks.Tasks
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import uniffi.rain_core.GeoPoint
import kotlinx.coroutines.flow.MutableStateFlow

import uniffi.rain_core.RoutePlan

/**
 * Where the phone is, and the circles round places that open to-dos need.
 *
 * RAIN doesn't track the person. While it's open it asks for one fix when a
 * route needs it. With nudges near places on, Android itself watches up to
 * 90 small circles (Google Play services' low-power geofencing) and wakes
 * [FenceReceiver] when the phone enters one; RAIN isn't running in between.
 */
object Places {
    const val CHANNEL = "places"
    private const val FENCES = 11
    private const val SYNCED = "places.synced_at"

    /** The core's setting for nudges near places (places.rs PLACE_NUDGES). */
    private const val PLACE_NUDGES = "place.nudges"

    fun hasLocation(context: Context): Boolean =
        granted(context, Manifest.permission.ACCESS_FINE_LOCATION) ||
            granted(context, Manifest.permission.ACCESS_COARSE_LOCATION)

    /** "Allow all the time": needed for nudges with RAIN closed (Android 10 and later). */
    fun hasBackground(context: Context): Boolean =
        hasLocation(context) &&
            (Build.VERSION.SDK_INT < 29 || granted(context, Manifest.permission.ACCESS_BACKGROUND_LOCATION))

    private fun granted(context: Context, permission: String) =
        ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

    fun nudgesOn(app: RainApp): Boolean = runCatching { app.core.setting(PLACE_NUDGES) == "on" }.getOrDefault(false)

    fun setNudges(app: RainApp, on: Boolean) {
        runCatching { app.core.setSetting(PLACE_NUDGES, if (on) "on" else "off") }
        thread(name = "rain-fences") { syncFences(app, force = true) }
    }

    /** Where the phone is now. Waits up to about ten seconds; never on the main thread. */
    @SuppressLint("MissingPermission") // checked first
    fun here(context: Context, fresh: Boolean = true): GeoPoint? {
        if (!hasLocation(context)) return null
        val client = LocationServices.getFusedLocationProviderClient(context)
        return runCatching {
            val fix = if (fresh) {
                val cancel = CancellationTokenSource()
                try {
                    Tasks.await(client.getCurrentLocation(Priority.PRIORITY_BALANCED_POWER_ACCURACY, cancel.token), 10, TimeUnit.SECONDS)
                } finally {
                    cancel.cancel()
                }
            } else {
                null
            }
            val known = fix ?: Tasks.await(client.lastLocation, 5, TimeUnit.SECONDS)
            known?.let { GeoPoint(it.latitude, it.longitude) }
        }.getOrNull()
    }

    /**
     * Ask Android to watch the places open to-dos need, or stop watching.
     * Runs at most every three hours unless [force]; looks places up online
     * only when the saved ones are a week old or far away. Off the main thread.
     */
    @SuppressLint("MissingPermission") // checked first
    fun syncFences(app: RainApp, force: Boolean = false) {
        val client = LocationServices.getGeofencingClient(app)
        if (!nudgesOn(app) || !hasBackground(app)) {
            runCatching { client.removeGeofences(pending(app)) }
            return
        }
        val store = app.getSharedPreferences("places", Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        if (!force && now - store.getLong(SYNCED, 0L) < TimeUnit.HOURS.toMillis(3)) return
        val here = here(app, fresh = false) ?: here(app, fresh = true) ?: return
        val fences = runCatching { app.core.placeFences(here) }.getOrNull() ?: return
        runCatching {
            Tasks.await(client.removeGeofences(pending(app)), 10, TimeUnit.SECONDS)
            if (fences.isNotEmpty()) {
                val circles = fences.map {
                    Geofence.Builder()
                        .setRequestId(it.id)
                        .setCircularRegion(it.lat, it.lon, it.radiusM.toFloat())
                        .setExpirationDuration(Geofence.NEVER_EXPIRE)
                        .setTransitionTypes(Geofence.GEOFENCE_TRANSITION_ENTER)
                        // Android may tell RAIN up to two minutes late, which saves battery.
                        .setNotificationResponsiveness(120_000)
                        .build()
                }
                val request = GeofencingRequest.Builder().setInitialTrigger(0).addGeofences(circles).build()
                Tasks.await(client.addGeofences(request, pending(app)), 10, TimeUnit.SECONDS)
            }
            store.edit().putLong(SYNCED, now).apply()
        }
    }

    /** Geofencing fills in the intent, so it has to be mutable. */
    private fun pending(context: Context): PendingIntent = PendingIntent.getBroadcast(
        context, FENCES,
        Intent(context, FenceReceiver::class.java),
        PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0),
    )
}

/** The phone entered a circle: a note, when the core says one is due. */
class FenceReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val event = GeofencingEvent.fromIntent(intent) ?: return
        if (event.hasError() || event.geofenceTransition != Geofence.GEOFENCE_TRANSITION_ENTER) return
        val ids = event.triggeringGeofences?.map { it.requestId }.orEmpty()
        if (ids.isEmpty()) return
        val app = context.applicationContext as RainApp
        val done = goAsync()
        thread(name = "rain-fence") {
            try {
                val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
                for (id in ids) {
                    val text = runCatching { app.core.fenceEntered(id) }.getOrNull() ?: continue
                    RoutineRunner.notify(app, Places.CHANNEL, name, name, text, id.hashCode(), "tasks")
                }
            } finally {
                done.finish()
            }
        }
    }
}

/** The route on the map. The core keeps it; this is what the screen shows. */
object Maps {
    val showing = MutableStateFlow(false)
    val plan = MutableStateFlow<RoutePlan?>(null)

    /**
     * What the map page says it did: "" while it starts, "drawn N" once it
     * painted N streets, buildings or places, "empty" when it painted none,
     * or "error: …". The screen tests wait for "drawn".
     */
    val drawn = MutableStateFlow("")

    /** Probe only: which way the map view is built. */
    @Volatile var probe = 0
    @Volatile var web: java.lang.ref.WeakReference<android.webkit.WebView>? = null

    /** Reads the saved route. Off the main thread. */
    fun load(app: RainApp) {
        plan.value = runCatching { app.core.route() }.getOrNull()
    }

    fun open(app: RainApp) {
        thread(name = "rain-map") {
            load(app)
            if (plan.value != null) showing.value = true
        }
    }

    /** Takes one stop off; the core finds the roads again. Off the main thread. */
    fun drop(app: RainApp, index: Int) {
        val left = runCatching { app.core.dropRouteStop(index.toUInt()) }.getOrElse { return }
        plan.value = left
        if (left == null) showing.value = false
    }

    fun clear(app: RainApp) {
        runCatching { app.core.clearRoute() }
        plan.value = null
        showing.value = false
    }

    /** The route as the map page reads it. */
    fun json(plan: RoutePlan?): String {
        if (plan == null) return "null"
        fun point(lat: Double, lon: Double) = org.json.JSONObject().put("lat", lat).put("lon", lon)
        val stops = org.json.JSONArray()
        plan.stops.forEach {
            stops.put(
                org.json.JSONObject().put("name", it.name).put("what", it.what).put("lat", it.lat).put("lon", it.lon)
                    .put("taskTitle", it.taskTitle ?: ""),
            )
        }
        val line = org.json.JSONArray()
        plan.line.forEach { line.put(point(it.lat, it.lon)) }
        return org.json.JSONObject()
            .put("start", point(plan.start.lat, plan.start.lon))
            .put("end", plan.end?.let { point(it.lat, it.lon) } ?: org.json.JSONObject.NULL)
            .put("endName", plan.endName)
            .put("stops", stops)
            .put("line", line)
            .put("onRoads", plan.onRoads)
            .toString()
    }

    /**
     * Google Maps directions through the stops, in RAIN's order. Google gets
     * only the coordinates, never what the to-dos say.
     */
    fun directions(plan: RoutePlan): android.net.Uri {
        val points = plan.stops.map { "${it.lat},${it.lon}" } + listOfNotNull(plan.end?.let { "${it.lat},${it.lon}" })
        val mode = when (plan.mode) {
            "bike" -> "bicycling"
            "foot" -> "walking"
            else -> "driving"
        }
        return android.net.Uri.parse("https://www.google.com/maps/dir/").buildUpon()
            .appendQueryParameter("api", "1")
            .appendQueryParameter("origin", "${plan.start.lat},${plan.start.lon}")
            .appendQueryParameter("destination", points.last())
            .apply { if (points.size > 1) appendQueryParameter("waypoints", points.dropLast(1).joinToString("|")) }
            .appendQueryParameter("travelmode", mode)
            .build()
    }
}
