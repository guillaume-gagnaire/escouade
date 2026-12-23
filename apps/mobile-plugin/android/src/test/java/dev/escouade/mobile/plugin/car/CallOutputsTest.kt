package dev.escouade.mobile.plugin.car

import android.media.AudioDeviceInfo
import androidx.core.telecom.CallEndpointCompat
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Where the sound of a call started in the car goes (ESC-985): the speaker while the car's Bluetooth is not there, the
 * Bluetooth once it comes, at any moment of the call, and what the user chose, left alone.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class CallOutputsTest {
    private val phone = listOf(Output.EARPIECE, Output.SPEAKER)
    private val withCar = listOf(Output.BLUETOOTH, Output.EARPIECE, Output.SPEAKER)

    /** Core-Telecom's flows are channels: each value goes to one collector alone. */
    private class Control(val follows: Boolean = true) : CallControl {
        val current = Channel<Output>(Channel.UNLIMITED)
        val offered = Channel<List<Output>>(Channel.UNLIMITED)
        val asked = mutableListOf<Output>()
        override suspend fun setActive() = true
        override suspend fun disconnect(local: Boolean) = true
        override val muted: Flow<Boolean> = emptyFlow()
        override val output = current.receiveAsFlow()
        override val outputs = offered.receiveAsFlow()
        override suspend fun use(output: Output): Boolean {
            asked += output
            if (follows) current.trySend(output)
            return follows
        }
    }

    private val lines = mutableListOf<String>()
    private val onPhone = mutableListOf<Boolean>()
    private var inCar = true

    private fun TestScope.follow(control: Control) {
        val outputs = CallOutputs(control, { lines += it }, { testScheduler.currentTime }, { inCar }) { onPhone += it }
        backgroundScope.launch { outputs.follow() }
        runCurrent()
    }

    private fun TestScope.pass(ms: Long) {
        advanceTimeBy(ms)
        runCurrent()
    }

    /** A call that begins without the car's Bluetooth: on the speaker, asked by the app. */
    private fun TestScope.onSpeaker(follows: Boolean = true) = Control(follows).also { c ->
        follow(c)
        c.current.trySend(Output.EARPIECE)
        c.offered.trySend(phone)
        pass(10_000)
        assertEquals(listOf(Output.SPEAKER), c.asked)
    }

    @Test
    fun withoutBluetoothTheCallStartsOnTheSpeaker() = runTest {
        onSpeaker()
        assertEquals(listOf(true), onPhone)
    }

    @Test
    fun aSpeakerRefusedIsNotAskedWithoutEnd() = runTest {
        val c = onSpeaker(follows = false)
        c.offered.trySend(phone.reversed())
        pass(600_000)
        assertEquals(listOf(Output.SPEAKER), c.asked)
    }

    @Test
    fun theBluetoothThatTelecomTakesByItselfIsNotAsked() = runTest {
        val c = onSpeaker()
        pass(110_000)
        c.offered.trySend(withCar)
        pass(500)
        c.current.trySend(Output.BLUETOOTH)
        pass(600_000)
        assertEquals(listOf(Output.SPEAKER), c.asked)
        assertEquals(listOf(true, false), onPhone)
    }

    @Test
    fun theBluetoothThatTelecomDoesNotTakeIsAskedOnce() = runTest {
        // Having asked for the speaker may keep Telecom from leaving it by itself.
        val c = onSpeaker()
        pass(110_000)
        c.offered.trySend(withCar)
        pass(60_000)
        c.offered.trySend(withCar.reversed())
        pass(600_000)
        assertEquals(listOf(Output.SPEAKER, Output.BLUETOOTH), c.asked)
        assertEquals(listOf(true, false), onPhone)
    }

    @Test
    fun aBluetoothRefusedIsNotAskedAgainWhileItIsThere() = runTest {
        val c = onSpeaker(follows = false)
        c.offered.trySend(withCar)
        pass(60_000)
        c.offered.trySend(withCar + Output.WEARABLE)
        pass(600_000)
        assertEquals(listOf(Output.SPEAKER, Output.BLUETOOTH), c.asked)
    }

    @Test
    fun aBluetoothAlreadyThereAsksNothing() = runTest {
        val c = Control()
        follow(c)
        c.offered.trySend(withCar)
        c.current.trySend(Output.EARPIECE) // what Telecom says first, before the call's link opens
        pass(1_000)
        c.current.trySend(Output.BLUETOOTH)
        pass(600_000)
        assertTrue(c.asked.isEmpty())
        assertTrue("nothing said: the car has the sound", onPhone.isEmpty())
    }

    @Test
    fun theUsersChoiceOnThePhoneIsKept() = runTest {
        val c = onSpeaker()
        c.current.trySend(Output.EARPIECE)
        pass(60_000)
        c.offered.trySend(withCar)
        pass(600_000)
        assertEquals(listOf(Output.SPEAKER), c.asked)
    }

    @Test
    fun theUserWhoLeavesTheCarsSoundIsNotBroughtBack() = runTest {
        val c = Control()
        follow(c)
        c.offered.trySend(withCar)
        c.current.trySend(Output.BLUETOOTH)
        pass(10_000)
        c.current.trySend(Output.EARPIECE)
        pass(60_000)
        c.offered.trySend(phone)
        pass(60_000)
        c.offered.trySend(withCar)
        pass(600_000)
        assertTrue(c.asked.isEmpty())
        assertTrue("the car is connected: no « connecting »", onPhone.first() || onPhone.isEmpty())
    }

    @Test
    fun theBluetoothThatLeavesGivesTheSpeakerBack() = runTest {
        for (listFirst in listOf(true, false)) {
            val c = Control()
            onPhone.clear()
            follow(c)
            c.offered.trySend(withCar)
            c.current.trySend(Output.BLUETOOTH)
            pass(60_000)
            // Two flows: the list or the fall back to the earpiece may come first.
            if (listFirst) c.offered.trySend(phone) else c.current.trySend(Output.EARPIECE)
            pass(200)
            if (listFirst) c.current.trySend(Output.EARPIECE) else c.offered.trySend(phone)
            pass(60_000)
            assertEquals("list first: $listFirst", listOf(Output.SPEAKER), c.asked)
            assertEquals(listOf(true), onPhone)
            // Back again: taken once more.
            c.offered.trySend(withCar)
            pass(60_000)
            assertEquals(listOf(Output.SPEAKER, Output.BLUETOOTH), c.asked)
            assertEquals(listOf(true, false), onPhone)
        }
    }

    @Test
    fun aBluetoothGoneBeforeTheAskIsNotAsked() = runTest {
        val c = onSpeaker()
        c.offered.trySend(withCar)
        pass(1_000)
        c.offered.trySend(phone)
        pass(60_000)
        assertEquals(listOf(Output.SPEAKER), c.asked)
    }

    @Test
    fun aHeadsetIsLeftAlone() = runTest {
        val c = Control()
        follow(c)
        c.offered.trySend(listOf(Output.WIRED, Output.SPEAKER))
        c.current.trySend(Output.WIRED)
        pass(60_000)
        assertTrue(c.asked.isEmpty())
        assertTrue(onPhone.isEmpty())
    }

    @Test
    fun outOfTheCarNothingIsAskedNorSaid() = runTest {
        inCar = false
        val c = Control()
        follow(c)
        c.current.trySend(Output.EARPIECE)
        c.offered.trySend(phone)
        pass(60_000)
        c.offered.trySend(withCar)
        pass(60_000)
        assertTrue(c.asked.isEmpty())
        assertTrue(onPhone.isEmpty())
        assertEquals("the log stays", 3, lines.size)
    }

    @Test
    fun theLogSaysEachChangeWithItsTime() = runTest {
        val c = Control()
        follow(c)
        c.offered.trySend(phone)
        c.current.trySend(Output.EARPIECE)
        pass(120_000)
        c.offered.trySend(withCar)
        pass(500)
        c.current.trySend(Output.BLUETOOTH)
        pass(1_000)
        assertEquals(
            listOf(
                "sound +0.0s: out=unknown yet, offered=[earpiece, speaker]",
                "sound +0.0s: out=earpiece, offered=[earpiece, speaker]",
                "sound +0.0s: speaker asked, accepted",
                "sound +0.0s: out=speaker, offered=[earpiece, speaker]",
                "sound +120.0s: out=speaker, offered=[bluetooth, earpiece, speaker]",
                "sound +120.5s: out=bluetooth, offered=[bluetooth, earpiece, speaker]",
            ),
            lines,
        )
    }

    @Test
    fun aKindNeverSaysTheDevicesName() {
        assertEquals(Output.BLUETOOTH, Output.of(CallEndpointCompat.TYPE_BLUETOOTH, "My car 1234"))
        assertEquals(Output.WEARABLE, Output.of(CallEndpointCompat.TYPE_BLUETOOTH, "Galaxy Watch7 (AB12)"))
        assertEquals(Output.EARPIECE, Output.of(CallEndpointCompat.TYPE_EARPIECE, "Earpiece"))
        assertEquals(Output.SPEAKER, Output.of(CallEndpointCompat.TYPE_SPEAKER, "Speaker"))
        assertEquals(Output.WIRED, Output.of(CallEndpointCompat.TYPE_WIRED_HEADSET, "Wired"))
        assertEquals(Output.STREAMING, Output.of(CallEndpointCompat.TYPE_STREAMING, "x"))
        assertEquals(Output.UNKNOWN, Output.of(CallEndpointCompat.TYPE_UNKNOWN, "My car 1234"))
        assertEquals(
            listOf("earpiece", "speaker", "wired", "bluetooth", "wearable", "streaming", "unknown"),
            Output.entries.map { it.toString() },
        )
    }

    @Test
    fun aDeviceIsSaidByItsKind() {
        assertEquals("bluetooth", deviceKind(AudioDeviceInfo.TYPE_BLUETOOTH_SCO))
        assertEquals("bluetooth", deviceKind(AudioDeviceInfo.TYPE_BLE_HEADSET))
        assertEquals("bluetooth media", deviceKind(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP))
        assertEquals("earpiece", deviceKind(AudioDeviceInfo.TYPE_BUILTIN_EARPIECE))
        assertEquals("speaker", deviceKind(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER))
        assertEquals("phone microphone", deviceKind(AudioDeviceInfo.TYPE_BUILTIN_MIC))
        assertEquals("wired", deviceKind(AudioDeviceInfo.TYPE_USB_HEADSET))
        assertEquals("other (25)", deviceKind(25))
        assertEquals("none", deviceKind(null))
    }
}
