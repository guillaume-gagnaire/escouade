package dev.escouade.mobile.plugin

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import org.json.JSONObject
import uniffi.escouade_mobile.MobileCar

/** A space of the car: its id, the name the list shows, and its car's client (CAR-2). */
class CarSpace(val id: String, val name: String, val car: MobileCar)

/**
 * The car mode of each space (ESC-80, `docs/CAR.md` § 7.4), off by default, turned on by the app for a space
 * (`setCarMode`), with the name it shows and the app's version (the core asks for its own): the app's preferences
 * `dev.escouade.car`, not a secret. Android Auto shows the spaces whose car mode is on alone, as the CarPlay scene
 * does (CAR-4); their way held by the car (`SpaceWays`), so that the car calls a space the app has not opened.
 */
object CarSpaces {
    private const val TAG = "EscouadeCar"

    private fun prefs(context: Context): SharedPreferences =
        context.applicationContext.getSharedPreferences("dev.escouade.car", Context.MODE_PRIVATE)

    fun set(context: Context, space: String, on: Boolean, name: String, version: String?) {
        val edit = prefs(context).edit().putBoolean("on:$space", on).putString("name:$space", name)
        if (!version.isNullOrEmpty()) edit.putString("version", version)
        edit.apply()
        if (!on) {
            SpaceWays.release(space, SpaceWays.Holder.CAR)
            synchronized(this) { built.remove(space) }
        }
    }

    fun isOn(context: Context, space: String): Boolean = prefs(context).getBoolean("on:$space", false)

    /** The spaces whose car mode is on, and their names. */
    fun on(context: Context): List<Pair<String, String>> = prefs(context).all.keys
        .filter { it.startsWith("on:") && prefs(context).getBoolean(it, false) }
        .map { it.removePrefix("on:") }
        .sorted()
        .map { it to (prefs(context).getString("name:$it", null) ?: "") }

    /** The app's version, as the page gave it, else the build's. */
    fun version(context: Context): String =
        prefs(context).getString("version", null)?.takeIf { it.isNotEmpty() } ?: BuildConfig.ESCOUADE_VERSION

    /** The car's clients built, by space: what a call takes. */
    private val built = HashMap<String, CarSpace>()

    /**
     * The spaces of the car: car mode on, paired (kept in the Keystore), their way held by the car. A space whose way
     * cannot start is left out. Blocks: off the main thread.
     */
    fun spaces(
        context: Context,
        kept: (String) -> JSONObject? = { SpaceWays.kept(context, it) },
        hold: (String, JSONObject) -> Way = { space, k -> SpaceWays.hold(space, k, SpaceWays.Holder.CAR) },
    ): List<CarSpace> {
        val version = version(context)
        val out = on(context).mapNotNull { (space, name) ->
            val k = kept(space) ?: return@mapNotNull null
            try {
                CarSpace(space, name, hold(space, k).car(version))
            } catch (e: Exception) {
                Log.w(TAG, "the way of a space: ${e.javaClass.simpleName}")
                null
            }
        }
        synchronized(this) {
            built.clear()
            out.forEach { built[it.id] = it }
        }
        return out
    }

    /** The car's client of `space`, as the list last built it. */
    fun car(space: String): MobileCar? = synchronized(this) { built[space]?.car }

    /** A car is connected: its ways are not let go. */
    @Volatile var inUse = false

    /** The car is gone: the ways it held are let go. */
    fun release() {
        if (inUse) return
        synchronized(this) { built.clear() }
        SpaceWays.releaseAll(SpaceWays.Holder.CAR)
    }
}
