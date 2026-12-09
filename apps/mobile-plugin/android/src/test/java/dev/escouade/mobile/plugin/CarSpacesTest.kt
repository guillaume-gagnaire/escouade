package dev.escouade.mobile.plugin

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import dev.escouade.mobile.plugin.car.spacesSource
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import uniffi.escouade_mobile.CarAgent
import uniffi.escouade_mobile.CarAgentKind
import uniffi.escouade_mobile.CarAgentState
import uniffi.escouade_mobile.MobileCar
import uniffi.escouade_mobile.MobileTunnelState
import uniffi.escouade_mobile.MobileTunnelStatus
import uniffi.escouade_mobile.NoHandle

/** A space's car's client, without its Rust: its agents, and the driving states it was told. */
private class FakeCar(private val agents: List<CarAgent>) : MobileCar(NoHandle) {
    val told = mutableListOf<Boolean>()
    override fun carAgents(): List<CarAgent> = agents
    override fun deviceCarState(driving: Boolean) {
        told += driving
    }
}

/** A space's way, without its tunnel. */
private class FakeWay(val car: MobileCar = FakeCar(emptyList()), var state: MobileTunnelState = MobileTunnelState.UP) :
    Way(null, null) {
    var stopped = false
    val versions = mutableListOf<String>()

    override fun status() = MobileTunnelStatus(state, "", "", null, 0u, 0u, 0u, null)
    override fun car(version: String): MobileCar {
        versions += version
        return car
    }

    override fun stop() {
        stopped = true
    }
}

private fun agent(id: String, name: String) =
    CarAgent(id, CarAgentKind.AGENT, name, "Atlas", CarAgentState.WORKING, null, false, null, null, null, null)

/** The car mode of each space (ESC-80) as Android Auto reads it, and the ways shared by the app and the car. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CarSpacesTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val kept = JSONObject().put("kind", "direct").put("api", "http://core")

    @Before
    fun clean() {
        context.getSharedPreferences("dev.escouade.car", Context.MODE_PRIVATE).edit().clear().commit()
        listOf("home", "work").forEach { SpaceWays.drop(it) }
        CarSpaces.inUse = false
        CarSpaces.release()
    }

    @After
    fun after() = clean()

    @Test
    fun aSpaceWhoseCarModeIsOffShowsNothingAndOpensNoWay() {
        CarSpaces.set(context, "home", false, "Maison", "2.3.0")
        var held = 0
        val spaces = CarSpaces.spaces(context, kept = { kept }) { _, _ -> held++; FakeWay() }
        assertTrue(spaces.isEmpty())
        assertEquals(0, held)
        assertNull(CarSpaces.car("home"))
        // The car's screen then says where to turn it on, with no line but the debug build's trial.
        val list = spacesSource(context, spaces = { CarSpaces.spaces(context, kept = { kept }) { _, _ -> FakeWay() } }, trial = false)()
        assertEquals(0, list.spaces)
        assertTrue(list.contacts.isEmpty())
    }

    @Test
    fun aSpaceInCarModeIsHeldByTheCarAndListsItsAgents() {
        val car = FakeCar(listOf(agent("7", "Agent 7")))
        val way = FakeWay(car)
        CarSpaces.set(context, "home", true, "Maison", "2.3.0-beta.13")
        CarSpaces.set(context, "work", false, "Travail", null)
        val spaces = CarSpaces.spaces(context, kept = { kept }) { space, k ->
            assertEquals("home", space)
            assertSame(kept, k)
            way
        }
        assertEquals(listOf("home"), spaces.map { it.id })
        assertEquals("Maison", spaces.single().name)
        assertEquals(listOf("2.3.0-beta.13"), way.versions)
        assertSame(car, CarSpaces.car("home"))
        val list = spacesSource(context, spaces = { spaces }, trial = false)()
        assertEquals(1, list.spaces)
        assertEquals(listOf("Agent 7"), list.contacts.map { it.name })
        assertEquals("home", list.contacts.single().space)
    }

    @Test
    fun aSpaceNotPairedIsLeftOut() {
        CarSpaces.set(context, "home", true, "Maison", null)
        assertTrue(CarSpaces.spaces(context, kept = { null }) { _, _ -> FakeWay() }.isEmpty())
    }

    @Test
    fun theVersionIsTheAppsElseTheBuilds() {
        assertEquals(BuildConfig.ESCOUADE_VERSION, CarSpaces.version(context))
        CarSpaces.set(context, "home", true, "Maison", "9.9.9")
        assertEquals("9.9.9", CarSpaces.version(context))
    }

    @Test
    fun theCarTakesTheAppsRunningWayAndKeepsItWhenTheAppLetsGo() {
        val way = FakeWay()
        var started = 0
        val start: (JSONObject) -> Way = { started++; way }
        assertSame(way, SpaceWays.hold("home", kept, SpaceWays.Holder.APP, start))
        assertSame(way, SpaceWays.hold("home", kept, SpaceWays.Holder.CAR, start))
        assertEquals(1, started) // one way per space: two tunnels would fight over the core's session
        assertEquals(setOf(SpaceWays.Holder.APP, SpaceWays.Holder.CAR), SpaceWays.holders("home"))
        SpaceWays.release("home", SpaceWays.Holder.APP)
        assertFalse(way.stopped)
        assertSame(way, SpaceWays.way("home"))
        SpaceWays.release("home", SpaceWays.Holder.CAR)
        assertTrue(way.stopped)
        assertNull(SpaceWays.way("home"))
    }

    @Test
    fun aFailedWayIsStartedAgain() {
        val failed = FakeWay(state = MobileTunnelState.FAILED)
        val fresh = FakeWay()
        SpaceWays.hold("home", kept, SpaceWays.Holder.APP) { failed }
        assertSame(fresh, SpaceWays.hold("home", kept, SpaceWays.Holder.CAR) { fresh })
        assertTrue(failed.stopped)
    }

    @Test
    fun turningCarModeOffLetsTheCarsWayGo() {
        val way = FakeWay()
        CarSpaces.set(context, "home", true, "Maison", null)
        CarSpaces.spaces(context, kept = { kept }) { space, k -> SpaceWays.hold(space, k, SpaceWays.Holder.CAR) { way } }
        assertEquals(setOf(SpaceWays.Holder.CAR), SpaceWays.holders("home"))
        CarSpaces.set(context, "home", false, "Maison", null)
        assertTrue(way.stopped)
        assertNull(CarSpaces.car("home"))
        assertTrue(CarSpaces.spaces(context, kept = { kept }) { _, _ -> FakeWay() }.isEmpty())
    }

    @Test
    fun theCarsWaysAreLetGoWhenTheCarLeavesNotBefore() {
        val way = FakeWay()
        CarSpaces.set(context, "home", true, "Maison", null)
        CarSpaces.spaces(context, kept = { kept }) { space, k -> SpaceWays.hold(space, k, SpaceWays.Holder.CAR) { way } }
        CarSpaces.inUse = true
        CarSpaces.release()
        assertFalse(way.stopped)
        CarSpaces.inUse = false
        CarSpaces.release()
        assertTrue(way.stopped)
        assertNull(CarSpaces.car("home"))
    }
}
