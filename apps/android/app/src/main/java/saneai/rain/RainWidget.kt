package saneai.rain

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.RemoteViews
import uniffi.rain_core.BriefItem
import uniffi.rain_core.DayBrief
import kotlin.concurrent.thread

/**
 * The home screen widget: how many things are left today, the list itself with a tick on
 * each, and a pill that opens a new chat. Ticks write straight to the core, the same as the
 * Today page. Everything is read on the phone, nothing leaves it.
 */
class RainWidget : AppWidgetProvider() {

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val pending = goAsync()
        thread(name = "rain-widget") {
            try { draw(context, manager, ids) } finally { pending.finish() }
        }
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) {
        onUpdate(context, manager, intArrayOf(id))
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != TICK) return super.onReceive(context, intent)
        val day = intent.getStringExtra(DAY) ?: return
        val key = intent.getStringExtra(KEY) ?: return
        // Only the widget's own taps: other apps can't tick the brief.
        if (intent.getStringExtra(PASS) != pass(context)) return
        val done = intent.getBooleanExtra(DONE, true)
        val pending = goAsync()
        thread(name = "rain-widget-tick") {
            try {
                val app = context.applicationContext as RainApp
                runCatching { app.core.setBriefItemDone(day, key, done) }
                Briefs.stale.value = true
                val manager = AppWidgetManager.getInstance(context)
                draw(context, manager, ids(context, manager))
            } finally { pending.finish() }
        }
    }

    companion object {
        private const val TICK = "saneai.rain.widget.TICK"
        private const val DAY = "day"
        private const val KEY = "key"
        private const val DONE = "done"
        private const val PASS = "pass"

        /** A random word kept on this phone and put on the widget's own taps. */
        private fun pass(context: Context): String {
            val prefs = context.getSharedPreferences("rain.widget", Context.MODE_PRIVATE)
            prefs.getString(PASS, null)?.let { return it }
            val made = java.util.UUID.randomUUID().toString()
            prefs.edit().putString(PASS, made).apply()
            return made
        }

        /** Draw every placed widget again, after the brief or a task changed in the app. */
        fun refresh(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = ids(context, manager)
            if (ids.isEmpty()) return
            thread(name = "rain-widget-refresh") { runCatching { draw(context, manager, ids) } }
        }

        private fun ids(context: Context, manager: AppWidgetManager): IntArray =
            manager.getAppWidgetIds(ComponentName(context, RainWidget::class.java))

        private fun draw(context: Context, manager: AppWidgetManager, ids: IntArray) {
            val app = context.applicationContext as RainApp
            val brief: DayBrief? = runCatching { app.core.dayBrief(Phone.today(app)) }.getOrNull()
            val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN").ifBlank { "RAIN" }
            for (id in ids) {
                val height = manager.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 180)
                manager.updateAppWidget(id, views(context, brief, name, height))
            }
        }

        private fun views(context: Context, brief: DayBrief?, name: String, heightDp: Int): RemoteViews {
            val v = RemoteViews(context.packageName, R.layout.widget_rain)
            val open = brief?.items.orEmpty().filter { !it.done }
            // Head 40, Ask 40, padding 30, gaps 12; each row 38.
            val room = ((heightDp - 122) / 38).coerceIn(0, 6)

            v.setOnClickPendingIntent(R.id.widget_head, RoutineRunner.openApp(context, "brief", 7_001))
            v.setOnClickPendingIntent(R.id.widget_ask, RoutineRunner.openApp(context, "ask", 7_002))
            v.setTextViewText(R.id.widget_ask, "Ask $name")
            v.setContentDescription(R.id.widget_ask, "Ask $name, opens a new chat")
            v.removeAllViews(R.id.widget_rows)

            when {
                brief == null -> {
                    v.setTextViewText(R.id.widget_count, "")
                    v.setTextViewText(R.id.widget_label, "Open RAIN to see today")
                }
                open.isEmpty() -> {
                    v.setTextViewText(R.id.widget_count, "0")
                    v.setTextViewText(R.id.widget_label, "left today, all done")
                }
                else -> {
                    v.setTextViewText(R.id.widget_count, open.size.toString())
                    v.setTextViewText(R.id.widget_label, if (open.size == 1) "thing to do today" else "things to do today")
                    // With no room for rows, the next one goes in the label.
                    if (room == 0) v.setTextViewText(R.id.widget_label, "Next: " + open.first().title)
                    open.take(room).forEach { v.addView(R.id.widget_rows, row(context, brief.day, it)) }
                }
            }
            return v
        }

        private fun row(context: Context, day: String, item: BriefItem): RemoteViews {
            val r = RemoteViews(context.packageName, R.layout.widget_row)
            r.setTextViewText(R.id.row_title, item.title)
            r.setImageViewResource(R.id.row_tick, if (item.done) R.drawable.widget_tick_done else R.drawable.widget_tick_open)
            r.setContentDescription(R.id.row_tick, (if (item.done) "Done, " else "Not done, ") + item.title)
            val tick = Intent(context, RainWidget::class.java)
                .setAction(TICK)
                .putExtra(DAY, day)
                .putExtra(KEY, item.key)
                .putExtra(DONE, !item.done)
                .putExtra(PASS, pass(context))
            val request = (day + item.key).hashCode()
            r.setOnClickPendingIntent(
                R.id.row_tick,
                PendingIntent.getBroadcast(context, request, tick, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT),
            )
            r.setOnClickPendingIntent(R.id.row_title, RoutineRunner.openApp(context, "brief", 7_003))
            return r
        }
    }
}
