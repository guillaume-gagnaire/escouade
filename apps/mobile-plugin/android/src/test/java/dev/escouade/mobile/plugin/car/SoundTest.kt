package dev.escouade.mobile.plugin.car

import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.escouade_mobile.CarTarget
import uniffi.escouade_mobile.CloseReason
import uniffi.escouade_mobile.MobileCar
import uniffi.escouade_mobile.MobileCarVoice
import uniffi.escouade_mobile.MobileOpusDown
import uniffi.escouade_mobile.MobileOpusUp
import uniffi.escouade_mobile.NoHandle
import uniffi.escouade_mobile.VoiceEvent
import uniffi.escouade_mobile.VoiceState

/**
 * A call's sound when the microphone or the speaker fails (ESC-985): no crash, no endless loop; the phone says it in
 * the call, then the call ends on both sides (the voice flow hung up, `ended` once).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SoundTest {
    private class FakeVoice : MobileCarVoice(NoHandle) {
        val events = LinkedBlockingQueue<VoiceEvent>()
        val sent = AtomicInteger()
        val hangUps = AtomicInteger()
        override fun hangUp() {
            hangUps.incrementAndGet()
        }
        override fun interrupt() = Unit
        override fun isClosed() = hangUps.get() > 0
        override fun nextEvent(timeoutMs: UInt): VoiceEvent? = events.poll(20, TimeUnit.MILLISECONDS)
        override fun send(opus: ByteArray) {
            sent.incrementAndGet()
        }
    }

    private class FakeMicrophone(val onStart: () -> Unit = {}, val onRead: (Int) -> Int) : Microphone {
        val reads = AtomicInteger()
        @Volatile var released = false
        override fun start() = onStart()
        override fun read(into: ShortArray): Int = onRead(reads.incrementAndGet())
        override fun release() {
            released = true
        }
    }

    private class FakeSpeaker(val onWrite: () -> Unit = {}) : Speaker {
        @Volatile var released = false
        override fun start() = Unit
        override fun write(pcm: ShortArray, count: Int) = onWrite()
        override fun release() {
            released = true
        }
    }

    private class FakeMouth(val answers: Boolean = true) : Mouth {
        val said = CopyOnWriteArrayList<String>()
        @Volatile var hushed = false
        override fun say(text: String, done: () -> Unit) {
            said += text
            if (answers) done()
        }
        override fun hush() {
            hushed = true
        }
    }

    private object Words : CallWords {
        override val voiceGone = "voice gone"
        override val unreachable = "unreachable"
        override val microphoneGone = "microphone gone"
    }

    private class Rig(
        val microphone: () -> Microphone,
        val speaker: () -> Speaker = { FakeSpeaker() },
        val mouth: FakeMouth = FakeMouth(),
    ) {
        val voice = FakeVoice()
        val ends = AtomicInteger()
        private val ended = CountDownLatch(1)
        private val car = object : MobileCar(NoHandle) {
            override fun carVoiceOpen(target: CarTarget): MobileCarVoice = voice
        }
        private val gear = object : CallGear {
            override fun microphone() = this@Rig.microphone()
            override fun speaker() = this@Rig.speaker()
            override fun encoder(): MobileOpusUp = object : MobileOpusUp(NoHandle) {
                override fun encode(pcm: List<Float>) = ByteArray(1)
            }
            override fun decoder(): MobileOpusDown = object : MobileOpusDown(NoHandle) {
                override fun decode(opus: ByteArray) = listOf(0f)
            }
        }
        val sound = VoiceFlowAudio(car, CarTarget.Overseer, mouth, Words, gear, sayMs = 200)

        fun start() = sound.start {
            ends.incrementAndGet()
            ended.countDown()
        }

        fun ends() = assertTrue("the call ends", ended.await(5, TimeUnit.SECONDS))
    }

    private fun failsSaying(rig: Rig, text: String) {
        rig.start()
        rig.ends()
        Thread.sleep(150) // a second end, a loop still turning, would show
        assertEquals(1, rig.ends.get())
        assertEquals(listOf(text), rig.mouth.said)
        assertTrue("the core is told", rig.voice.hangUps.get() >= 1)
    }

    @Test
    fun aMicrophoneThatCannotBeOpenedEndsTheCall() =
        failsSaying(Rig({ throw UnsupportedOperationException("no microphone") }), "microphone gone")

    @Test
    fun aMicrophoneThatDoesNotStartEndsTheCall() {
        val mic = FakeMicrophone(onStart = { throw IllegalStateException("startRecording() called on an uninitialized AudioRecord") }) { 1 }
        failsSaying(Rig({ mic }), "microphone gone")
        assertTrue(mic.released)
        assertEquals(0, mic.reads.get())
    }

    @Test
    fun aMicrophoneThatFailsDuringTheCallEndsIt() {
        val mic = FakeMicrophone { n -> if (n < 5) 960.also { Thread.sleep(5) } else throw SoundFailure("read -6") }
        val rig = Rig({ mic })
        failsSaying(rig, "microphone gone")
        assertEquals(4, rig.voice.sent.get())
        assertEquals("no loop after the failure", 5, mic.reads.get())
        assertTrue(mic.released)
    }

    @Test
    fun aSpeakerThatFailsEndsTheCall() {
        val speaker = FakeSpeaker { throw SoundFailure("write -6") }
        val rig = Rig({ FakeMicrophone { Thread.sleep(5); 960 } }, { speaker })
        rig.voice.events += VoiceEvent.Audio(ByteArray(1))
        failsSaying(rig, "voice gone")
        assertTrue(speaker.released)
    }

    @Test
    fun aPhoneWithoutAVoiceDoesNotKeepTheCall() {
        val rig = Rig({ throw SoundFailure("none") }, mouth = FakeMouth(answers = false))
        failsSaying(rig, "microphone gone")
    }

    @Test
    fun hangingUpWhileTheMicrophoneFailsSaysNothing() {
        lateinit var rig: Rig
        rig = Rig({ rig.sound.close(); throw SoundFailure("taken back") })
        rig.start()
        rig.ends()
        assertTrue(rig.mouth.said.isEmpty())
        assertEquals(1, rig.ends.get())
    }

    @Test
    fun theCoreClosingEndsTheCallOnce() {
        val rig = Rig({ FakeMicrophone { Thread.sleep(5); 960 } })
        rig.voice.events += VoiceEvent.Closed(CloseReason.ByCore("hung_up"))
        rig.start()
        rig.ends()
        assertTrue(rig.mouth.said.isEmpty())
        assertEquals(1, rig.ends.get())
    }

    @Test
    fun aCallOnHoldPlaysNoSoundOfTheWaitButLosesNoWord() {
        // ESC-986: « entendu » and « je réfléchis » come while the core listens or thinks; they stop on hold.
        val written = AtomicInteger()
        val rig = Rig({ FakeMicrophone { Thread.sleep(5); 960 } }, { FakeSpeaker { written.incrementAndGet() } })
        fun hears(state: VoiceState): Int {
            val before = written.get()
            rig.voice.events += VoiceEvent.State(state, null)
            rig.voice.events += VoiceEvent.Audio(ByteArray(1))
            while (rig.voice.events.isNotEmpty()) Thread.sleep(5)
            Thread.sleep(100)
            return written.get() - before
        }
        rig.start()
        assertEquals(1, hears(VoiceState.LISTENING))
        assertEquals(1, hears(VoiceState.THINKING))
        rig.sound.hold()
        assertEquals(0, hears(VoiceState.LISTENING))
        assertEquals(0, hears(VoiceState.THINKING))
        assertEquals(1, hears(VoiceState.SPEAKING))
        rig.sound.resume()
        assertEquals(1, hears(VoiceState.THINKING))
        rig.sound.close()
    }

    // ---------- Android's own microphone ----------

    private class FakeRecorder(val initialized: Boolean = true, val recording: Boolean = true, val answer: Int = 0) : Recorder {
        var started = false
        override val isInitialized get() = initialized
        override val isRecording get() = recording && started
        override fun start() {
            started = true
        }
        override fun read(into: ShortArray) = answer
        override fun release() = Unit
    }

    @Test
    fun aRecorderWithoutTheRightIsNeverStarted() {
        // Without RECORD_AUDIO, AudioRecord stays uninitialized: startRecording() then throws (the crash of ESC-985).
        val recorder = FakeRecorder(initialized = false)
        assertThrows(SoundFailure::class.java) { RecordedMicrophone(recorder).start() }
        assertFalse(recorder.started)
    }

    @Test
    fun aRecorderThatDoesNotRecordFails() {
        assertThrows(SoundFailure::class.java) { RecordedMicrophone(FakeRecorder(recording = false)).start() }
    }

    @Test
    fun anErrorCodeOfAReadFails() {
        for (code in listOf(-1, -2, -3, -6)) {
            val mic = RecordedMicrophone(FakeRecorder(answer = code))
            mic.start()
            assertThrows(SoundFailure::class.java) { mic.read(ShortArray(4)) }
        }
    }

    @Test
    fun aMicrophoneThatGivesNothingFailsInTheEnd() {
        val mic = RecordedMicrophone(FakeRecorder(answer = 0), pauseMs = 0)
        mic.start()
        assertThrows(SoundFailure::class.java) { repeat(1_000) { mic.read(ShortArray(4)) } }
    }
}
