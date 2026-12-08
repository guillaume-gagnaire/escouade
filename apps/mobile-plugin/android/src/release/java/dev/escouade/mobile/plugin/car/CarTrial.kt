package dev.escouade.mobile.plugin.car

import android.content.Context

/** The trial call of the Desktop Head Unit belongs to the debug build alone (src/debug): a release has none. */
object CarTrial {
    const val ENABLED = false

    fun audio(context: Context): CallAudio? = null
}
