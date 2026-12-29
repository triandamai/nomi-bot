package app.devtools.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** The icons in use, from Lucide. Copy the paths of a new one from lucide.dev. */
internal object Icons {
    val Activity = icon(
        "M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2",
    )
    val Alert = icon(circle(12f, 12f, 10f), "M12 8v4", "M12 16h.01")
    val Back = icon("m12 19-7-7 7-7", "M19 12H5")
    val Check = icon("M20 6 9 17l-5-5")
    val ChevronRight = icon("m9 18 6-6-6-6")
    val ChevronsUpDown = icon("m7 15 5 5 5-5", "m7 9 5-5 5 5")
    val Close = icon("M18 6 6 18", "m6 6 12 12")
    val Collapse = icon("m14 10 7-7", "M20 10h-6V4", "m3 21 7-7", "M4 14h6v6")
    val Copy = icon(rect(8f, 8f, 14f, 14f, 2f), "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2")
    val Database = icon("M3 5a9 3 0 1 0 18 0a9 3 0 1 0 -18 0", "M3 5v14a9 3 0 0 0 18 0V5", "M3 12a9 3 0 0 0 18 0")
    val DockLeft = icon(rect(3f, 3f, 18f, 18f, 2f), "M9 3v18")
    val DockRight = icon(rect(3f, 3f, 18f, 18f, 2f), "M15 3v18")
    val Edit = icon(
        "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z",
        "m15 5 4 4",
    )
    val Erase = icon(
        "m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21", "M22 21H7", "m5 11 9 9",
    )
    val Expand = icon("M15 3h6v6", "m21 3-7 7", "m3 21 7-7", "M9 21H3v-6")
    val Fetch = icon("M12 17V3", "m6 11 6 6 6-6", "M19 21H5")
    val Flask = icon(
        "M14 2v6a2 2 0 0 0 .245.96l5.51 10.08A2 2 0 0 1 18 22H6a2 2 0 0 1-1.755-2.96l5.51-10.08A2 2 0 0 0 10 8V2",
        "M6.453 15h11.094", "M8.5 2h7",
    )
    val Grip = icon(circle(9f, 12f, 1f), circle(9f, 5f, 1f), circle(9f, 19f, 1f), circle(15f, 12f, 1f), circle(15f, 5f, 1f), circle(15f, 19f, 1f))
    val Hide = icon(
        "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49",
        "M14.084 14.158a3 3 0 0 1-4.242-4.242",
        "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
        "m2 2 20 20",
    )
    val History = icon("M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8", "M3 3v5h5", "M12 7v5l4 2")
    val Live = icon(
        "M16.247 7.761a6 6 0 0 1 0 8.478", "M19.075 4.933a10 10 0 0 1 0 14.134",
        "M4.925 19.067a10 10 0 0 1 0-14.134", "M7.753 16.239a6 6 0 0 1 0-8.478", circle(12f, 12f, 2f),
    )
    val Loader = icon("M21 12a9 9 0 1 1-6.219-8.56")
    val More = icon(circle(12f, 12f, 1f), circle(19f, 12f, 1f), circle(5f, 12f, 1f))
    val Offline = icon(
        "M10.94 5.274A7 7 0 0 1 15.71 10h1.79a4.5 4.5 0 0 1 4.222 6.057",
        "M18.796 18.81A4.5 4.5 0 0 1 17.5 19H9A7 7 0 0 1 5.79 5.78", "m2 2 20 20",
    )
    val Pause = icon(rect(14f, 3f, 5f, 18f, 1f), rect(5f, 3f, 5f, 18f, 1f))
    val Play = icon("M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z")
    val Plus = icon("M5 12h14", "M12 5v14")
    val Resize = icon(circle(12f, 5f, 1f), circle(19f, 5f, 1f), circle(5f, 5f, 1f), circle(12f, 12f, 1f), circle(19f, 12f, 1f), circle(5f, 12f, 1f), circle(12f, 19f, 1f), circle(19f, 19f, 1f), circle(5f, 19f, 1f))
    val Search = icon(circle(11f, 11f, 8f), "m21 21-4.3-4.3")
    val Shrink = icon("M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4", rect(12f, 13f, 10f, 7f, 2f))
    val Terminal = icon("m4 17 6-6-6-6", "M12 19h8")
    val Trash = icon("M3 6h18", "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6", "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2", "M10 11v6", "M14 11v6")
    val Warning = icon("m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3", "M12 9v4", "M12 17h.01")

    private fun circle(x: Float, y: Float, r: Float) = "M${x - r} ${y}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0"

    private fun rect(x: Float, y: Float, w: Float, h: Float, r: Float) =
        "M${x + r} ${y}h${w - 2 * r}a$r $r 0 0 1 $r ${r}v${h - 2 * r}a$r $r 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a$r $r 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a$r $r 0 0 1 $r ${-r}z"

    private fun icon(vararg paths: String): ImageVector =
        ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
            .apply {
                paths.forEach {
                    addPath(
                        pathData = addPathNodes(it),
                        stroke = SolidColor(Color.Black),
                        strokeLineWidth = 1.75f,
                        strokeLineCap = StrokeCap.Round,
                        strokeLineJoin = StrokeJoin.Round,
                    )
                }
            }
            .build()
}
