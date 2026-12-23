package dev.escouade.mobile.plugin.car

import android.content.Context
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import dev.escouade.mobile.plugin.R
import java.util.Locale
import kotlin.concurrent.thread

/**
 * The trial call of the Desktop Head Unit (`docs/CAR.md` § 2.5 and 9.1), in the debug build alone: the last line of
 * the car's list. A release has none (src/release).
 */
object CarTrial {
    const val ENABLED = true

    fun audio(context: Context): CallAudio? = TrialAudio(context.applicationContext)
}

private const val TAG = "EscouadeCar"

/**
 * The app speaks a sentence in the call, then plays back what the car's microphone heard after each silence, so that
 * one hears through the car both the app's sound and the car's microphone. Nothing is kept.
 */
class TrialAudio(private val context: Context) : CallAudio {
    @Volatile private var running = true
    @Volatile private var held = false
    @Volatile private var muted = false
    private var tts: TextToSpeech? = null

    override fun start(ended: () -> Unit) {
        tts = TextToSpeech(context) { status ->
            val engine = tts ?: return@TextToSpeech
            if (status != TextToSpeech.SUCCESS || !running) {
                thread(name = "escouade-car-echo") { echo(ended) }
                return@TextToSpeech
            }
            engine.setAudioAttributes(CallSound.attributes)
            engine.language = Locale.getDefault()
            engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String?) {
                    Log.i(TAG, "trial: speaking")
                }

                override fun onDone(id: String?) {
                    Log.i(TAG, "trial: spoken")
                    thread(name = "escouade-car-echo") { echo(ended) }
                }

                @Deprecated("Deprecated in Java")
                override fun onError(id: String?) {
                    onDone(id)
                }
            })
            engine.speak(context.getString(R.string.escouade_car_trial_sentence), TextToSpeech.QUEUE_FLUSH, null, "trial")
        }
    }

    /** Hears the car's microphone; after a silence that follows speech, plays back what it heard (8 s at most). */
    private fun echo(ended: () -> Unit) = try {
        hear()
    } catch (e: Exception) {
        // The microphone or the speaker failed: the trial ends, as a call does (ESC-985).
        Log.w(TAG, "trial: ${e.javaClass.simpleName} ${e.message}")
        ended()
    }

    private fun hear() {
        val rate = 16_000
        val mic = CallSound.microphone(rate)
        val speaker = CallSound.speaker(rate)
        val frame = ShortArray(rate / 50)
        val heard = ShortArray(rate * 8)
        var length = 0
        var quiet = 0
        var loudest = 0.0
        var frames = 0
        try {
            mic.start()
            speaker.start()
            while (running) {
                val n = mic.read(frame)
                if (n == 0) continue
                val level = CallSound.level(frame, n)
                loudest = maxOf(loudest, level)
                if (++frames % 50 == 0) {
                    Log.i(TAG, "trial: microphone level ${loudest.toInt()}")
                    loudest = 0.0
                }
                if (held || muted) continue
                val speaking = level > 600
                if (speaking || length > 0) {
                    val room = minOf(n, heard.size - length)
                    System.arraycopy(frame, 0, heard, length, room)
                    length += room
                    quiet = if (speaking) 0 else quiet + 1
                }
                if (length > 0 && (quiet >= 35 || length == heard.size)) {
                    Log.i(TAG, "trial: playing back ${length * 1000 / rate} ms")
                    speaker.write(heard, length)
                    length = 0
                    quiet = 0
                }
            }
        } finally {
            mic.release()
            speaker.release()
        }
    }

    override fun hold() {
        held = true
    }

    override fun resume() {
        held = false
    }

    override fun mute(muted: Boolean) {
        this.muted = muted
        Log.i(TAG, "trial: muted $muted")
    }

    override fun close() {
        running = false
        tts?.stop()
        tts?.shutdown()
        tts = null
    }
}
