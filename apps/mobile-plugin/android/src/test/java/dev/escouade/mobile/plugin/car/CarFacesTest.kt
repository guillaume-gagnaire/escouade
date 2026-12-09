package dev.escouade.mobile.plugin.car

import android.graphics.Bitmap
import android.graphics.Color
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import uniffi.escouade_mobile.CarAgentState
import kotlin.math.abs

/** The faces of the car's list (ESC-836, direction B of `design/car-2-4`), drawn for real (native graphics). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class CarFacesTest {
    private fun near(expected: Int, actual: Int, tolerance: Int = 12) {
        val d = listOf(Color.red(expected) - Color.red(actual), Color.green(expected) - Color.green(actual), Color.blue(expected) - Color.blue(actual))
        assertTrue("expected #${Integer.toHexString(expected)}, got #${Integer.toHexString(actual)}", d.all { abs(it) <= tolerance })
    }

    /** The colour at the centre of the state's dot (bottom right). */
    private fun dot(b: Bitmap): Int {
        val s = b.width.toFloat()
        val at = (s - s * 0.15f - s * 0.01f + s * 0.08f).toInt() // inside the dot, beside the exclamation mark
        return b.getPixel(at, at)
    }

    @Test
    fun theProjectsColoursAreReadAsTheAppKeepsThem() {
        val c = Oklch.parse("oklch(0.72 0.12 48)")
        assertEquals(Oklch(0.72, 0.12, 48.0), c)
        assertEquals(Oklch(0.72, 0.12, 48.0), Oklch.parse("oklch(72% 0.12 48)"))
        // A hexadecimal colour goes round: Escouade's teal.
        val teal = Oklch.parse("#35c1bd")
        near(Color.rgb(0x35, 0xC1, 0xBD), teal.argb(), 2)
        near(Color.rgb(0x35, 0xC1, 0xBD), Oklch.parse("#35C1BD").argb(), 2)
        assertEquals(Oklch.DEFAULT, Oklch.parse(null))
        assertEquals(Oklch.DEFAULT, Oklch.parse("rebeccapurple"))
        // OKLCH to sRGB: white and black.
        near(Color.WHITE, Oklch(1.0, 0.0, 0.0).argb(), 1)
        near(Color.BLACK, Oklch(0.0, 0.0, 0.0).argb(), 1)
    }

    @Test
    fun whatAnAgentsFaceSays() {
        assertEquals("835", CarFaces.agentLabel("ESC-835", "esc-835-app-mobile"))
        assertEquals("12", CarFaces.agentLabel("WS-12", "ws-12-panier"))
        assertEquals("TE", CarFaces.agentLabel(null, "tests-e2e"))
        assertEquals("In", CarFaces.agentLabel("", "infra"))
        assertEquals("DA", CarFaces.initials("demo api"))
    }

    @Test
    fun aWaitingAgentHasAnAmberDotAWorkingOneAGreenOneAtRestNone() {
        val color = Oklch.parse("oklch(0.72 0.12 250)")
        val waits = CarFaces.draw(Face(Role.AGENT, CarAgentState.WAITING, color, "835"), 144, badge = true)
        assertEquals(144, waits.width)
        assertEquals(144, waits.height)
        near(CarFaces.WAIT, dot(waits))
        val works = CarFaces.draw(Face(Role.AGENT, CarAgentState.WORKING, color, "835"), 144, badge = true)
        near(CarFaces.RUN, dot(works))
        // At rest: no dot, a paler face; out of the circle, nothing.
        val rests = CarFaces.draw(Face(Role.AGENT, CarAgentState.READY, color, "835"), 144, badge = true)
        assertNotEquals(CarFaces.WAIT, dot(rests))
        assertEquals(0, Color.alpha(rests.getPixel(1, 1)))
        // Without the badge (a grid item, the call): no dot either.
        val plain = CarFaces.draw(Face(Role.AGENT, CarAgentState.WAITING, color, "835"), 144, badge = false)
        assertNotEquals(dot(waits), dot(plain))
    }

    @Test
    fun theOverseerIsTheTealOrbAndASquadLeadItsProjectsTile() {
        val orb = CarFaces.draw(Face(Role.OVERSEER, CarAgentState.WORKING, Oklch.DEFAULT, ""), 200, badge = false)
        // Teal around its spark (a ray's end, then beside the spark).
        val p = orb.getPixel(100, 150)
        assertTrue("teal: #${Integer.toHexString(p)}", Color.green(p) > Color.red(p) + 60 && Color.blue(p) > Color.red(p) + 40)
        val project = Oklch.parse("oklch(0.72 0.12 340)")
        val chef = CarFaces.draw(Face(Role.CHEF, CarAgentState.WORKING, project, "B"), 200, badge = false)
        near(project.with(0.76, 0.12).argb(), chef.getPixel(100, 22), 6)
        // An agent's face is a dark disc ringed with its project's colour.
        val agent = CarFaces.draw(Face(Role.AGENT, CarAgentState.WORKING, project, "12"), 200, badge = false)
        near(Color.rgb(0x17, 0x18, 0x1C), agent.getPixel(100, 30), 6)
        near(project.with(0.74, 0.13).argb(), agent.getPixel(100, 6), 24)
    }

    @Test
    fun aFaceFromAnOlderComputerIsDrawnInTheDefaultColour() {
        // No color nor letters from a computer before ESC-836: the first project colour, the initials of the name.
        val lead = CarFaces.draw(Face(Role.CHEF, CarAgentState.WORKING, Oklch.parse(null), "At"), 200, badge = false)
        near(Oklch.DEFAULT.with(0.76, 0.12).argb(), lead.getPixel(100, 12), 12)
        val agent = CarFaces.draw(Face(Role.AGENT, CarAgentState.WAITING, Oklch.parse(null), "E1"), 200, badge = true)
        near(Oklch.DEFAULT.with(0.74, 0.13).argb(), agent.getPixel(100, 6), 24)
        near(CarFaces.WAIT, dot(agent))
    }
}
