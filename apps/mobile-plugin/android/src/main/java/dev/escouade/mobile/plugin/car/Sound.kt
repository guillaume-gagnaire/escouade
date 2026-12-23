package dev.escouade.mobile.plugin.car

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioRouting
import android.media.AudioTrack
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import dev.escouade.mobile.plugin.R
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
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
import uniffi.escouade_mobile.VoiceState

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

    @SuppressLint("MissingPermission") // checked before each call (CarCalls); without it the recorder says it (Recorder)
    fun recorder(rate: Int): AudioRecord {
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

    fun microphone(rate: Int): Microphone = RecordedMicrophone(PhoneRecorder(recorder(rate)))

    fun speaker(rate: Int): Speaker = PhoneSpeaker(track(rate))

    private fun track(rate: Int): AudioTrack = AudioTrack.Builder()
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

/** The microphone or the speaker of a call failed: the call says it and ends (ESC-985), the app goes on. */
class SoundFailure(message: String) : Exception(message)

/** A call's microphone; each gesture throws when it fails. */
interface Microphone {
    fun start()

    /** The samples read into `into`, or 0 when none came. */
    fun read(into: ShortArray): Int
    fun release()
}

/** A call's speaker; each gesture throws when it fails. */
interface Speaker {
    fun start()
    fun write(pcm: ShortArray, count: Int)
    fun release()
}

/** What the app uses of an `AudioRecord`. */
interface Recorder {
    /** False when Android refused it: no right to the microphone, no such microphone. */
    val isInitialized: Boolean

    /** False when it did not start: another app has the microphone. */
    val isRecording: Boolean
    fun start()
    fun read(into: ShortArray): Int
    fun release()
}

/** Tells where Android sends the sound, or takes the microphone, at each change: its kind alone. */
private val routing = AudioRouting.OnRoutingChangedListener { router ->
    val what = if (router is AudioRecord) "microphone" else "speaker"
    Log.i(TAG, "sound: $what on ${deviceKind(router.routedDevice?.type)}")
}

private class PhoneRecorder(private val record: AudioRecord) : Recorder {
    override val isInitialized get() = record.state == AudioRecord.STATE_INITIALIZED
    override val isRecording get() = record.recordingState == AudioRecord.RECORDSTATE_RECORDING
    override fun start() {
        record.addOnRoutingChangedListener(routing, Handler(Looper.getMainLooper()))
        record.startRecording()
    }

    override fun read(into: ShortArray) = record.read(into, 0, into.size)
    override fun release() = record.release()
}

private class PhoneSpeaker(private val track: AudioTrack) : Speaker {
    override fun start() {
        track.addOnRoutingChangedListener(routing, Handler(Looper.getMainLooper()))
        track.play()
    }

    override fun write(pcm: ShortArray, count: Int) {
        val n = track.write(pcm, 0, count)
        if (n < 0) throw SoundFailure("write $n")
    }

    override fun release() = track.release()
}

/**
 * The microphone by `AudioRecord`, whose failures are states and codes that nothing raises: an uninitialized recorder
 * (its start then throws), one that does not record, a negative code or nothing at all at each read (a loop without end).
 */
class RecordedMicrophone(private val recorder: Recorder, private val pauseMs: Long = 20) : Microphone {
    private var empty = 0

    override fun start() {
        if (!recorder.isInitialized) throw SoundFailure("the microphone is not allowed or not there")
        recorder.start()
        if (!recorder.isRecording) throw SoundFailure("the microphone does not record")
    }

    override fun read(into: ShortArray): Int {
        val n = recorder.read(into)
        if (n < 0) throw SoundFailure("read $n")
        if (n > 0) {
            empty = 0
        } else {
            if (++empty >= EMPTY) throw SoundFailure("the microphone gives nothing")
            Thread.sleep(pauseMs)
        }
        return n
    }

    override fun release() = recorder.release()

    private companion object {
        /** About a second of reads that give nothing. */
        const val EMPTY = 50
    }
}

/** What a call's sound is made of: the phone's in the app, fakes in the tests. */
interface CallGear {
    fun microphone(): Microphone
    fun speaker(): Speaker
    fun encoder(): MobileOpusUp
    fun decoder(): MobileOpusDown
}

object PhoneGear : CallGear {
    override fun microphone() = CallSound.microphone(CallSound.RATE)
    override fun speaker() = CallSound.speaker(CallSound.RATE)
    override fun encoder() = MobileOpusUp()
    override fun decoder() = MobileOpusDown()
}

/** Says a service phrase in the call. */
interface Mouth {
    /** Says `text`, then `done` (also when the phone has no voice). */
    fun say(text: String, done: () -> Unit)
    fun hush()
}

/**
 * The phone's own voice in the call, for its service phrases alone (« je ne t'entends plus »): Android's
 * text-to-speech on the call's usage, so that Telecom routes it to the car. Escouade's voice is the core's (§ 4).
 */
class CallMouth(private val context: Context) : Mouth {
    @Volatile private var tts: TextToSpeech? = null

    override fun say(text: String, done: () -> Unit) {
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

    override fun hush() {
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

    /** The microphone cannot be used: its right taken back, another app has it. */
    val microphoneGone: String
}

class ResourceCallWords(private val context: Context) : CallWords {
    override val voiceGone: String get() = context.getString(R.string.escouade_car_voice_gone)
    override val unreachable: String get() = context.getString(R.string.escouade_car_unreachable)
    override val microphoneGone: String get() = context.getString(R.string.escouade_car_microphone_gone)
}

/**
 * An agent's call (`docs/CAR.md` § 8.3): the voice flow to the core (`car_voice_open`, CAR-2 and CAR-3). The
 * microphone's frames go up in Opus; the core's sound comes down in Opus and is played (the Rust's Opus, as under
 * CarPlay). When the core no longer hears (the flow fails, or the core cannot be reached), or when the microphone or the
 * speaker fails (ESC-985), the phone says so in the call, then the call ends on both sides: nothing that fails in these
 * threads reaches the app. Neither the sound nor the texts are written anywhere: the log says states alone (§ 11).
 */
class VoiceFlowAudio(
    private val car: MobileCar,
    private val target: CarTarget,
    private val mouth: Mouth,
    private val words: CallWords,
    private val gear: CallGear = PhoneGear,
    /** What a service phrase may last: a phone whose voice never answers does not keep the call. */
    private val sayMs: Long = 10_000,
) : CallAudio {
    /** The sound goes on: neither closed by the call, nor ended by itself. */
    @Volatile private var running = true
    @Volatile private var closed = false
    @Volatile private var held = false
    @Volatile private var muted = false
    @Volatile private var voice: MobileCarVoice? = null
    private val over = AtomicBoolean()

    override fun start(ended: () -> Unit) {
        guarded("escouade-car-voice", words.voiceGone, ended) {
            val opened = try {
                car.carVoiceOpen(target)
            } catch (e: CarException) {
                Log.w(TAG, "car_voice_open: ${e.javaClass.simpleName}")
                return@guarded finish(if (e is CarException.Unreachable) words.unreachable else words.voiceGone, ended)
            }
            voice = opened
            if (!running) return@guarded opened.hangUp()
            guarded("escouade-car-mic", words.microphoneGone, ended) { up(opened) }
            down(opened, ended)
        }
    }

    /** A thread of the call, whose failure is said (`text`), then ends the call. */
    private fun guarded(name: String, text: String, ended: () -> Unit, block: () -> Unit) {
        thread(name = name) {
            try {
                block()
            } catch (e: Exception) {
                Log.w(TAG, "$name: ${e.javaClass.simpleName} ${(e as? SoundFailure)?.message.orEmpty()}")
                finish(text, ended)
            }
        }
    }

    /** The end that comes from the sound, once: the core told, `text` said unless the user hung up, then `ended`. */
    private fun finish(text: String?, ended: () -> Unit) {
        if (!over.compareAndSet(false, true)) return
        running = false
        try {
            voice?.hangUp()
            if (text != null && !closed) {
                val said = CountDownLatch(1)
                mouth.say(text) { said.countDown() }
                said.await(sayMs, TimeUnit.MILLISECONDS)
            }
        } catch (e: Exception) {
            Log.w(TAG, "the end: ${e.javaClass.simpleName}")
        } finally {
            ended()
        }
    }

    private fun up(voice: MobileCarVoice) {
        val mic = gear.microphone()
        try {
            val encoder = gear.encoder()
            try {
                val frame = ShortArray(CallSound.FRAME)
                mic.start()
                while (running && !voice.isClosed()) {
                    val n = mic.read(frame)
                    if (n == 0 || held || muted) continue
                    try {
                        voice.send(encoder.encode(CallSound.toFloats(frame, n)))
                    } catch (e: CarException) {
                        Log.w(TAG, "send: ${e.javaClass.simpleName}")
                    }
                }
            } finally {
                encoder.destroy()
            }
        } finally {
            mic.release()
        }
    }

    private fun down(voice: MobileCarVoice, ended: () -> Unit) {
        val speaker = gear.speaker()
        try {
            val decoder = gear.decoder()
            try {
                speaker.start()
                play(voice, speaker, decoder, ended)
            } finally {
                decoder.destroy()
            }
        } finally {
            speaker.release()
        }
    }

    private fun play(voice: MobileCarVoice, speaker: Speaker, decoder: MobileOpusDown, ended: () -> Unit) {
        var state = VoiceState.THINKING
        while (running) {
            when (val event = voice.nextEvent(250u)) {
                is VoiceEvent.Audio -> try {
                    val pcm = CallSound.toShorts(decoder.decode(event.opus))
                    if (plays(state, held)) speaker.write(pcm, pcm.size)
                } catch (e: CarException) {
                    Log.w(TAG, "decode: ${e.javaClass.simpleName}")
                }
                is VoiceEvent.State -> {
                    state = event.state
                    Log.i(TAG, "state $state")
                }
                is VoiceEvent.Closed -> {
                    Log.i(TAG, "closed ${event.reason.javaClass.simpleName}")
                    return finish(if (failed(event.reason)) words.voiceGone else null, ended)
                }
                null -> Unit
                else -> Log.i(TAG, "flow ${event.javaClass.simpleName}")
            }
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
        closed = true
        running = false
        mouth.hush()
        voice?.hangUp()
    }

    companion object {
        /** Whether what comes is played: on hold, not the two sounds of the wait (ESC-986: a sentence taken, the agent
         * that thinks), the only ones that come while the core does not speak. */
        private fun plays(state: VoiceState, held: Boolean): Boolean = !held || state == VoiceState.SPEAKING

        /** The core no longer hears: the flow failed, or the core closed it for a failure. */
        fun failed(reason: CloseReason): Boolean =
            reason is CloseReason.Failed || (reason is CloseReason.ByCore && reason.reason == "failed")
    }
}
