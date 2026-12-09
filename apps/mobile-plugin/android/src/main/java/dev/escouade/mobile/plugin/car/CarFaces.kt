package dev.escouade.mobile.plugin.car

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Shader
import android.graphics.Typeface
import kotlin.math.atan2
import kotlin.math.cbrt
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import uniffi.escouade_mobile.CarAgentState

/** Who a face is (`design/car-2-4`, direction B): the Overseer's orb, a squad lead's tile, an agent's ticket. */
enum class Role { OVERSEER, CHEF, AGENT }

/**
 * The face of a line of the car's list, drawn by the app (Android Auto lets the app give its rows and grid items a
 * bitmap; `docs/CAR.md` § 5.3): its role, its state, its project's colour, and what it says (a squad lead's tile letters,
 * an agent's ticket number).
 */
data class Face(val role: Role, val state: CarAgentState, val color: Oklch, val label: String)

/** A colour in OKLCH, as the app's project colours are kept (`src/lib/theme.ts`). */
data class Oklch(val l: Double, val c: Double, val h: Double) {
    /** The same hue at another lightness and chroma. */
    fun with(l: Double, c: Double) = Oklch(l, c, h)

    /** As an opaque sRGB colour. */
    fun argb(): Int {
        val hr = Math.toRadians(h)
        val a = c * cos(hr)
        val b = c * sin(hr)
        val l_ = (l + 0.3963377774 * a + 0.2158037573 * b).pow(3)
        val m_ = (l - 0.1055613458 * a - 0.0638541728 * b).pow(3)
        val s_ = (l - 0.0894841775 * a - 1.2914855480 * b).pow(3)
        val r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_
        val g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_
        val bl = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_
        return rgb(gamma(r), gamma(g), gamma(bl))
    }

    companion object {
        /** The app's first project colour, for a colour it cannot read. */
        val DEFAULT = Oklch(0.72, 0.12, 48.0)

        private fun gamma(x: Double): Int {
            val v = x.coerceIn(0.0, 1.0)
            val s = if (v <= 0.0031308) 12.92 * v else 1.055 * v.pow(1 / 2.4) - 0.055
            return (s * 255).toInt().coerceIn(0, 255)
        }

        private fun linear(c: Int): Double {
            val v = c / 255.0
            return if (v <= 0.04045) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        }

        /** From an opaque sRGB colour. */
        fun of(argb: Int): Oklch {
            val r = linear((argb shr 16) and 0xFF)
            val g = linear((argb shr 8) and 0xFF)
            val b = linear(argb and 0xFF)
            val l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
            val m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
            val s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
            val ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
            val aa = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
            val bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
            val h = Math.toDegrees(atan2(bb, aa)).let { if (it < 0) it + 360 else it }
            return Oklch(ll, sqrt(aa * aa + bb * bb), h)
        }

        /** A project's colour as the app keeps it: `oklch(0.72 0.12 48)` (lightness as a number or a percentage) or `#rrggbb`. */
        fun parse(css: String?): Oklch {
            val s = css?.trim()?.lowercase() ?: return DEFAULT
            if (s.startsWith("#") && (s.length == 7 || s.length == 4)) {
                val hex = if (s.length == 4) s.drop(1).map { "$it$it" }.joinToString("") else s.drop(1)
                return hex.toLongOrNull(16)?.let { of((0xFF000000 or it).toInt()) } ?: DEFAULT
            }
            val inner = Regex("""^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)""").find(s) ?: return DEFAULT
            val (l, pct, c, h) = inner.destructured
            val lightness = l.toDoubleOrNull()?.let { if (pct == "%") it / 100 else it } ?: return DEFAULT
            return Oklch(lightness.coerceIn(0.0, 1.0), c.toDoubleOrNull() ?: return DEFAULT, h.toDoubleOrNull() ?: return DEFAULT)
        }
    }
}

/**
 * The faces of direction B, drawn as Android Auto's rows, grid items and the call take them: always on the car's dark
 * ground (Android Auto keeps a black background by day as by night). The colours are those of `DESIGN.md`: the teal of
 * the logo, `--wait` and `--run`.
 */
object CarFaces {
    val TEAL = rgb(0x35, 0xC1, 0xBD)
    val INK = rgb(0x08, 0x09, 0x0A)
    private val DISC = rgb(0x17, 0x18, 0x1C)
    val WAIT = Oklch(0.84, 0.14, 82.0).argb()
    val RUN = Oklch(0.79, 0.15, 155.0).argb()

    /** The colour of a state: amber for « t'attend », green for « travaille », none at rest. */
    fun stateColor(state: CarAgentState): Int? = when (state) {
        CarAgentState.WAITING -> WAIT
        CarAgentState.WORKING -> RUN
        CarAgentState.READY -> null
    }

    /**
     * The face, `size` pixels square. `badge`: the state's dot drawn at its bottom right (rows); a grid gives it by
     * Android Auto's `Badge` instead, and the call shows none. At rest, the face is paler.
     */
    fun draw(face: Face, size: Int, badge: Boolean): Bitmap {
        val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val s = size.toFloat()
        val c = s / 2
        val r = c - 1
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        val dim = face.state == CarAgentState.READY
        if (dim) canvas.saveLayerAlpha(0f, 0f, s, s, 158)
        when (face.role) {
            Role.OVERSEER -> {
                paint.shader = RadialGradient(
                    s * 0.38f, s * 0.32f, s * 0.75f,
                    intArrayOf(rgb(0xE8, 0xFF, 0xFD), rgb(0x8F, 0xE7, 0xE2), TEAL, rgb(0x0D, 0x5F, 0x5C)),
                    floatArrayOf(0f, 0.18f, 0.55f, 1f),
                    Shader.TileMode.CLAMP,
                )
                canvas.drawCircle(c, c, r, paint)
                paint.shader = null
                spark(canvas, c, c, s / 120f)
            }
            Role.CHEF -> {
                paint.color = face.color.with(0.76, 0.12).argb()
                canvas.drawCircle(c, c, r, paint)
                // The squad lead: its project's tile, with Escouade's chevron.
                val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    color = INK
                    style = Paint.Style.STROKE
                    strokeWidth = s * 0.055f
                    strokeCap = Paint.Cap.ROUND
                    strokeJoin = Paint.Join.ROUND
                }
                val label = face.label.take(2)
                val shift = if (label.length > 1) s * 0.04f else 0f
                val chevron = Path().apply {
                    moveTo(c - s * 0.27f - shift, c - s * 0.13f)
                    lineTo(c - s * 0.15f - shift, c)
                    lineTo(c - s * 0.27f - shift, c + s * 0.13f)
                }
                canvas.drawPath(chevron, stroke)
                val wide = label.length > 1
                text(canvas, label, c + s * (if (wide) 0.11f else 0.08f), c, fit(label, s * (if (wide) 0.32f else 0.4f), s * 0.42f), INK, Typeface.DEFAULT_BOLD)
            }
            Role.AGENT -> {
                paint.color = DISC
                canvas.drawCircle(c, c, r, paint)
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = s * 0.045f
                paint.color = face.color.with(0.74, 0.13).argb()
                canvas.drawCircle(c, c, r - s * 0.03f, paint)
                paint.style = Paint.Style.FILL
                val label = face.label.take(4)
                val mono = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
                text(canvas, label, c, c, fit(label, s * 0.36f, s * 0.62f), face.color.with(0.82, 0.12).argb(), mono)
            }
        }
        if (dim) canvas.restore()
        val dot = stateColor(face.state)
        if (badge && dot != null) {
            val br = s * 0.15f
            val bx = s - br - s * 0.01f
            canvas.drawCircle(bx, bx, br + s * 0.03f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK })
            canvas.drawCircle(bx, bx, br, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = dot })
            if (face.state == CarAgentState.WAITING) {
                // « t'attend »: an exclamation mark, so that the amber is not the only sign.
                val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = INK }
                canvas.drawRoundRect(bx - br * 0.12f, bx - br * 0.55f, bx + br * 0.12f, bx + br * 0.13f, br * 0.12f, br * 0.12f, ink)
                canvas.drawCircle(bx, bx + br * 0.43f, br * 0.14f, ink)
            }
        }
        return bmp
    }

    /** The spark of the logo (`public/logo.svg`): eight rounded rays, at `scale` (1 = 120 px). */
    private fun spark(canvas: Canvas, x: Float, y: Float, scale: Float) {
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = INK
            alpha = 224
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
        }
        p.strokeWidth = 7f * scale
        canvas.drawLine(x, y - 17 * scale, x, y + 17 * scale, p)
        canvas.drawLine(x - 17 * scale, y, x + 17 * scale, y, p)
        p.strokeWidth = 5.6f * scale
        canvas.drawLine(x - 10 * scale, y - 10 * scale, x + 10 * scale, y + 10 * scale, p)
        canvas.drawLine(x - 10 * scale, y + 10 * scale, x + 10 * scale, y - 10 * scale, p)
    }

    /** A text size for `label`: `max`, smaller when its width passes `width`. */
    private fun fit(label: String, max: Float, width: Float): Float {
        val p = Paint().apply { textSize = max; typeface = Typeface.DEFAULT_BOLD }
        val w = p.measureText(label)
        return if (w > width && w > 0) max * width / w else max
    }

    private fun text(canvas: Canvas, label: String, x: Float, y: Float, size: Float, color: Int, face: Typeface) {
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = color
            textSize = size
            typeface = face
            textAlign = Paint.Align.CENTER
        }
        val m = p.fontMetrics
        canvas.drawText(label, x, y - (m.ascent + m.descent) / 2, p)
    }

    /**
     * What an agent's face says: the number of its ticket (`ESC-835` → `835`), else the initials of its name (the first
     * letters of its first two words, as the app's tiles).
     */
    fun agentLabel(ticket: String?, name: String): String {
        ticket?.substringAfterLast('-')?.takeIf { it.isNotEmpty() && it.all(Char::isDigit) }?.let { return it }
        return initials(name)
    }

    /** The initials of a name, as `src/lib/project-rail.ts` makes them. */
    fun initials(name: String): String {
        val words = name.split('-', '_', ' ', '.').filter { it.isNotEmpty() }
        if (words.size > 1) return (words[0].take(1) + words[1].take(1)).uppercase()
        val w = words.firstOrNull() ?: name
        return w.take(1).uppercase() + w.drop(1).take(1)
    }
}

/** An opaque colour from its three channels, 0 to 255 (`Color.rgb` without Android, for the JVM's tests). */
internal fun rgb(r: Int, g: Int, b: Int): Int =
    (0xFF shl 24) or ((r and 0xFF) shl 16) or ((g and 0xFF) shl 8) or (b and 0xFF)
