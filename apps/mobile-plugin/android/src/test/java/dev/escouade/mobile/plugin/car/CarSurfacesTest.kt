package dev.escouade.mobile.plugin.car

import android.app.Notification
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.car.app.model.CarColor
import androidx.car.app.model.ForegroundCarColorSpan
import androidx.car.app.model.GridSection
import androidx.car.app.model.Item
import androidx.car.app.model.ListTemplate
import androidx.car.app.model.Row
import androidx.car.app.model.RowSection
import androidx.car.app.model.Section
import androidx.car.app.model.SectionedItemTemplate
import androidx.car.app.model.Template
import androidx.car.app.versioning.CarAppApiLevels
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
import uniffi.escouade_mobile.CarAgent
import uniffi.escouade_mobile.CarAgentKind
import uniffi.escouade_mobile.CarAgentState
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
    fun theCallsNotificationCarriesTheAgentsFace() {
        // CF-2 (« A call name and icon »): the face is the icon of the call's person, which Android Auto shows.
        val face = CarFaces.draw(Face(Role.AGENT, CarAgentState.WAITING, Oklch.DEFAULT, "835"), 64, badge = false)
        val n = CallStyleNotifier.build(context, "Menu de l'app mobile", face)
        val person = n.extras.getParcelable(Notification.EXTRA_CALL_PERSON, android.app.Person::class.java)!!
        assertEquals("Menu de l'app mobile", person.name.toString())
        assertNotNull(person.icon)
        assertNull(CallStyleNotifier.build(context, "Agent").extras.getParcelable(Notification.EXTRA_CALL_PERSON, android.app.Person::class.java)!!.icon)
    }

    private val ov = Contact(
        "home/ov", "home", CarTarget.Overseer, "Overseer", "working",
        face = Face(Role.OVERSEER, CarAgentState.WORKING, Oklch.DEFAULT, ""), state = CarAgentState.WORKING, stateWord = "working",
    )
    private val lead = Contact(
        "home/c", "home", CarTarget.Agent("c"), "Lead · Escouade", "Squad lead · ready",
        face = Face(Role.CHEF, CarAgentState.READY, Oklch.DEFAULT, "E"), state = CarAgentState.READY, stateWord = "ready",
        gridName = "Escouade",
    )
    private val waits = Contact(
        "home/1", "home", CarTarget.Agent("1"), "App mobile : revoir le menu", "ESC-835 · Escouade · waiting for you",
        face = Face(Role.AGENT, CarAgentState.WAITING, Oklch.DEFAULT, "835"), state = CarAgentState.WAITING,
        stateWord = "waiting for you", shorter = listOf("App mobile : revoir le…", "ESC-835"),
    )
    private val works = Contact(
        "home/2", "home", CarTarget.Agent("2"), "Export", "ESC-251 · Escouade · working",
        face = Face(Role.AGENT, CarAgentState.WORKING, Oklch.DEFAULT, "251"), state = CarAgentState.WORKING, stateWord = "working",
    )
    private val count = Contact("work/space", "work", null, "Travail", "3 agents")

    private var microphone = true
    private val soundOnPhone = kotlinx.coroutines.flow.MutableStateFlow(false)
    private lateinit var car: TestCarContext

    /** The screen at the car's `level`, once its list is read (off the main thread, then posted back to it). */
    private fun screen(list: CarList, level: Int, called: MutableList<Contact> = mutableListOf()): Template {
        car = TestCarContext.createCarContext(context)
        val screen = AgentsScreen(car, { list }, { level }, { microphone }, soundOnPhone) { called += it }
        assertTrue((screen.onGetTemplate() as ListTemplate).isLoading)
        screen.refresh()
        val deadline = System.currentTimeMillis() + 5_000
        var template = screen.onGetTemplate()
        while ((template as? ListTemplate)?.isLoading == true && System.currentTimeMillis() < deadline) {
            Thread.sleep(20)
            org.robolectric.shadows.ShadowLooper.idleMainLooper()
            template = screen.onGetTemplate()
        }
        return template
    }

    private fun click(handler: androidx.car.app.model.OnClickDelegate?) {
        handler!!.sendClick(object : androidx.car.app.OnDoneCallback {})
        org.robolectric.shadows.ShadowLooper.idleMainLooper()
    }

    @Test
    fun directionBTheFavouritesInAGridThenSectionsOfRows() {
        val called = mutableListOf<Contact>()
        val t = screen(CarList(listOf(ov, lead, waits, works, count), 2), CarAppApiLevels.LEVEL_8, called) as SectionedItemTemplate
        assertEquals("Escouade", t.header!!.title.toString())
        val sections = t.sections
        // The favourites: large round faces, the host's dot for the state (none at rest).
        val grid = sections[0] as GridSection
        assertEquals(GridSection.ITEM_SIZE_LARGE, grid.itemSize)
        assertEquals(GridSection.ITEM_IMAGE_SHAPE_CIRCLE, grid.itemImageShape)
        val items = grid.items()
        assertEquals(listOf("Overseer", "Escouade"), items.map { it.title.toString() })
        assertEquals(CarColor.GREEN, items[0].badge!!.backgroundColor)
        assertNull(items[1].badge)
        assertNotNull(items[0].image)
        // Then a section for each state, its count in its title; the counts of the spaces last, without a title.
        val rows = sections.drop(1).map { it as RowSection }
        assertEquals(listOf("Waiting for you · 1", "Working · 1", null), rows.map { it.title?.toString() })
        val first = rows[0].items().single()
        assertEquals("App mobile : revoir le menu", first.title.toString())
        assertEquals(listOf("App mobile : revoir le…", "ESC-835"), first.title!!.variants.map { it.toString() })
        assertNotNull(first.image)
        assertEquals(Row.IMAGE_TYPE_LARGE, first.rowImageType)
        // The state's word in the host's standard yellow.
        val text = first.texts.single()
        assertEquals("ESC-835 · Escouade · waiting for you", text.toString())
        val span = text.getSpans().single().carSpan as ForegroundCarColorSpan
        assertEquals(CarColor.YELLOW, span.color)
        assertNull(rows[2].items().single().image)
        // Touching a favourite or a row calls it; a space's count is not called.
        click(items[1].onClickDelegate)
        click(first.onClickDelegate)
        assertNull(rows[2].items().single().onClickDelegate)
        assertEquals(listOf("Lead · Escouade", "App mobile : revoir le menu"), called.map { it.name })
    }

    /** The texts of the favourites, from the core's agents with the app's own words, at each state of the lead. */
    private fun gridTexts(state: CarAgentState): List<String> {
        fun agent(id: String, kind: CarAgentKind, name: String, project: String?, chef: Boolean) =
            CarAgent(id, kind, name, project, state, null, chef, null, null, null, null)
        val contacts = CarContacts.build(
            listOf(
                "home" to listOf(
                    agent("ov", CarAgentKind.OVERSEER, "Overseer", null, false),
                    agent("c", CarAgentKind.AGENT, "chef-1", "Atlas", true),
                ),
            ),
            ResourceWords(context),
        )
        val t = screen(CarList(contacts, 1), CarAppApiLevels.LEVEL_8) as SectionedItemTemplate
        val items = (t.sections[0] as GridSection).items()
        assertEquals(listOf("Overseer", "Atlas"), items.map { it.title.toString() })
        return items.map { it.text.toString() }
    }

    @Test
    fun aLeadsFaceSaysThatItIsTheLeadAndItsState() {
        assertEquals(listOf("ready", "Lead · ready"), gridTexts(CarAgentState.READY))
        assertEquals(listOf("working", "Lead · working"), gridTexts(CarAgentState.WORKING))
        assertEquals(listOf("waits for you", "Lead · waits for you"), gridTexts(CarAgentState.WAITING))
    }

    @Test
    @Config(qualifiers = "fr")
    fun aLeadsFaceSaysItInFrench() {
        assertEquals(listOf("prêt", "Chef · prêt"), gridTexts(CarAgentState.READY))
        assertEquals(listOf("travaille", "Chef · travaille"), gridTexts(CarAgentState.WORKING))
        assertEquals(listOf("t’attend", "Chef · t’attend"), gridTexts(CarAgentState.WAITING))
    }

    @Test
    fun anOlderCarShowsDirectionAInSectionsOfAList() {
        val called = mutableListOf<Contact>()
        val t = screen(CarList(listOf(ov, lead, waits, works, count), 2), CarAppApiLevels.LEVEL_7, called) as ListTemplate
        assertNull(t.singleList)
        assertEquals(listOf("First", "Waiting for you · 1", "Working · 1"), t.sectionedLists.map { it.header.toString() })
        // The favourites as rows; the counts of the spaces join the last section.
        assertEquals(listOf("Overseer", "Lead · Escouade"), t.sectionedLists[0].itemList.items.map { (it as Row).title.toString() })
        assertEquals(listOf("Export", "Travail"), t.sectionedLists[2].itemList.items.map { (it as Row).title.toString() })
        val row = t.sectionedLists[1].itemList.items.single() as Row
        assertNotNull(row.image)
        click(row.onClickDelegate)
        assertEquals(listOf("App mobile : revoir le menu"), called.map { it.name })
    }

    @Test
    fun theListShowsTheAgentsAndCallsTheOneTouched() {
        // Lines without a face (a car of an older core): one section, called by a touch.
        val called = mutableListOf<Contact>()
        val contacts = listOf(
            Contact("home/ov", "home", CarTarget.Overseer, "Overseer", "working"),
            Contact("home/1", "home", CarTarget.Agent("1"), "Agent 1", "Atlas · waiting for you"),
            count,
        )
        val t = screen(CarList(contacts, 2), CarAppApiLevels.LEVEL_1, called) as ListTemplate
        val rows = t.sectionedLists.single().itemList.items.map { it as Row }
        assertEquals(listOf("Overseer", "Agent 1", "Travail"), rows.map { it.title.toString() })
        assertEquals("Atlas · waiting for you", rows[1].texts.single().toString())
        assertNull(rows[2].onClickDelegate) // a space's count is not called
        click(rows[1].onClickDelegate)
        assertEquals(listOf("Agent 1"), called.map { it.name })
    }

    @Test
    fun theScreenSaysThatTheSoundIsOnThePhoneThenNoLonger() {
        soundOnPhone.value = true
        val list = CarList(listOf(lead, waits), 1)
        fun lines(t: Template) = when (t) {
            is SectionedItemTemplate -> t.sections.filterIsInstance<RowSection>().flatMap { it.items() }.map { (it as Row).title.toString() }
            else -> (t as ListTemplate).sectionedLists.flatMap { it.itemList.items }.map { (it as Row).title.toString() }
        }
        val words = "Sound on the phone, the car is connecting"
        assertEquals(listOf(words, waits.name), lines(screen(list, CarAppApiLevels.LEVEL_8)))
        assertEquals(listOf(words, lead.name, waits.name), lines(screen(list, CarAppApiLevels.LEVEL_7)))
        soundOnPhone.value = false
        assertEquals(listOf(waits.name), lines(screen(list, CarAppApiLevels.LEVEL_8)))
        assertEquals(listOf(lead.name, waits.name), lines(screen(list, CarAppApiLevels.LEVEL_7)))
    }

    @Test
    @Config(qualifiers = "fr")
    fun theLineOfTheSoundIsInFrenchToo() {
        assertEquals("Son sur le téléphone, la voiture se connecte", context.getString(dev.escouade.mobile.plugin.R.string.escouade_car_sound_on_phone))
    }

    @Test
    fun withoutTheMicrophonesRightATouchSaysWhatToDo() {
        val called = mutableListOf<Contact>()
        microphone = false
        val t = screen(CarList(listOf(lead), 1), CarAppApiLevels.LEVEL_8, called) as SectionedItemTemplate
        click((t.sections[0] as GridSection).items().single().onClickDelegate)
        assertTrue("no call", called.isEmpty())
        val pushed = car.getCarService(androidx.car.app.testing.TestScreenManager::class.java).screensPushed.single()
        val message = pushed.onGetTemplate() as androidx.car.app.model.MessageTemplate
        assertEquals(
            "Escouade may not use the microphone. Once stopped, allow it: the question shows on your phone.",
            message.message.toString(),
        )
        // While driving, the host does not run the action: it says that it waits for the car to be parked.
        val allow = message.actions.single()
        assertEquals("Allow", allow.title.toString())
        assertTrue(allow.onClickDelegate!!.isParkedOnly)
    }

    @Test
    fun allowingFromTheCarAsksThePhoneForTheMicrophoneAlone() {
        val asked = mutableListOf<List<String>>()
        val told = mutableListOf<Int>()
        var closed = 0
        fun ask(granted: Boolean) = MicrophoneAsk(
            request = { permissions, answer ->
                asked += permissions
                answer(if (granted) permissions else emptyList())
            },
            tell = { told += it },
            close = { closed++ },
        ).ask()
        ask(granted = true)
        assertEquals(listOf(listOf(android.Manifest.permission.RECORD_AUDIO)), asked)
        assertEquals(1, closed)
        assertTrue(told.isEmpty())
        // Refused: the screen stays, and the car says where the right is given.
        ask(granted = false)
        assertEquals(1, closed)
        assertEquals(listOf(dev.escouade.mobile.plugin.R.string.escouade_car_microphone_settings), told)
        // A phone that cannot ask: the same.
        MicrophoneAsk({ _, _ -> throw SecurityException("no") }, { told += it }, { closed++ }).ask()
        assertEquals(1, closed)
        assertEquals(2, told.size)
    }

    private fun shown(list: CarList): ListTemplate = screen(list, CarAppApiLevels.LEVEL_8) as ListTemplate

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

/**
 * The items a section holds. The library gives them to the host through a remote list (`ListDelegate`) and keeps
 * no public getter; the test reads that list where the library keeps it.
 */
@Suppress("UNCHECKED_CAST")
internal fun <T : Item> Section<T>.items(): List<T> {
    val delegate = itemsDelegate
    val stub = delegate.javaClass.getDeclaredField("mStub").apply { isAccessible = true }.get(delegate)!!
    return stub.javaClass.getDeclaredField("mContent").apply { isAccessible = true }.get(stub) as List<T>
}
