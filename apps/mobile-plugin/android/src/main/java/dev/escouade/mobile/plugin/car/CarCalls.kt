package dev.escouade.mobile.plugin.car

import android.net.Uri
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** The sound of a call: the voice flow to the core (an agent), or the trial's (the debug build). */
interface CallAudio {
    /** Starts once the call is active; `ended` when the other side ends it (the core hangs up, the flow fails). */
    fun start(ended: () -> Unit)

    /** Telecom holds the call (another call came): the microphone stops, the sound waits. */
    fun hold()

    fun resume()

    fun mute(muted: Boolean)

    /** Ends the sound, and the voice flow with it (the core is told: `car_voice_close`). */
    fun close()
}

/**
 * The call's notification: `CallStyle`, the agent's name alone (`docs/CAR.md` C3), and its face (ESC-836), the icon
 * Android Auto shows during the call (CF-2: « A call name and icon »).
 */
interface CallNotifier {
    fun show(contact: Contact)
    fun cancel()
}

/**
 * The car's calls (`docs/CAR.md` § 5.2 and 8.3): touching an agent adds an outgoing call to Telecom, posts its
 * `CallStyle` notification at once (Google asks within 5 seconds), sets it active, then opens its sound. **One call at
 * a time**: a call to another agent hangs up the one under way first. Hanging up from the car (Telecom's
 * `onDisconnect`), from the app (the notification, [hangUp]) or by the core (the sound ends) ends it on both sides.
 */
class CarCalls(
    private val telecom: Telecom,
    private val notifier: CallNotifier,
    private val audio: (Contact) -> CallAudio,
    private val scope: CoroutineScope,
) {
    private class Live(val contact: Contact) {
        @Volatile var control: CallControl? = null
        @Volatile var sound: CallAudio? = null
        @Volatile var finished = false
        @Volatile var muting: Job? = null
        lateinit var job: Job
    }

    private val turns = Mutex()

    @Volatile private var current: Live? = null

    /** The contact called now, if any. */
    val active: Contact? get() = current?.contact

    /** Registers the app with Telecom (at every start of the app, `docs/CAR.md` § 2.2). */
    fun register() = telecom.register()

    /** Calls `contact`, after hanging up the call under way. */
    fun call(contact: Contact): Job = scope.launch {
        if (!contact.callable) return@launch
        turns.withLock {
            current?.let { previous ->
                end(previous, local = true)
                previous.job.join()
            }
            current = start(contact)
        }
    }

    /** Hangs up from the app (the notification's button). */
    fun hangUp(): Job? = current?.let { live -> scope.launch { end(live, local = true) } }

    private fun start(contact: Contact): Live {
        val live = Live(contact)
        live.job = scope.launch {
            try {
                telecom.addOutgoing(
                    name = contact.name,
                    address = address(contact),
                    onDisconnect = { finish(live) },
                    onSetActive = { live.sound?.resume() },
                    onSetInactive = { live.sound?.hold() },
                ) {
                    live.control = this
                    notifier.show(contact)
                    if (!setActive()) {
                        disconnect(local = true)
                        return@addOutgoing
                    }
                    if (live.finished) return@addOutgoing
                    val sound = audio(contact)
                    live.sound = sound
                    sound.start { scope.launch { end(live, local = false) } }
                    live.muting = scope.launch { muted.collect { sound.mute(it) } }
                }
            } catch (e: Exception) {
                // Telecom refused the call (another app's call under way, the permission taken back…): nothing to end.
                Log.w(TAG, "the call was not added: ${e.javaClass.simpleName}")
            } finally {
                finish(live)
            }
        }
        return live
    }

    private suspend fun end(live: Live, local: Boolean) {
        if (live.finished) return
        val control = live.control
        if (control != null) {
            try {
                control.disconnect(local)
            } catch (e: Exception) {
                Log.w(TAG, "disconnect: ${e.javaClass.simpleName}")
            }
        }
        finish(live)
    }

    /** Once per call: the sound closed (the core told), the notification gone. */
    private fun finish(live: Live) {
        synchronized(live) {
            if (live.finished) return
            live.finished = true
        }
        live.muting?.cancel()
        live.sound?.close()
        notifier.cancel()
        if (current === live) current = null
    }

    companion object {
        private const val TAG = "EscouadeCar"

        /** The call's address for Telecom: the agent's id, never a phone number. */
        fun address(contact: Contact): Uri = Uri.fromParts("escouade", contact.key, null)
    }
}
