package dev.escouade.mobile.plugin.car

import android.app.Application
import android.app.Notification
import android.content.ComponentName
import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import uniffi.escouade_mobile.CarTarget

/**
 * The call's foreground service (ESC-985): once `startForegroundService` is asked, Android kills the app if the service
 * is stopped, or stops itself, before `startForeground`. A call may end before the service starts.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CarCallServiceTest {
    private val app: Application = ApplicationProvider.getApplicationContext()
    private val notifier = CallStyleNotifier(app)
    private val service = Robolectric.buildService(CarCallService::class.java).create()
    private val shadow = shadowOf(service.get())

    private fun contact(name: String) = Contact("home/$name", "home", CarTarget.Agent(name), name, "")

    private fun foreground(): String? =
        shadow.lastForegroundNotification?.extras?.getCharSequence(Notification.EXTRA_TITLE)?.toString()

    @After
    fun end() {
        // The service's starts of each test are all served: the next test begins with none under way.
        while (shadowOf(app).nextStartedService != null) service.startCommand(0, 99)
        notifier.cancel()
    }

    /** The system serves the start that `show` asked. */
    private fun serve(id: Int) {
        assertEquals(ComponentName(app, CarCallService::class.java), shadowOf(app).nextStartedService?.component)
        service.startCommand(0, id)
    }

    @Test
    fun aCallThatEndsBeforeTheServiceStartsGoesForegroundThenStops() {
        notifier.show(contact("One"))
        notifier.cancel()
        assertNull("not stopped before startForeground", shadowOf(app).nextStoppedService)
        serve(1)
        assertEquals("startForeground came first", CallStyleNotifier.ID, shadow.lastForegroundNotificationId)
        assertTrue(shadow.isForegroundStopped)
        assertTrue(shadow.notificationShouldRemoved)
        assertTrue(shadow.isStoppedBySelf)
    }

    @Test
    fun aCallUnderWayStaysForegroundUntilItEnds() {
        notifier.show(contact("One"))
        serve(1)
        assertEquals("One", foreground())
        assertTrue(!shadow.isStoppedBySelf)
        notifier.cancel()
        assertEquals(ComponentName(app, CarCallService::class.java), shadowOf(app).nextStoppedService?.component)
    }

    @Test
    fun aSecondCallRightAfterTheFirstKeepsItsNotification() {
        notifier.show(contact("One"))
        notifier.cancel()
        notifier.show(contact("Two"))
        serve(1)
        assertEquals("Two", foreground())
        assertTrue(!shadow.isStoppedBySelf)
        serve(2)
        assertEquals("Two", foreground())
        assertTrue(!shadow.isStoppedBySelf)
        assertNull(shadowOf(app).nextStoppedService)
    }

    private fun posted(): Notification? =
        shadowOf(app.getSystemService(android.app.NotificationManager::class.java)).getNotification(CallStyleNotifier.ID)

    private fun words(n: Notification?) = n?.extras?.getCharSequence(Notification.EXTRA_TEXT)?.toString()

    @Test
    fun theNotificationSaysThatTheSoundIsOnThePhoneThenNoLonger() {
        val call = contact("One")
        notifier.show(call)
        // Not posted before the service is foreground (Android refuses a CallStyle out of it): the service shows it.
        notifier.sound(call, onPhone = true)
        assertNull(posted())
        serve(1)
        assertEquals("Sound on the phone, the car is connecting", words(shadow.lastForegroundNotification))
        notifier.sound(call, onPhone = false)
        assertEquals(app.getString(androidx.core.R.string.call_notification_ongoing_text), words(posted()))
        notifier.sound(call, onPhone = true)
        assertEquals("Sound on the phone, the car is connecting", words(posted()))
        // Once the call ended, a late change does not bring the notification back.
        notifier.cancel()
        notifier.sound(call, onPhone = false)
        assertNull(posted())
    }

    @Test
    fun aStartWithoutAnyCallStillGoesForegroundFirst() {
        service.get().onStartCommand(Intent(app, CarCallService::class.java), 0, 1)
        assertEquals(CallStyleNotifier.ID, shadow.lastForegroundNotificationId)
        assertTrue(shadow.isStoppedBySelf)
    }
}
