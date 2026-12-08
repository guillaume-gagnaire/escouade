package dev.escouade.mobile.plugin.car

import android.content.Context
import android.net.Uri
import android.telecom.DisconnectCause
import androidx.core.telecom.CallAttributesCompat
import androidx.core.telecom.CallControlResult
import androidx.core.telecom.CallControlScope
import androidx.core.telecom.CallsManager
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch

/** What the app does to a call that Telecom holds. */
interface CallControl {
    /** Telecom's answer: whether the call is active now. */
    suspend fun setActive(): Boolean

    /** Ends the call: `local` when the user or the app hung up, else the other side (the core). */
    suspend fun disconnect(local: Boolean): Boolean

    /** The call's mute, as the car, a watch or the phone set it. */
    val muted: Flow<Boolean>
}

/**
 * Telecom for the car's calls (`docs/CAR.md` § 2.2): Core-Telecom's `CallsManager` in the app, a fake in the tests.
 * Telecom holds the audio's focus and routing (to the car, the Bluetooth, the speaker); the app never holds them.
 */
interface Telecom {
    /** Registers the app with Telecom: at every start of the app, not only under Android Auto. */
    fun register()

    /**
     * Adds an outgoing call and suspends until it ends. The callbacks are Telecom's (the car hanging up, a call that
     * holds this one, then gives it back); each must return within 5 seconds.
     */
    suspend fun addOutgoing(
        name: String,
        address: Uri,
        onDisconnect: suspend () -> Unit,
        onSetActive: suspend () -> Unit,
        onSetInactive: suspend () -> Unit,
        block: suspend CallControl.() -> Unit,
    )
}

/** Telecom by Core-Telecom (`CallsManager`, `MANAGE_OWN_CALLS`). */
class CoreTelecom(context: Context) : Telecom {
    private val calls = CallsManager(context.applicationContext)

    override fun register() {
        calls.registerAppWithTelecom(CallsManager.CAPABILITY_BASELINE)
    }

    override suspend fun addOutgoing(
        name: String,
        address: Uri,
        onDisconnect: suspend () -> Unit,
        onSetActive: suspend () -> Unit,
        onSetInactive: suspend () -> Unit,
        block: suspend CallControl.() -> Unit,
    ) {
        val attributes = CallAttributesCompat(
            displayName = name,
            address = address,
            direction = CallAttributesCompat.DIRECTION_OUTGOING,
            callType = CallAttributesCompat.CALL_TYPE_AUDIO_CALL,
            callCapabilities = CallAttributesCompat.SUPPORTS_SET_INACTIVE,
        )
        calls.addCall(
            attributes,
            onAnswer = { }, // an outgoing call is never answered here
            onDisconnect = { onDisconnect() },
            onSetActive = { onSetActive() },
            onSetInactive = { onSetInactive() },
        ) {
            val scope: CallControlScope = this
            launch { Control(scope).block() }
        }
    }

    private class Control(private val scope: CallControlScope) : CallControl {
        override suspend fun setActive(): Boolean = scope.setActive() is CallControlResult.Success

        override suspend fun disconnect(local: Boolean): Boolean =
            scope.disconnect(DisconnectCause(if (local) DisconnectCause.LOCAL else DisconnectCause.REMOTE)) is
                CallControlResult.Success

        override val muted: Flow<Boolean> get() = scope.isMuted
    }
}
