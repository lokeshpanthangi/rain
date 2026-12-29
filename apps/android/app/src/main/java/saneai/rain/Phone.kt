package saneai.rain

import android.Manifest
import android.app.role.RoleManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import android.provider.CalendarContract
import android.provider.Telephony
import androidx.core.content.ContextCompat
import uniffi.rain_core.BriefKind
import uniffi.rain_core.PhoneItem
import uniffi.rain_core.TextMessage

/**
 * What the phone itself can share, each only when the person turned it on
 * and allowed it: text messages (read only) and the phone's calendar.
 * Nothing here leaves the phone on its own.
 */
object Phone {
    private fun granted(context: Context, permission: String): Boolean =
        ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

    /** This build can read texts at all (the saneai.in download can't). */
    val readsTexts: Boolean get() = BuildConfig.READS_TEXTS

    /**
     * Texts are read only in the full build, only while RAIN is the phone's
     * digital assistant app (what Google Play allows), and only with the
     * phone's permission.
     */
    fun textsAllowed(context: Context): Boolean =
        readsTexts && isDefaultAssistant(context) && granted(context, Manifest.permission.READ_SMS)

    /** RAIN is the app the phone opens for its assistant gesture. */
    fun isDefaultAssistant(context: Context): Boolean = runCatching {
        if (Build.VERSION.SDK_INT >= 29) {
            context.getSystemService(RoleManager::class.java)?.isRoleHeld(RoleManager.ROLE_ASSISTANT) == true
        } else {
            Settings.Secure.getString(context.contentResolver, "assistant").orEmpty()
                .startsWith(context.packageName + "/")
        }
    }.getOrDefault(false)

    /** The phone's own page for picking the digital assistant app. */
    fun openAssistantSettings(context: Context) {
        val tries = listOf(
            Intent(Settings.ACTION_VOICE_INPUT_SETTINGS),
            Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS),
            Intent(Settings.ACTION_SETTINGS),
        )
        for (intent in tries) {
            if (runCatching { context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess) return
        }
    }

    /**
     * Google Play lets the assistant app read texts only while it is the
     * assistant. Called each time RAIN comes to the front: when the role is
     * gone, texts stop, the permission is handed back (Android 13 and later
     * drop it once the app closes), and the Texts page says why.
     */
    fun checkAssistantRole(app: RainApp) {
        val now = isDefaultAssistant(app)
        val before = app.prefs.wasAssistant
        if (now != before) app.prefs.wasAssistant = now
        if (!readsTexts) return
        if (before && !now && app.prefs.readTexts.value) {
            app.prefs.setTextsStopped(true)
            if (Build.VERSION.SDK_INT >= 33 && granted(app, Manifest.permission.READ_SMS)) {
                runCatching { app.revokeSelfPermissionsOnKill(listOf(Manifest.permission.READ_SMS)) }
            }
        }
        if (now && app.prefs.textsStopped.value) app.prefs.setTextsStopped(false)
    }

    fun canReadTexts(app: RainApp): Boolean = app.prefs.readTexts.value && textsAllowed(app)

    /** The inbox's texts since [since] (unix seconds), newest first. */
    fun texts(context: Context, since: Long, limit: Int): List<TextMessage> {
        if (!textsAllowed(context) || limit <= 0) return emptyList()
        val out = ArrayList<TextMessage>()
        runCatching {
            context.contentResolver.query(
                Telephony.Sms.Inbox.CONTENT_URI,
                arrayOf(Telephony.Sms._ID, Telephony.Sms.ADDRESS, Telephony.Sms.BODY, Telephony.Sms.DATE),
                "${Telephony.Sms.DATE} >= ?",
                arrayOf((since * 1000).toString()),
                "${Telephony.Sms.DATE} DESC",
            )?.use { c ->
                while (c.moveToNext() && out.size < limit) {
                    val body = c.getString(2) ?: continue
                    out += TextMessage(
                        id = c.getLong(0).toString(),
                        from = c.getString(1).orEmpty(),
                        body = body,
                        at = c.getLong(3) / 1000,
                    )
                }
            }
        }
        return out
    }

    fun calendarAllowed(context: Context): Boolean = granted(context, Manifest.permission.READ_CALENDAR)

    fun readsCalendar(app: RainApp): Boolean = app.prefs.phoneCalendar.value && calendarAllowed(app)

    /** The phone calendar's events between two times (unix seconds), for the brief. */
    fun calendar(app: RainApp, from: Long, to: Long): List<PhoneItem> {
        if (!readsCalendar(app)) return emptyList()
        val out = ArrayList<PhoneItem>()
        runCatching {
            CalendarContract.Instances.query(
                app.contentResolver,
                arrayOf(
                    CalendarContract.Instances.EVENT_ID,
                    CalendarContract.Instances.TITLE,
                    CalendarContract.Instances.BEGIN,
                    CalendarContract.Instances.END,
                    CalendarContract.Instances.ALL_DAY,
                    CalendarContract.Instances.CALENDAR_DISPLAY_NAME,
                    CalendarContract.Instances.SELF_ATTENDEE_STATUS,
                ),
                from * 1000,
                to * 1000,
            )?.use { c ->
                while (c.moveToNext() && out.size < 60) {
                    // Events the person said no to aren't on their day.
                    if (c.getInt(6) == CalendarContract.Attendees.ATTENDEE_STATUS_DECLINED) continue
                    val title = c.getString(1)?.takeIf { it.isNotBlank() } ?: continue
                    val allDay = c.getInt(4) == 1
                    var begin = c.getLong(2) / 1000
                    var end = c.getLong(3) / 1000
                    if (allDay) {
                        // An all-day event is stored from UTC midnight to UTC
                        // midnight. Read it as its own date, so in India
                        // yesterday's birthday doesn't spill into this morning.
                        val date = java.time.Instant.ofEpochSecond(begin).atZone(java.time.ZoneOffset.UTC).toLocalDate()
                        val zone = java.time.ZoneId.systemDefault()
                        val localStart = date.atStartOfDay(zone).toEpochSecond()
                        if (localStart >= to || localStart + 86_400 <= from) continue
                        val days = maxOf(1L, (end - begin) / 86_400)
                        begin = localStart
                        end = date.plusDays(days).atStartOfDay(zone).toEpochSecond()
                    }
                    out += PhoneItem(
                        key = "cal:${c.getLong(0)}:$begin",
                        title = title,
                        startsAt = begin,
                        endsAt = end,
                        allDay = allDay,
                        kind = BriefKind.EVENT,
                        source = c.getString(5)?.takeIf { it.isNotBlank() } ?: "Calendar",
                        done = false,
                    )
                }
            }
        }
        return out
    }

    /** Today's phone calendar, from local midnight to the next. */
    fun today(app: RainApp): List<PhoneItem> = on(app, java.time.LocalDate.now())

    /** The phone calendar's items on one day. */
    fun on(app: RainApp, day: java.time.LocalDate): List<PhoneItem> {
        val zone = java.time.ZoneId.systemDefault()
        val start = day.atStartOfDay(zone).toEpochSecond()
        return calendar(app, start, start + 86_400)
    }
}
