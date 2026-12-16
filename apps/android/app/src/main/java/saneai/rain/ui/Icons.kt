package saneai.rain.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * RAIN's line icons, from the phone mock-up: one set on a 24 grid, round
 * caps, drawn here so the app needs no icon library. They take the colour
 * of the text beside them.
 */
object RainIcons {
    private fun circle(cx: Float, cy: Float, r: Float) =
        "M${cx - r} ${cy}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0"

    private fun rect(x: Float, y: Float, w: Float, h: Float, r: Float) =
        "M${x + r} ${y}h${w - 2 * r}a$r $r 0 0 1 $r ${r}v${h - 2 * r}a$r $r 0 0 1 ${-r} ${r}" +
            "h${-(w - 2 * r)}a$r $r 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a$r $r 0 0 1 $r ${-r}z"

    private fun icon(name: String, width: Float, vararg paths: String): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            paths.forEach { d ->
                addPath(
                    pathData = addPathNodes(d),
                    stroke = SolidColor(Color.Black),
                    strokeLineWidth = width,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }.build()

    val Back = icon("Back", 2f, "M15 6l-6 6 6 6")
    val Forward = icon("Forward", 2f, "M9 6l6 6-6 6")
    val Menu = icon("Menu", 2f, "M4 7h16M4 12h11M4 17h14")
    val Close = icon("Close", 2f, "M6 6l12 12M18 6L6 18")
    val Plus = icon("Plus", 2.2f, "M12 5v14M5 12h14")
    val Camera = icon("Camera", 1.9f, "M4 8.5a2 2 0 0 1 2-2h2.2l1.4-2h4.8l1.4 2H18a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z", circle(12f, 12.5f, 3.4f))
    val Photo = icon("Photo", 1.9f, rect(3.5f, 4.5f, 17f, 15f, 2.5f), "M3.8 16.5l4.7-4.6 4 4 2.5-2.4 5.2 5", circle(15.5f, 9f, 1.4f))
    val Clip = icon("Clip", 1.9f, "M19 11.5l-7.2 7.2a4.5 4.5 0 0 1-6.4-6.4l7.6-7.6a3 3 0 0 1 4.3 4.3l-7.4 7.4a1.5 1.5 0 0 1-2.2-2.2l6.8-6.8")
    val More = icon("More", 2.8f, "M6 12h.01M12 12h.01M18 12h.01")
    val Key = icon("Key", 1.9f, circle(8f, 15f, 4f), "M11 12l8-8M16 7l2 2M14 9l2 2")
    val Search = icon("Search", 2f, circle(11f, 11f, 6.5f), "M20 20l-4.2-4.2")
    val Space = icon("Space", 1.9f, "M12 4l8 4-8 4-8-4zM4 12l8 4 8-4M4 16l8 4 8-4")
    val Apps = icon(
        "Apps", 1.8f,
        rect(4f, 4f, 7f, 7f, 2f), rect(13f, 13f, 7f, 7f, 2f), rect(4f, 13f, 7f, 7f, 2f), circle(16.5f, 7.5f, 3.5f),
    )
    val Person = icon("Person", 1.9f, circle(12f, 9f, 3.5f), "M5.5 19.5c1.3-3 3.8-4.5 6.5-4.5s5.2 1.5 6.5 4.5")
    val Mic = icon("Mic", 1.9f, rect(9f, 3f, 6f, 11f, 3f), "M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21")
    val Up = icon("Up", 2.4f, "M12 19V5M6 11l6-6 6 6")
    val Wave = icon("Wave", 2.2f, "M6 10v4M9.5 7v10M13 9v6M16.5 6v12M20 10v4")
    val Chat = icon(
        "Chat", 1.9f,
        "M12 4c4.7 0 8.5 3.1 8.5 7s-3.8 7-8.5 7c-1 0-2-.1-2.9-.4L4.5 19.5l1.4-3.6C4.4 14.6 3.5 12.9 3.5 11c0-3.9 3.8-7 8.5-7z",
    )
    val Routines = icon("Routines", 1.9f, "M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4", "M12 8v4l2.5 1.5")
    val Skills = icon("Skills", 1.9f, "M13.5 3L6 13.5h5.5L10.5 21 18 10.5h-5.5z")
    val Memory = icon("Memory", 1.9f, "M12 3a6 6 0 0 0-6 6c0 2 1 3.5 2.5 4.5V17h7v-3.5C17 12.5 18 11 18 9a6 6 0 0 0-6-6zM9.5 20.5h5")
    val Sun = icon(
        "Sun", 1.8f, circle(12f, 12f, 3f),
        "M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1",
    )
    val Moon = icon("Moon", 1.8f, "M19.5 14.5A7.5 7.5 0 0 1 9.5 4.5a7.5 7.5 0 1 0 10 10z")
    val Phone = icon("Phone", 1.8f, rect(7f, 3f, 10f, 18f, 2f), "M11 18h2")
    val Check = icon("Check", 2.6f, "M5 12.5l4.5 4.5L19 7")
    val CheckCircle = icon("CheckCircle", 1.8f, circle(12f, 12f, 9f), "M8 12.5l2.8 2.8L16.5 9")
    val Stop = icon("Stop", 2.2f, rect(7f, 7f, 10f, 10f, 2f))
    val Speaker = icon("Speaker", 1.9f, "M4 9.5h3.5L12 6v12l-4.5-3.5H4z", "M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11")
    val Copy = icon("Copy", 1.9f, rect(8f, 8f, 12f, 12f, 2.5f), "M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2")
    val Trash = icon("Trash", 1.9f, "M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12")
    val Gauge = icon("Gauge", 1.9f, "M4.5 17a8.5 8.5 0 1 1 15 0", "M12 13l3-4")
    val Globe = icon("Globe", 1.8f, circle(12f, 12f, 8.5f), "M3.5 12h17M12 3.5c2.5 2.6 3.5 5.4 3.5 8.5s-1 5.9-3.5 8.5c-2.5-2.6-3.5-5.4-3.5-8.5s1-5.9 3.5-8.5z")
    val Tasks = icon("Tasks", 1.9f, "M4 6.5l1.8 1.8L9 5M4 12.5l1.8 1.8L9 11M4 18.5l1.8 1.8L9 17", "M12.5 7h7.5M12.5 13h7.5M12.5 19h7.5")
    val Texts = icon(
        "Texts", 1.9f,
        "M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8l-4.5 3.5V17H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", "M7.5 9.5h9M7.5 12.5h6",
    )
    val Calendar = icon("Calendar", 1.9f, rect(4f, 5.5f, 16f, 15f, 2.5f), "M4 10h16M8.5 3.5v4M15.5 3.5v4")
    val Mail = icon("Mail", 1.9f, rect(3.5f, 5.5f, 17f, 13f, 2.5f), "M4.5 7.5l7.5 5.5 7.5-5.5")
    val Refresh = icon("Refresh", 2f, "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4")
    val Bell = icon("Bell", 1.9f, "M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15zM10 20.5h4")
    val Rupee = icon("Rupee", 1.9f, "M7 5h10M7 9h10M7 5c5 0 6.5 2 6.5 4S11.5 13 7 13l7.5 6")
    val Train = icon("Train", 1.9f, rect(6f, 3.5f, 12f, 14f, 3f), "M6 11h12M9.5 14.5h.01M14.5 14.5h.01M8.5 20.5l1.5-3M15.5 20.5l-1.5-3")
    val Plane = icon("Plane", 1.8f, "M10.5 4.5c0-1 .7-1.5 1.5-1.5s1.5.5 1.5 1.5v5l7 4v2l-7-2v4l2 1.5v1.5l-3.5-1-3.5 1V20l2-1.5v-4l-7 2v-2l7-4z")
    val Bill = icon("Bill", 1.9f, "M6 3.5h12v17l-2-1.3-2 1.3-2-1.3-2 1.3-2-1.3-2 1.3z", "M9 8.5h6M9 12h6M9 15.5h3.5")
    val Pin = icon("Pin", 1.9f, circle(12f, 10f, 2.3f), "M12 21s-6.5-6.2-6.5-11a6.5 6.5 0 0 1 13 0c0 4.8-6.5 11-6.5 11z")
    val Lock = icon("Lock", 1.8f, rect(5f, 10.5f, 14f, 10f, 2.5f), "M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5")
}
