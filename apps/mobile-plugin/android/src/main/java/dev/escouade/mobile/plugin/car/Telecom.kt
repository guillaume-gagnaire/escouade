package dev.escouade.mobile.plugin.car

import android.content.Context
import android.net.Uri
import android.telecom.DisconnectCause
import androidx.core.telecom.CallAttributesCompat
import androidx.core.telecom.CallControlResult
import androidx.core.telecom.CallControlScope
import androidx.core.telecom.CallEndpointCompat
import androidx.core.telecom.CallsManager
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** What the app does to a call that Telecom holds. */
interface CallControl {
    /** Telecom's answer: whether the call is active now. */
    suspend fun setActive(): Boolean

    /** Ends the call: `local` when the user or the app hung up, else the other side (the core). */
    suspend fun disconnect(local: Boolean): Boolean

    /** The call's mute, as the car, a watch or the phone set it. */
    val muted: Flow<Boolean>

    /** Where Telecom sends the call's sound, by kind; one collector alone (Core-Telecom's flows are channels). */
    val output: Flow<Output>

    /** The outputs Telecom offers, by kind; one collector alone. */
    val outputs: Flow<List<Output>>

    /** Asks Telecom for an output of the kind `output` among those it offered last; its answer. */
    suspend fun use(output: Output): Boolean
}

/**
 * Telecom for the car's calls (`docs/CAR.md` § 2.2): Core-Telecom's `CallsManager` in the app, a fake in the tests.
 * Telecom holds the audio's focus and routing (to the car, the Bluetooth, the speaker); the app never holds them: it
 * neither calls `AudioManager.setCommunicationDevice` nor opens a SCO link, which Google forbids in a call of Telecom.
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

        /** What Telecom offered last. The devices' names stay here: neither written nor given. */
        @Volatile private var offered: List<CallEndpointCompat> = emptyList()

        private fun kind(endpoint: CallEndpointCompat) = Output.of(endpoint.type, endpoint.name)

        override val output: Flow<Output> get() = scope.currentCallEndpoint.map(::kind)

        override val outputs: Flow<List<Output>> get() = scope.availableEndpoints.map {
            offered = it
            it.map(::kind)
        }

        override suspend fun use(output: Output): Boolean =
            offered.firstOrNull { kind(it) == output }
                ?.let { scope.requestEndpointChange(it) is CallControlResult.Success } ?: false
    }
}
