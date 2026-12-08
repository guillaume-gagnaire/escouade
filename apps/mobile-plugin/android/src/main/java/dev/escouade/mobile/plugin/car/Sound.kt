package dev.escouade.mobile.plugin.car

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import dev.escouade.mobile.plugin.R
import java.util.Locale
import kotlin.concurrent.thread
import kotlin.math.sqrt
import uniffi.escouade_mobile.CarException
import uniffi.escouade_mobile.CarTarget
import uniffi.escouade_mobile.CloseReason
import uniffi.escouade_mobile.MobileCar
import uniffi.escouade_mobile.MobileCarVoice
import uniffi.escouade_mobile.MobileOpusDown
import uniffi.escouade_mobile.MobileOpusUp
import uniffi.escouade_mobile.VoiceEvent

private const val TAG = "EscouadeCar"

/** A call's sound: the microphone in the voice-communication source, the sound on the voice-call usage. Telecom
 * routes both (to the car under Android Auto); the app sets neither the audio mode nor its focus. */
internal object CallSound {
    /** Opus as the voice flow carries it (`docs/CAR.md` § 8.6): 48 kHz, mono, 20 ms (960 samples) a packet. */
    const val RATE = 48_000
    const val FRAME = 960

    val attributes: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    @SuppressLint("MissingPermission") // asked by the app (the dictation's microphone) before any call
    fun microphone(rate: Int): AudioRecord {
        val size = maxOf(
            AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT),
            rate / 10 * 2,
        )
        return AudioRecord(
            MediaRecorder.AudioSource.VOICE_COMMUNICATION,
            rate,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
            size,
        )
    }

    fun speaker(rate: Int): AudioTrack = AudioTrack.Builder()
        .setAudioAttributes(attributes)
        .setAudioFormat(
            AudioFormat.Builder()
                .setSampleRate(rate)
                .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .build(),
        )
        .setTransferMode(AudioTrack.MODE_STREAM)
        .setBufferSizeInBytes(
            maxOf(AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT), rate / 5),
        )
        .build()

    fun level(pcm: ShortArray, count: Int): Double {
        if (count == 0) return 0.0
        var sum = 0.0
        for (i in 0 until count) sum += pcm[i].toDouble() * pcm[i]
        return sqrt(sum / count)
    }

    fun toFloats(pcm: ShortArray, count: Int): List<Float> = List(count) { pcm[it] / 32768f }

    fun toShorts(pcm: List<Float>): ShortArray =
        ShortArray(pcm.size) { (pcm[it].coerceIn(-1f, 1f) * 32767f).toInt().toShort() }
}

/**
 * The phone's own voice in the call, for its service phrases alone (« je ne t'entends plus »): Android's
 * text-to-speech on the call's usage, so that Telecom routes it to the car. Escouade's voice is the core's (§ 4).
 */
class CallMouth(private val context: Context) {
    @Volatile private var tts: TextToSpeech? = null

    /** Says `text`, then `done` (also when the phone has no voice). */
    fun say(text: String, done: () -> Unit) {
        var engine: TextToSpeech? = null
        engine = TextToSpeech(context.applicationContext) { status ->
            val e = engine
            if (status != TextToSpeech.SUCCESS || e == null) {
                done()
                return@TextToSpeech
            }
            e.setAudioAttributes(CallSound.attributes)
            e.language = Locale.getDefault()
            e.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String?) {}

                override fun onDone(id: String?) = finish(e, done)

                @Deprecated("Deprecated in Java")
                override fun onError(id: String?) = finish(e, done)
            })
            if (e.speak(text, TextToSpeech.QUEUE_FLUSH, null, "escouade-car") != TextToSpeech.SUCCESS) finish(e, done)
        }
        tts = engine
    }

    private fun finish(engine: TextToSpeech, done: () -> Unit) {
        engine.shutdown()
        if (tts === engine) tts = null
        done()
    }

    fun hush() {
        tts?.let {
            it.stop()
            it.shutdown()
        }
        tts = null
    }
}

/** What a call's sound says on its own: its service phrases. */
interface CallWords {
    /** The core no longer hears (the fallback, `docs/CAR.md` C9: Android's recognition during a call is not tried yet). */
    val voiceGone: String

    /** The core cannot be reached when the call opens. */
    val unreachable: String
}

class ResourceCallWords(private val context: Context) : CallWords {
    override val voiceGone: String get() = context.getString(R.string.escouade_car_voice_gone)
    override val unreachable: String get() = context.getString(R.string.escouade_car_unreachable)
}

/**
 * An agent's call (`docs/CAR.md` § 8.3): the voice flow to the core (`car_voice_open`, CAR-2 and CAR-3). The
 * microphone's frames go up in Opus; the core's sound comes down in Opus and is played (the Rust's Opus, as under
 * CarPlay). When the core no longer hears (the flow fails, or the core cannot be reached), the phone says so in the
 * call, then the call ends. Neither the sound nor the texts are written anywhere: the log says states alone (§ 11).
 */
class VoiceFlowAudio(
    private val car: MobileCar,
    private val target: CarTarget,
    private val mouth: CallMouth,
    private val words: CallWords,
) : CallAudio {
    @Volatile private var running = true
    @Volatile private var held = false
    @Volatile private var muted = false
    @Volatile private var voice: MobileCarVoice? = null

    override fun start(ended: () -> Unit) {
        thread(name = "escouade-car-voice") {
            val opened = try {
                car.carVoiceOpen(target)
            } catch (e: CarException) {
                Log.w(TAG, "car_voice_open: ${e.javaClass.simpleName}")
                val text = if (e is CarException.Unreachable) words.unreachable else words.voiceGone
                if (running) mouth.say(text) { ended() } else ended()
                return@thread
            }
            voice = opened
            if (!running) {
                opened.hangUp()
                return@thread
            }
            thread(name = "escouade-car-mic") { up(opened) }
            down(opened, ended)
        }
    }

    private fun up(voice: MobileCarVoice) {
        val mic = CallSound.microphone(CallSound.RATE)
        val encoder = MobileOpusUp()
        val frame = ShortArray(CallSound.FRAME)
        try {
            mic.startRecording()
            while (running && !voice.isClosed()) {
                val n = mic.read(frame, 0, frame.size)
                if (n <= 0 || held || muted) continue
                try {
                    voice.send(encoder.encode(CallSound.toFloats(frame, n)))
                } catch (e: CarException) {
                    Log.w(TAG, "send: ${e.javaClass.simpleName}")
                }
            }
        } finally {
            mic.release()
            encoder.destroy()
        }
    }

    private fun down(voice: MobileCarVoice, ended: () -> Unit) {
        val speaker = CallSound.speaker(CallSound.RATE)
        val decoder = MobileOpusDown()
        speaker.play()
        try {
            while (running) {
                when (val event = voice.nextEvent(250u)) {
                    is VoiceEvent.Audio -> try {
                        val pcm = CallSound.toShorts(decoder.decode(event.opus))
                        speaker.write(pcm, 0, pcm.size)
                    } catch (e: CarException) {
                        Log.w(TAG, "decode: ${e.javaClass.simpleName}")
                    }
                    is VoiceEvent.State -> Log.i(TAG, "state ${event.state}")
                    is VoiceEvent.Closed -> {
                        Log.i(TAG, "closed ${event.reason.javaClass.simpleName}")
                        if (running) {
                            if (failed(event.reason)) mouth.say(words.voiceGone) { ended() } else ended()
                        }
                        return
                    }
                    null -> Unit
                    else -> Log.i(TAG, "flow ${event.javaClass.simpleName}")
                }
            }
        } finally {
            speaker.release()
            decoder.destroy()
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
    }

    override fun close() {
        running = false
        mouth.hush()
        voice?.hangUp()
    }

    companion object {
        /** The core no longer hears: the flow failed, or the core closed it for a failure. */
        fun failed(reason: CloseReason): Boolean =
            reason is CloseReason.Failed || (reason is CloseReason.ByCore && reason.reason == "failed")
    }
}
