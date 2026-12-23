package dev.escouade.mobile.plugin.car

import android.net.Uri
import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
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

    /** The call under way: whether its sound is on the phone while the car connects (a line of the notification). */
    fun sound(contact: Contact, onPhone: Boolean)
    fun cancel()
}

/**
 * The car's calls (`docs/CAR.md` § 5.2 and 8.3): touching an agent adds an outgoing call to Telecom, posts its
 * `CallStyle` notification at once (Google asks within 5 seconds), sets it active, then opens its sound. **One call at
 * a time**: a call to another agent hangs up the one under way first. Hanging up from the car (Telecom's
 * `onDisconnect`), from the app (the notification, [hangUp]) or by the core (the sound ends) ends it on both sides.
 *
 * Without the microphone's right no call is added (ESC-985): the car's screen says what to do. Whatever fails in a call
 * (its notification, its sound, Telecom) ends that call, never the app.
 */
class CarCalls(
    private val telecom: Telecom,
    private val notifier: CallNotifier,
    private val audio: (Contact) -> CallAudio,
    private val scope: CoroutineScope,
    /** Whether the app may record (`RECORD_AUDIO`), read at each call: it is given and taken back at any time. */
    private val microphone: () -> Boolean,
    /** Whether a car shows Escouade: the sound is then taken to the speaker, and to the car as soon as it can be. */
    private val inCar: () -> Boolean,
) {
    private class Live(val contact: Contact) {
        @Volatile var control: CallControl? = null
        @Volatile var sound: CallAudio? = null
        @Volatile var finished = false
        lateinit var job: Job
        private val followers = mutableListOf<Job>()

        /** What follows the call (its mute, its outputs), until it ends. */
        fun follow(follower: Job) = synchronized(this) {
            if (finished) follower.cancel() else followers += follower
        }

        /** True the first time alone. */
        fun finish(): Boolean = synchronized(this) {
            if (finished) return false
            finished = true
            followers.forEach { it.cancel() }
            true
        }
    }

    private val turns = Mutex()

    @Volatile private var current: Live? = null

    private val onPhone = MutableStateFlow(false)

    /** The sound of the call under way comes out of the phone, the car's Bluetooth being not there yet. */
    val soundOnPhone: StateFlow<Boolean> = onPhone.asStateFlow()

    /** The contact called now, if any. */
    val active: Contact? get() = current?.contact

    /** Registers the app with Telecom (at every start of the app, `docs/CAR.md` § 2.2). */
    fun register() = telecom.register()

    /** Calls `contact`, after hanging up the call under way. */
    fun call(contact: Contact): Job = scope.launch {
        if (!contact.callable) return@launch
        if (!microphone()) {
            Log.w(TAG, "no call: the microphone is not allowed")
            return@launch
        }
        turns.withLock {
            current?.let { previous ->
                end(previous, local = true)
                previous.job.join()
            }
            start(contact)
        }
    }

    /** Hangs up from the app (the notification's button). */
    fun hangUp(): Job? = current?.let { live -> scope.launch { end(live, local = true) } }

    private fun start(contact: Contact) {
        val live = Live(contact)
        current = live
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
                    try {
                        open(live, this)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        Log.w(TAG, "the call failed: ${e.javaClass.simpleName}")
                        end(live, local = true)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // Telecom refused the call (another app's call under way, the permission taken back…): nothing to end.
                Log.w(TAG, "the call was not added: ${e.javaClass.simpleName}")
            } finally {
                finish(live)
            }
        }
    }

    private suspend fun open(live: Live, control: CallControl) {
        // Under the call's lock: a call that ends meanwhile takes the notification away after it is shown, never before.
        synchronized(live) {
            if (live.finished) return
            notifier.show(live.contact)
        }
        if (!control.setActive()) return end(live, local = true)
        if (live.finished) return
        val outputs = CallOutputs(control, { Log.i(TAG, it) }, { System.nanoTime() / 1_000_000 }, inCar) { on ->
            // Under the call's lock: a call that ends meanwhile leaves no line behind.
            synchronized(live) {
                if (live.finished) return@synchronized
                onPhone.value = on
                notifier.sound(live.contact, on)
            }
        }
        live.follow(scope.launch { guarded("outputs") { outputs.follow() } })
        val sound = audio(live.contact)
        live.sound = sound
        if (live.finished) return sound.close() // ended meanwhile, before it had a sound to close
        sound.start { scope.launch { end(live, local = false) } }
        live.follow(scope.launch { guarded("mute") { control.muted.collect { sound.mute(it) } } })
    }

    private suspend fun guarded(what: String, block: suspend () -> Unit) = try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        Log.w(TAG, "$what: ${e.javaClass.simpleName}")
        Unit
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

    /** Once per call: the sound closed (the core told), the notification gone, each even if the other fails. */
    private fun finish(live: Live) {
        if (!live.finish()) return
        onPhone.value = false
        try {
            live.sound?.close()
        } catch (e: Exception) {
            Log.w(TAG, "close: ${e.javaClass.simpleName}")
        }
        try {
            notifier.cancel()
        } catch (e: Exception) {
            Log.w(TAG, "cancel: ${e.javaClass.simpleName}")
        }
        if (current === live) current = null
    }

    companion object {
        private const val TAG = "EscouadeCar"

        /** The call's address for Telecom: the agent's id, never a phone number. */
        fun address(contact: Contact): Uri = Uri.fromParts("escouade", contact.key, null)
    }
}
