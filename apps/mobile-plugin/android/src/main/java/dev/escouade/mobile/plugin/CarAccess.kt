package dev.escouade.mobile.plugin

import com.getcapacitor.PermissionState

/**
 * What the car mode needs from the phone (ESC-985): the microphone, without which no call can be made, then the
 * notifications (a question since Android 13), whose refusal prevents nothing. Two questions one after the other: asked
 * together, their order would be Android's.
 */
internal object CarAccess {
    const val MICROPHONE = "microphone"
    const val NOTIFICATIONS = "notifications"

    /** What to ask now, those already `asked` this time left aside; null: nothing more. */
    fun next(asked: Set<String>, microphone: PermissionState, notifications: PermissionState, sdk: Int): String? = when {
        microphone != PermissionState.GRANTED && MICROPHONE !in asked -> MICROPHONE
        sdk >= 33 && notifications != PermissionState.GRANTED && NOTIFICATIONS !in asked -> NOTIFICATIONS
        else -> null
    }

    /** The microphone's state in the words of the API (`MicrophoneAccess`). */
    fun microphone(state: PermissionState): String = when (state) {
        PermissionState.GRANTED -> "granted"
        PermissionState.DENIED -> "denied"
        else -> "prompt"
    }
}
