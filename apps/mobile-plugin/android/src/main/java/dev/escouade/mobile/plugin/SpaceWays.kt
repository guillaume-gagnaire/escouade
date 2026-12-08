package dev.escouade.mobile.plugin

import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject
import uniffi.escouade_mobile.MobileCar
import uniffi.escouade_mobile.MobileDirect
import uniffi.escouade_mobile.MobileTunnel
import uniffi.escouade_mobile.MobileTunnelConfig
import uniffi.escouade_mobile.MobileTunnelState
import uniffi.escouade_mobile.MobileTunnelStatus

/** A space's way: its tunnel, or a proxy to its address. */
open class Way(private val tunnel: MobileTunnel?, private val direct: MobileDirect?) {
    open fun status(): MobileTunnelStatus = tunnel?.status() ?: direct!!.status()

    /** The car's client of the space (CAR-2), for Android Auto (CAR-5). */
    open fun car(version: String): MobileCar = tunnel?.car(version) ?: direct!!.car(version)

    open fun stop() {
        tunnel?.let { it.stop(); it.destroy() }
        direct?.let { it.stop(); it.destroy() }
    }

    companion object {
        /** Starts the way of what a space keeps (its tunnel's keys, or its address). Blocks: off the main thread. */
        fun start(kept: JSONObject): Way {
            val token = kept.optString("token").takeIf { it.isNotEmpty() }
            return if (kept.optString("kind") == "direct") {
                Way(null, MobileDirect.start(kept.optString("api"), token))
            } else {
                Way(
                    MobileTunnel.start(
                        MobileTunnelConfig(
                            privateKey = kept.optString("privateKey"),
                            peerPublicKey = kept.optString("peerPublicKey"),
                            presharedKey = null,
                            endpoint = kept.optString("endpoint"),
                            address = kept.optString("address"),
                            api = kept.optString("api"),
                            keepaliveSecs = null,
                            deviceToken = token,
                        ),
                    ),
                    null,
                )
            }
        }
    }
}

/**
 * The ways to the spaces, shared by the app (its WebView, through the plugin) and Android Auto (CAR-5), as `SpaceWays`
 * on iOS: one way per space (one WireGuard key, one tunnel: two would fight over the core's session), kept while one of
 * them holds it. The car's screen can thus call a space the app has not opened. And each space's keys and token in the
 * Keystore (SR1-15, ESC-570): an AES key of the AndroidKeyStore, never exported, seals what the space keeps in the
 * app's private preferences (the app is never backed up).
 */
object SpaceWays {
    enum class Holder { APP, CAR }

    private val ways = HashMap<String, Way>()
    private val holders = HashMap<String, MutableSet<Holder>>()
    private val lock = Any()

    // ---------- the Keystore ----------

    private const val ALIAS = "escouade-spaces"

    private fun prefs(context: Context): SharedPreferences =
        context.applicationContext.getSharedPreferences("escouade-spaces", Context.MODE_PRIVATE)

    private fun aesKey(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    fun keep(context: Context, space: String, kept: JSONObject) {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, aesKey())
        val sealed = cipher.iv + cipher.doFinal(kept.toString().toByteArray(Charsets.UTF_8))
        prefs(context).edit().putString(space, Base64.encodeToString(sealed, Base64.NO_WRAP)).apply()
    }

    fun kept(context: Context, space: String): JSONObject? {
        val text = prefs(context).getString(space, null) ?: return null
        return try {
            val sealed = Base64.decode(text, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, aesKey(), GCMParameterSpec(128, sealed, 0, 12))
            JSONObject(String(cipher.doFinal(sealed, 12, sealed.size - 12), Charsets.UTF_8))
        } catch (e: Exception) {
            null
        }
    }

    fun forget(context: Context, space: String) {
        prefs(context).edit().remove(space).apply()
    }

    // ---------- the ways ----------

    /**
     * The way of `space` held by `holder`, with what is kept of it. The app starts it again (its `startTunnel` comes
     * when it is stopped or failed); the car takes the one that runs, if any. Blocks: off the main thread.
     */
    fun hold(space: String, kept: JSONObject, holder: Holder, start: (JSONObject) -> Way = Way::start): Way =
        synchronized(lock) {
            ways[space]?.let { way ->
                val state = way.status().state
                val running = state == MobileTunnelState.UP || state == MobileTunnelState.CONNECTING
                val others = holders[space].orEmpty() - holder
                if (running && (holder == Holder.CAR || others.isNotEmpty())) {
                    holders.getOrPut(space) { mutableSetOf() }.add(holder)
                    return way
                }
                way.stop()
                ways.remove(space)
            }
            val way = start(kept)
            ways[space] = way
            holders.getOrPut(space) { mutableSetOf() }.add(holder)
            way
        }

    /** `holder` lets the way go; it stops once nobody holds it. */
    fun release(space: String, holder: Holder) {
        synchronized(lock) {
            holders[space]?.remove(holder)
            if (holders[space].isNullOrEmpty()) {
                holders.remove(space)
                ways.remove(space)?.stop()
            }
        }
    }

    /** Everything `holder` holds let go. */
    fun releaseAll(holder: Holder) {
        val held = synchronized(lock) { holders.filterValues { holder in it }.keys.toList() }
        held.forEach { release(it, holder) }
    }

    /** The way of `space` stopped whoever holds it (a pairing changes its keys, the space is forgotten). */
    fun drop(space: String) {
        synchronized(lock) {
            holders.remove(space)
            ways.remove(space)?.stop()
        }
    }

    fun way(space: String): Way? = synchronized(lock) { ways[space] }

    /** Who holds the way of `space` (for the tests). */
    fun holders(space: String): Set<Holder> = synchronized(lock) { holders[space].orEmpty().toSet() }
}
