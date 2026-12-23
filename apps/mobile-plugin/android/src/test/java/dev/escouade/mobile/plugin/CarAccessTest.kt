package dev.escouade.mobile.plugin

import com.getcapacitor.PermissionState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What turning the car mode on asks, in its order (ESC-985). */
class CarAccessTest {
    private val yes = PermissionState.GRANTED
    private val no = PermissionState.PROMPT

    @Test
    fun theMicrophoneFirstThenTheNotifications() {
        assertEquals("microphone", CarAccess.next(emptySet(), no, no, 34))
        assertEquals("notifications", CarAccess.next(setOf("microphone"), yes, no, 34))
        assertNull(CarAccess.next(setOf("microphone", "notifications"), yes, no, 34))
    }

    @Test
    fun aRefusedMicrophoneIsNotAskedTwiceAndTheNotificationsStillAre() {
        assertEquals("notifications", CarAccess.next(setOf("microphone"), no, no, 34))
    }

    @Test
    fun whatIsGivenIsNotAsked() {
        assertEquals("notifications", CarAccess.next(emptySet(), yes, no, 34))
        assertNull(CarAccess.next(emptySet(), yes, yes, 34))
        // Before Android 13 the notifications have no question.
        assertNull(CarAccess.next(emptySet(), yes, no, 32))
    }

    @Test
    fun theMicrophoneIsSaidInTheApisWords() {
        assertEquals("granted", CarAccess.microphone(PermissionState.GRANTED))
        assertEquals("prompt", CarAccess.microphone(PermissionState.PROMPT))
        assertEquals("prompt", CarAccess.microphone(PermissionState.PROMPT_WITH_RATIONALE))
        assertEquals("denied", CarAccess.microphone(PermissionState.DENIED))
    }
}
