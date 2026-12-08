package dev.escouade.mobile.plugin.car

import android.app.Notification
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.car.app.model.ListTemplate
import androidx.car.app.model.Row
import androidx.car.app.testing.TestCarContext
import androidx.core.app.NotificationCompat
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.escouade_mobile.CarTarget

/** What Android Auto and the phone see of the car's calls: the manifest, the list, the call's notification. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CarSurfacesTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Test
    fun theServiceIsOfTheCallAloneNeverOfTheMessaging() {
        val pm = context.packageManager
        val calling = pm.queryIntentServices(
            Intent("androidx.car.app.CarAppService").addCategory("androidx.car.app.category.CALLING"),
            PackageManager.GET_RESOLVED_FILTER,
        )
        assertEquals(EscouadeCarAppService::class.java.name, calling.single().serviceInfo.name)
        val filter = calling.single().filter!!
        val categories = (0 until filter.countCategories()).map { filter.getCategory(it) }
        assertEquals(listOf("androidx.car.app.category.CALLING"), categories)
        for (other in listOf("MESSAGING", "NAVIGATION", "POI", "IOT")) {
            val found = pm.queryIntentServices(
                Intent("androidx.car.app.CarAppService").addCategory("androidx.car.app.category.$other"),
                0,
            )
            assertTrue("no service of $other", found.isEmpty())
        }
    }

    @Test
    fun theManifestHasTelecomAndNoCarAudioRecord() {
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        val asked = info.requestedPermissions!!.toSet()
        assertTrue("android.permission.MANAGE_OWN_CALLS" in asked)
        assertTrue("android.permission.FOREGROUND_SERVICE_PHONE_CALL" in asked)
        // The car's microphone comes through the call (Telecom), never through CarAudioRecord (the messaging's).
        assertFalse("androidx.car.app.permission.RECORD_AUDIO" in asked)
        val service = context.packageManager.getServiceInfo(ComponentName(context, CarCallService::class.java), 0)
        assertEquals(android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL, service.foregroundServiceType)
        // Telecom at all times: the provider that registers the app at every start of its process.
        val startup = context.packageManager.getProviderInfo(ComponentName(context, CarStartup::class.java), 0)
        assertFalse(startup.exported)
    }

    @Test
    fun theCallsNotificationSaysTheAgentsNameAlone() {
        val n = CallStyleNotifier.build(context, "Agent Atlas")
        assertEquals("android.app.Notification\$CallStyle", n.extras.getString(Notification.EXTRA_TEMPLATE))
        assertEquals(Notification.CATEGORY_CALL, n.category)
        assertEquals(NotificationCompat.VISIBILITY_SECRET, n.visibility)
        assertNull(n.publicVersion)
        assertTrue(n.flags and Notification.FLAG_ONGOING_EVENT != 0)
        assertEquals("Agent Atlas", n.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString())
        // The only other words are CallStyle's own (« Ongoing call »): no project, no state, no message.
        assertEquals(
            context.getString(androidx.core.R.string.call_notification_ongoing_text),
            n.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString(),
        )
        assertNull(n.extras.getCharSequence(Notification.EXTRA_SUB_TEXT))
        assertNull(n.extras.getCharSequence(Notification.EXTRA_BIG_TEXT))
        assertEquals(CallStyleNotifier.CHANNEL, n.channelId)
        // Its only action hangs up.
        assertEquals(1, n.actions.size)
        assertNotNull(n.actions[0].actionIntent)
    }

    @Test
    fun theListShowsTheAgentsAndCallsTheOneTouched() {
        val car = TestCarContext.createCarContext(context)
        val called = mutableListOf<Contact>()
        val contacts = listOf(
            Contact("home/ov", "home", CarTarget.Overseer, "Overseer", "working"),
            Contact("home/1", "home", CarTarget.Agent("1"), "Agent 1", "Atlas · waiting for you"),
            Contact("work/space", "work", null, "Travail", "3 agents"),
        )
        val screen = AgentsScreen(car, { CarList(contacts, 2) }) { called += it }
        assertTrue((screen.onGetTemplate() as ListTemplate).isLoading)
        screen.refresh()
        // The list is read off the main thread, then posted back to it.
        val deadline = System.currentTimeMillis() + 5_000
        var template = screen.onGetTemplate() as ListTemplate
        while (template.isLoading && System.currentTimeMillis() < deadline) {
            Thread.sleep(20)
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            template = screen.onGetTemplate() as ListTemplate
        }
        val rows = template.singleList!!.items.map { it as Row }
        assertEquals(listOf("Overseer", "Agent 1", "Travail"), rows.map { it.title.toString() })
        assertEquals("Atlas · waiting for you", rows[1].texts.single().toString())
        assertNull(rows[2].onClickDelegate) // a space's count is not called
        rows[1].onClickDelegate!!.sendClick(object : androidx.car.app.OnDoneCallback {})
        org.robolectric.shadows.ShadowLooper.idleMainLooper()
        assertEquals(listOf("Agent 1"), called.map { it.name })
    }

    private fun shown(list: CarList): ListTemplate {
        val car = TestCarContext.createCarContext(context)
        val screen = AgentsScreen(car, { list }) { }
        screen.refresh()
        val deadline = System.currentTimeMillis() + 5_000
        var template = screen.onGetTemplate() as ListTemplate
        while (template.isLoading && System.currentTimeMillis() < deadline) {
            Thread.sleep(20)
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            template = screen.onGetTemplate() as ListTemplate
        }
        return template
    }

    @Test
    fun noAgentNoLine() {
        val template = shown(CarList(emptyList(), 1))
        assertTrue(template.singleList!!.items.isEmpty())
        assertEquals("No agent is running", template.singleList!!.noItemsMessage.toString())
    }

    @Test
    fun noSpaceInCarModeSaysWhereToTurnItOn() {
        val template = shown(CarList(emptyList(), 0))
        assertTrue(template.singleList!!.items.isEmpty())
        assertEquals(
            "Turn on the car mode of a space in the app on your phone",
            template.singleList!!.noItemsMessage.toString(),
        )
    }

    @Test
    fun theTrialLineIsTheDebugBuildsAlone() {
        // The tests run on the debug variant: the trial is there, last; a release's CarTrial has none (src/release).
        assertTrue(CarTrial.ENABLED)
        val list = spacesSource(context, spaces = { emptyList() })()
        assertEquals(0, list.spaces)
        assertTrue(list.contacts.single().trial)
        val none = spacesSource(context, spaces = { emptyList() }, trial = false)()
        assertTrue(none.contacts.isEmpty())
    }
}
