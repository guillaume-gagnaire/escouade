package dev.escouade.mobile.plugin.car

import android.media.AudioDeviceInfo
import androidx.core.telecom.CallEndpointCompat
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch

/** The kinds of outputs a call may have: all that the app keeps and writes of them, never a device's name (§ 11). */
enum class Output {
    EARPIECE,
    SPEAKER,
    WIRED,
    BLUETOOTH,

    /** A watch: Telecom offers it as a Bluetooth, but it is never the car. */
    WEARABLE,
    STREAMING,
    UNKNOWN;

    override fun toString() = name.lowercase()

    companion object {
        /** The names of watches, a short list as Core-Telecom has its own: read here, never kept. */
        private val watches = listOf("watch", "wearable", "smartband", "fitbit", "garmin", "forerunner", "fenix", "amazfit", "suunto")

        fun of(type: Int, name: CharSequence): Output = when (type) {
            CallEndpointCompat.TYPE_EARPIECE -> EARPIECE
            CallEndpointCompat.TYPE_SPEAKER -> SPEAKER
            CallEndpointCompat.TYPE_WIRED_HEADSET -> WIRED
            CallEndpointCompat.TYPE_STREAMING -> STREAMING
            CallEndpointCompat.TYPE_BLUETOOTH ->
                if (watches.any { name.contains(it, ignoreCase = true) }) WEARABLE else BLUETOOTH
            else -> UNKNOWN
        }
    }
}

/**
 * Follows where Telecom sends the sound of a call, and has it heard in the car (`docs/CAR.md` § 2.2, ESC-985).
 *
 * The car's calls pass by its Bluetooth, which may not be connected yet when Android Auto shows Escouade, and no app may
 * connect it: until then Telecom offers the phone alone, and takes its earpiece, that a driver cannot hear. So, in the
 * car ([inCar]), whenever Telecom's outputs change, early or late in the call:
 * - no Bluetooth (nor headset) offered, the sound on the earpiece: the speaker is asked, once each time;
 * - the Bluetooth comes: Telecom takes it by itself, else it is asked once after [GRACE_MS] (having asked for the speaker
 *   may keep Telecom there);
 * - the Bluetooth leaves: the speaker again;
 * - the user chose an output: nothing more is asked in this call.
 *
 * Each change is written with the time since the call began, by kinds alone. [onPhone] says when the sound is on the
 * phone while the car is not connected yet, then no longer.
 *
 * Core-Telecom's flows are channels: each value reaches one collector alone, so this one is the only one.
 */
class CallOutputs(
    private val control: CallControl,
    private val write: (String) -> Unit,
    private val now: () -> Long,
    private val inCar: () -> Boolean,
    private val onPhone: (Boolean) -> Unit,
) {
    private sealed interface Change {
        data class To(val output: Output) : Change
        data class Offered(val outputs: List<Output>) : Change
    }

    private val began = now()
    private var current: Output? = null
    private var offered: List<Output> = emptyList()

    /** When the kinds offered last changed. */
    private var offeredAt = began

    /** What the app asked and Telecom has not taken yet: that change is not the user's. */
    private var expected: Output? = null

    /** The user chose an output: theirs until the call ends. */
    private var chosen = false
    private var speakerAsked = false
    private var bluetoothAsked = false
    private var told = false

    /** What waits: whether a change is the user's, then Telecom taking the Bluetooth by itself. */
    private var judging: Job? = null
    private var asking: Job? = null

    private fun say(text: String) =
        write(String.format(Locale.ROOT, "sound +%.1fs: %s", (now() - began) / 1000.0, text))

    private val bluetooth get() = Output.BLUETOOTH in offered

    /** The sound comes out of the phone itself, neither the car nor a headset. */
    private val phone get() = current == Output.EARPIECE || current == Output.SPEAKER

    /** Until the call's flows end or its scope is cancelled. */
    suspend fun follow() = coroutineScope {
        merge(control.output.map { Change.To(it) }, control.outputs.map { Change.Offered(it) }).collect { change ->
            when (change) {
                is Change.To -> moved(change.output)
                is Change.Offered -> offers(change.outputs)
            }
            say("out=${current ?: "unknown yet"}, offered=$offered")
            route()
        }
    }

    private fun offers(outputs: List<Output>) {
        if (outputs.toSet() != offered.toSet()) {
            offeredAt = now()
            speakerAsked = false
        }
        offered = outputs
        if (!bluetooth) bluetoothAsked = false
    }

    private fun CoroutineScope.moved(to: Output) {
        val from = current
        val asked = expected == to
        current = to
        expected = null
        judging?.cancel()
        judging = null
        // From an output to the phone's, that the app did not ask: the user's choice, unless the outputs offered change
        // at the same time (the car or a headset leaves: Telecom falls back by itself). The two flows come in any order.
        if (from == null || from == to || asked || !phone || now() - offeredAt < SETTLE_MS) return
        judging = launch {
            val since = offeredAt
            delay(SETTLE_MS)
            judging = null
            if (offeredAt == since) {
                chosen = true
                say("the user chose $to")
            }
            route()
        }
    }

    private fun CoroutineScope.route() {
        tell()
        if (!inCar() || chosen || !phone || !bluetooth) {
            asking?.cancel()
            asking = null
        }
        if (!inCar() || chosen || !phone || judging != null) return
        if (bluetooth) {
            if (bluetoothAsked || asking != null) return
            asking = launch {
                delay(GRACE_MS)
                asking = null // from here on nothing cancels the ask: its own answer comes as a change
                if (judging != null) return@launch
                bluetoothAsked = true
                ask(Output.BLUETOOTH)
            }
        } else if (current == Output.EARPIECE && Output.SPEAKER in offered && Output.WIRED !in offered && !speakerAsked) {
            speakerAsked = true
            launch { ask(Output.SPEAKER) }
        }
    }

    private suspend fun ask(output: Output) {
        expected = output
        val accepted = control.use(output)
        if (!accepted && expected == output) expected = null
        say("$output asked, ${if (accepted) "accepted" else "refused"}")
    }

    /** The line of the car's screen: from the phone alone, until the Bluetooth has the sound (or the user chose). */
    private fun tell() {
        val on = inCar() && phone && Output.WIRED !in offered && offered.isNotEmpty() && (!bluetooth || (told && !chosen))
        if (on == told) return
        told = on
        onPhone(on)
    }

    companion object {
        /** What Telecom is left to take the Bluetooth by itself once it offers it. */
        const val GRACE_MS = 2_000L

        /** What separates a change of Telecom's, which follows a change of the outputs offered, from the user's. */
        const val SETTLE_MS = 1_500L
    }
}

/** An audio device's kind, for the log: never its name. */
internal fun deviceKind(type: Int?): String = when (type) {
    null -> "none"
    AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLE_SPEAKER,
    AudioDeviceInfo.TYPE_HEARING_AID -> "bluetooth"
    AudioDeviceInfo.TYPE_BLUETOOTH_A2DP -> "bluetooth media"
    AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "earpiece"
    AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE -> "speaker"
    AudioDeviceInfo.TYPE_BUILTIN_MIC -> "phone microphone"
    AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET,
    AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_ACCESSORY -> "wired"
    else -> "other ($type)"
}
