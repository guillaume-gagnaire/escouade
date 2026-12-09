package dev.escouade.mobile.plugin.car

import android.net.Uri
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.escouade_mobile.CarTarget
import uniffi.escouade_mobile.CloseReason

/**
 * The car's calls (`docs/CAR.md` § 5.2, 8.3): the call added to Telecom, its notification and its sound; one call at a
 * time; hanging up from the car, the app or the core ends it on both sides. Telecom is a fake here: Core-Telecom's
 * `CallsManager` needs the system's Telecom, which the Desktop Head Unit and the car try.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class CarCallsTest {
    // The calls run in backgroundScope (their mute is collected for the call's life): runCurrent, not
    // advanceUntilIdle, which leaves backgroundScope's tasks.
    private val log = mutableListOf<String>()


    private inner class FakeCall(
        val name: String,
        val address: Uri,
        val onDisconnect: suspend () -> Unit,
        val onSetActive: suspend () -> Unit,
        val onSetInactive: suspend () -> Unit,
    ) : CallControl {
        val ended = CompletableDeferred<Unit>()
        var disconnected: Boolean? = null
        var activates = true
        override val muted = MutableStateFlow(false)

        override suspend fun setActive(): Boolean {
            log += "active:$name"
            return activates
        }

        override suspend fun disconnect(local: Boolean): Boolean {
            log += "disconnect:$name:${if (local) "local" else "remote"}"
            disconnected = local
            ended.complete(Unit)
            return true
        }

        /** The car's « hang up »: Telecom's callback, then the end of the session. */
        suspend fun carHangsUp() {
            log += "car-hangs-up:$name"
            onDisconnect()
            ended.complete(Unit)
        }
    }

    private inner class FakeTelecom : Telecom {
        var registered = 0
        val calls = mutableListOf<FakeCall>()
        var refuse = false

        override fun register() {
            registered++
        }

        override suspend fun addOutgoing(
            name: String,
            address: Uri,
            onDisconnect: suspend () -> Unit,
            onSetActive: suspend () -> Unit,
            onSetInactive: suspend () -> Unit,
            block: suspend CallControl.() -> Unit,
        ) = coroutineScope {
            if (refuse) throw IllegalStateException("another call")
            log += "add:$name"
            val call = FakeCall(name, address, onDisconnect, onSetActive, onSetInactive)
            calls += call
            launch { call.block() }
            call.ended.await()
        }
    }

    private inner class FakeNotifier : CallNotifier {
        val shown = mutableListOf<String>()
        override fun show(contact: Contact) {
            log += "notify:${contact.name}"
            shown += contact.name
        }

        override fun cancel() {
            log += "cancel"
        }
    }

    private inner class FakeAudio(val name: String) : CallAudio {
        var ended: (() -> Unit)? = null
        var closed = false
        var held = false
        var muted = false
        override fun start(ended: () -> Unit) {
            log += "sound:$name"
            this.ended = ended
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
            log += "close:$name"
            closed = true
        }
    }

    private fun contact(id: String) =
        Contact("home/$id", "home", CarTarget.Agent(id), "Agent $id", "Atlas · works")

    private fun TestScope.rig(): Triple<FakeTelecom, MutableMap<String, FakeAudio>, CarCalls> {
        val telecom = FakeTelecom()
        val sounds = mutableMapOf<String, FakeAudio>()
        val calls = CarCalls(telecom, FakeNotifier(), { c -> FakeAudio(c.name).also { sounds[c.name] = it } }, backgroundScope)
        return Triple(telecom, sounds, calls)
    }

    @Test
    fun registersWithTelecom() = runTest {
        val (telecom, _, calls) = rig()
        calls.register()
        assertEquals(1, telecom.registered)
    }

    @Test
    fun aCallIsAddedNotifiedActiveThenHeard() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        // The notification right after the call is added (Google: within 5 seconds), before the sound.
        assertEquals(listOf("add:Agent 1", "notify:Agent 1", "active:Agent 1", "sound:Agent 1"), log)
        assertEquals(Uri.fromParts("escouade", "home/1", null), telecom.calls.single().address)
        assertEquals("Agent 1", calls.active?.name)
        assertTrue(sounds["Agent 1"]!!.ended != null)
    }

    @Test
    fun oneCallAtATime() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        calls.call(contact("2"))
        runCurrent()
        assertEquals(true, telecom.calls[0].disconnected) // the first hung up, by the app
        assertTrue(sounds["Agent 1"]!!.closed)
        val first = log.indexOf("close:Agent 1")
        val second = log.indexOf("add:Agent 2")
        assertTrue("the first ends before the second is added: $log", first in 0 until second)
        assertEquals("Agent 2", calls.active?.name)
        assertEquals(2, telecom.calls.size)
    }

    @Test
    fun hangingUpFromTheCarEndsTheFlow() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        telecom.calls.single().carHangsUp()
        runCurrent()
        assertTrue(sounds["Agent 1"]!!.closed) // the voice flow closed: the core is told (car_voice_close)
        assertTrue("cancel" in log)
        assertNull(calls.active)
    }

    @Test
    fun hangingUpFromTheAppEndsTheCall() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        calls.hangUp()
        runCurrent()
        assertEquals(true, telecom.calls.single().disconnected)
        assertTrue(sounds["Agent 1"]!!.closed)
        assertTrue("cancel" in log)
        assertNull(calls.active)
    }

    @Test
    fun theCoreHangingUpEndsTheCallInTelecom() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        sounds["Agent 1"]!!.ended!!.invoke() // the flow closed by the core
        runCurrent()
        assertEquals(false, telecom.calls.single().disconnected) // the other side's end
        assertTrue("cancel" in log)
        assertNull(calls.active)
    }

    @Test
    fun heldThenGivenBackAndMuted() = runTest {
        val (telecom, sounds, calls) = rig()
        calls.call(contact("1"))
        runCurrent()
        val call = telecom.calls.single()
        call.onSetInactive()
        assertTrue(sounds["Agent 1"]!!.held)
        call.onSetActive()
        assertTrue(!sounds["Agent 1"]!!.held)
        call.muted.value = true
        runCurrent()
        assertTrue(sounds["Agent 1"]!!.muted)
    }

    @Test
    fun aCallTelecomRefusesLeavesNothing() = runTest {
        val (telecom, sounds, calls) = rig()
        telecom.refuse = true
        calls.call(contact("1"))
        runCurrent()
        assertTrue(sounds.isEmpty())
        assertNull(calls.active)
    }

    @Test
    fun aCallThatDoesNotGoActiveIsEndedWithoutSound() = runTest {
        val telecom = FakeTelecom()
        val sounds = mutableMapOf<String, FakeAudio>()
        val calls = CarCalls(
            object : Telecom by telecom {
                override suspend fun addOutgoing(
                    name: String,
                    address: Uri,
                    onDisconnect: suspend () -> Unit,
                    onSetActive: suspend () -> Unit,
                    onSetInactive: suspend () -> Unit,
                    block: suspend CallControl.() -> Unit,
                ) = telecom.addOutgoing(name, address, onDisconnect, onSetActive, onSetInactive) {
                    (this as FakeCall).activates = false
                    block()
                }
            },
            FakeNotifier(),
            { c -> FakeAudio(c.name).also { sounds[c.name] = it } },
            backgroundScope,
        )
        calls.call(contact("1"))
        runCurrent()
        assertTrue(sounds.isEmpty())
        assertEquals(true, telecom.calls.single().disconnected)
        assertNull(calls.active)
    }

    @Test
    fun aLineThatIsNotCalledAddsNoCall() = runTest {
        val (telecom, _, calls) = rig()
        calls.call(Contact("work/space", "work", null, "Travail", "3 agents"))
        runCurrent()
        assertTrue(telecom.calls.isEmpty())
    }

    @Test
    fun theFallbackSpeaksWhenTheCoreNoLongerHearsAlone() {
        // The phone says « Escouade’s voice no longer answers » before ending, for a failure alone.
        assertTrue(VoiceFlowAudio.failed(CloseReason.Failed("cut")))
        assertTrue(VoiceFlowAudio.failed(CloseReason.ByCore("failed")))
        assertFalse(VoiceFlowAudio.failed(CloseReason.ByCore("hung_up")))
        assertFalse(VoiceFlowAudio.failed(CloseReason.ByCore(null)))
        assertFalse(VoiceFlowAudio.failed(CloseReason.HungUp))
        assertFalse(VoiceFlowAudio.failed(CloseReason.Revoked))
        assertFalse(VoiceFlowAudio.failed(CloseReason.Stopped))
    }
}
