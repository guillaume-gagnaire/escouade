package dev.escouade.mobile.plugin.car

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.escouade_mobile.CarAgent
import uniffi.escouade_mobile.CarAgentKind
import uniffi.escouade_mobile.CarAgentState
import uniffi.escouade_mobile.CarTarget

/** The car's list (`docs/CAR.md` § 5.1), built from each space's `car_agents`. */
class CarContactsTest {
    private val words = object : ContactWords {
        override fun waiting(project: String?) = "${project ?: "-"} · waits"
        override fun working(project: String?) = "${project ?: "-"} · works"
        override fun ready(project: String?) = "${project ?: "-"} · ready"
        override fun agents(count: Int) = "$count agents"
        override val trialName = "Trial"
        override val trialDetail = "trial"
    }

    private fun agent(id: String, state: CarAgentState, project: String? = "Atlas") =
        CarAgent(id, CarAgentKind.AGENT, "Agent $id", project, state, null, false)

    private fun overseer() = CarAgent("ov", CarAgentKind.OVERSEER, "Overseer", null, CarAgentState.WORKING, null, false)

    @Test
    fun overseersFirstThenWaitingThenWorkingThenSpaces() {
        val list = CarContacts.build(
            listOf(
                "home" to listOf(agent("1", CarAgentState.WORKING), agent("2", CarAgentState.WAITING)),
                "work" to listOf(
                    CarAgent("", CarAgentKind.SPACE, "Travail", null, CarAgentState.WORKING, 3u, false),
                    overseer(),
                    agent("3", CarAgentState.WAITING),
                ),
            ),
            words,
        )
        assertEquals(listOf("work/overseer", "home/2", "work/3", "home/1", "work/space"), list.map { it.key })
        assertEquals(CarTarget.Overseer, list[0].target)
        assertEquals(CarTarget.Agent("2"), list[1].target)
        assertEquals("Atlas · waits", list[1].detail)
        assertEquals("Atlas · works", list[3].detail)
    }

    @Test
    fun aSpaceCountIsNotCalled() {
        val list = CarContacts.build(
            listOf("work" to listOf(CarAgent("", CarAgentKind.SPACE, "Travail", null, CarAgentState.WORKING, 3u, false))),
            words,
        )
        assertEquals("Travail", list.single().name)
        assertEquals("3 agents", list.single().detail)
        assertNull(list.single().target)
        assertFalse(list.single().callable)
    }

    @Test
    fun twelveLinesAtMostTheTrialLast() {
        val many = (1..20).map { agent("$it", CarAgentState.WORKING) }
        assertEquals(CarContacts.MAX, CarContacts.build(listOf("home" to many), words).size)
        val withTrial = CarContacts.build(listOf("home" to many), words, trial = true)
        assertEquals(CarContacts.MAX, withTrial.size)
        assertTrue(withTrial.last().trial)
        assertTrue(withTrial.last().callable)
        assertEquals("Trial", withTrial.last().name)
    }

    @Test
    fun noSpaceNoAgent() {
        assertTrue(CarContacts.build(emptyList(), words).isEmpty())
        assertEquals(listOf("trial"), CarContacts.build(emptyList(), words, trial = true).map { it.key })
    }

    @Test
    fun squadLeadsAfterTheOverseerThenWaitingWorkingAndAtRest() {
        fun chef(id: String, state: CarAgentState) = CarAgent(id, CarAgentKind.AGENT, "Chef $id", "Escouade", state, null, true)
        val list = CarContacts.build(
            listOf(
                "home" to listOf(
                    agent("1", CarAgentState.READY),
                    agent("2", CarAgentState.WORKING),
                    chef("c", CarAgentState.READY),
                ),
                "work" to listOf(
                    agent("3", CarAgentState.WAITING),
                    CarAgent("ov", CarAgentKind.OVERSEER, "Overseer", null, CarAgentState.READY, null, false),
                ),
            ),
            words,
        )
        assertEquals(listOf("work/overseer", "home/c", "work/3", "home/2", "home/1"), list.map { it.key })
        // « prêt » for the Overseer and for an ordinary agent alike; all of them called.
        assertEquals("- · ready", list[0].detail)
        assertEquals("Escouade · ready", list[1].detail)
        assertEquals("Atlas · ready", list[4].detail)
        assertTrue(list.all { it.callable })
    }

    @Test
    fun aShorterCarKeepsTheFirstLinesAndTheTrialLast() {
        val contacts = (1..12).map { Contact("s/$it", "s", CarTarget.Agent("$it"), "A$it", "") } +
            Contact("trial", "", null, "Trial", "", trial = true)
        val six = AgentsScreen.shown(contacts, 6)
        assertEquals(listOf("A1", "A2", "A3", "A4", "A5", "Trial"), six.map { it.name })
        assertEquals(contacts, AgentsScreen.shown(contacts, 20))
        assertEquals(listOf("A1", "A2"), AgentsScreen.shown(contacts.dropLast(1), 2).map { it.name })
    }
}
