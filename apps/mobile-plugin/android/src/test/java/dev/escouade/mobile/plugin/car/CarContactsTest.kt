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
        override fun state(state: CarAgentState) = when (state) {
            CarAgentState.WAITING -> "waits"
            CarAgentState.WORKING -> "works"
            CarAgentState.READY -> "ready"
        }

        override fun join(parts: List<String>) = parts.joinToString(" · ")
        override fun chef(project: String) = "Lead · $project"
        override val chefRole = "Squad lead"
        override fun agents(count: Int) = "$count agents"
        override val trialName = "Trial"
        override val trialDetail = "trial"
    }

    private fun agent(
        id: String,
        state: CarAgentState,
        project: String? = "Atlas",
        ticket: String? = null,
        title: String? = null,
    ) = CarAgent(id, CarAgentKind.AGENT, "agent-$id", project, state, null, false, "oklch(0.72 0.12 250)", "At", ticket, title)

    private fun chef(id: String, state: CarAgentState, project: String = "Escouade") =
        CarAgent(id, CarAgentKind.AGENT, "chef-$id", project, state, null, true, "#35c1bd", "E", null, null)

    private fun overseer(state: CarAgentState = CarAgentState.WORKING) =
        CarAgent("ov", CarAgentKind.OVERSEER, "Overseer", null, state, null, false, null, null, null, null)

    private fun space() = CarAgent("", CarAgentKind.SPACE, "Travail", null, CarAgentState.WORKING, 3u, false, null, null, null, null)

    @Test
    fun overseersFirstThenWaitingThenWorkingThenSpaces() {
        val list = CarContacts.build(
            listOf(
                "home" to listOf(agent("1", CarAgentState.WORKING), agent("2", CarAgentState.WAITING)),
                "work" to listOf(space(), overseer(), agent("3", CarAgentState.WAITING)),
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
    fun aSpaceCountIsNotCalledAndHasNoFace() {
        val list = CarContacts.build(listOf("work" to listOf(space())), words)
        assertEquals("Travail", list.single().name)
        assertEquals("3 agents", list.single().detail)
        assertNull(list.single().target)
        assertNull(list.single().face)
        assertFalse(list.single().callable)
        assertFalse(list.single().favourite)
    }

    @Test
    fun twelveLinesAtMostTheTrialLast() {
        val many = (1..20).map { agent("$it", CarAgentState.WORKING) }
        assertEquals(CarContacts.MAX, CarContacts.build(listOf("home" to many), words).size)
        val withTrial = CarContacts.build(listOf("home" to many), words, trial = true)
        assertEquals(CarContacts.MAX, withTrial.size)
        assertTrue(withTrial.last().trial)
        assertTrue(withTrial.last().callable)
        assertNull(withTrial.last().face)
        assertEquals("Trial", withTrial.last().name)
    }

    @Test
    fun noSpaceNoAgent() {
        assertTrue(CarContacts.build(emptyList(), words).isEmpty())
        assertEquals(listOf("trial"), CarContacts.build(emptyList(), words, trial = true).map { it.key })
    }

    @Test
    fun squadLeadsAfterTheOverseerThenWaitingWorkingAndAtRest() {
        val list = CarContacts.build(
            listOf(
                "home" to listOf(agent("1", CarAgentState.READY), agent("2", CarAgentState.WORKING), chef("c", CarAgentState.READY)),
                "work" to listOf(agent("3", CarAgentState.WAITING), overseer(CarAgentState.READY)),
            ),
            words,
        )
        assertEquals(listOf("work/overseer", "home/c", "work/3", "home/2", "home/1"), list.map { it.key })
        // « prêt » for the Overseer and for an ordinary agent alike; all of them called.
        assertEquals("ready", list[0].detail)
        assertEquals("Atlas · ready", list[4].detail)
        assertTrue(list.all { it.callable })
    }

    @Test
    fun anAgentIsCalledByItsTicketsTitleItsKeyInItsText() {
        // ESC-836: the worktree's name gives way to the ticket's title; the key and the project go to the text.
        val a = CarContacts.build(
            listOf(
                "home" to listOf(
                    agent(
                        "1",
                        CarAgentState.WAITING,
                        project = "Escouade",
                        ticket = "ESC-835",
                        title = "App mobile : revoir le menu et la barre d'onglets",
                    ),
                ),
            ),
            words,
        ).single()
        assertEquals("App mobile : revoir le menu et la barre d'onglets", a.name)
        assertEquals("ESC-835 · Escouade · waits", a.detail)
        assertEquals("waits", a.stateWord)
        // Shorter names for a narrow line: the title cut at a word, then the key.
        assertEquals(listOf("App mobile : revoir le…", "ESC-835"), a.shorter)
        assertTrue(a.shorter.first().length <= CarContacts.SHORT)
        // Its face: the ticket's number, in its project's colour; waiting.
        val face = a.face!!
        assertEquals(Role.AGENT, face.role)
        assertEquals("835", face.label)
        assertEquals(250.0, face.color.h, 0.001)
        assertEquals(CarAgentState.WAITING, face.state)
        assertFalse(a.favourite)
    }

    @Test
    fun aLineFromAnOlderComputerFallsBackOnItsNameAndTheDefaultColour() {
        // A computer from before ESC-836 says no color, letters, ticket nor title.
        val old = CarAgent("1", CarAgentKind.AGENT, "esc-12-refonte", "Atlas", CarAgentState.WAITING, null, false, null, null, null, null)
        val lead = CarAgent("c", CarAgentKind.AGENT, "chef-atlas", "Atlas", CarAgentState.WORKING, null, true, null, null, null, null)
        val (c, a) = CarContacts.build(listOf("home" to listOf(old, lead)), words)
        assertEquals("esc-12-refonte", a.name)
        assertEquals("Atlas · waits", a.detail)
        assertEquals("E1", a.face!!.label)
        assertEquals(Oklch.DEFAULT, a.face!!.color)
        assertTrue(a.shorter.isEmpty())
        assertEquals("Lead · Atlas", c.name)
        assertEquals("At", c.face!!.label)
        assertEquals(Oklch.DEFAULT, c.face!!.color)
    }

    @Test
    fun anAgentWithoutATicketKeepsItsNameAndItsInitials() {
        val a = CarContacts.build(listOf("home" to listOf(agent("1", CarAgentState.WORKING, title = "  "))), words).single()
        assertEquals("agent-1", a.name)
        assertEquals("Atlas · works", a.detail)
        assertEquals("A1", a.face!!.label)
        assertTrue(a.shorter.isEmpty())
    }

    @Test
    fun aSquadLeadIsItsProjectsTileAndAFavourite() {
        val list = CarContacts.build(listOf("home" to listOf(chef("c", CarAgentState.WORKING), overseer())), words)
        val (o, c) = list
        assertEquals(Role.OVERSEER, o.face!!.role)
        assertTrue(o.favourite)
        assertEquals("Overseer", o.gridName)
        assertEquals("Lead · Escouade", c.name)
        assertEquals("Escouade", c.gridName)
        assertEquals("Squad lead · works", c.detail)
        assertEquals(Role.CHEF, c.face!!.role)
        assertEquals("E", c.face!!.label)
        assertTrue(c.favourite)
    }

    @Test
    fun shortenCutsAtAWord() {
        assertEquals("Panier", CarContacts.shorten("Panier"))
        assertEquals("Voiture : un design à…", CarContacts.shorten("Voiture : un design à l'image d'Escouade"))
        // One long word: cut where it must.
        assertEquals("abcdefghijklmnopqrstuvw…", CarContacts.shorten("abcdefghijklmnopqrstuvwxyz"))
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

    @Test
    fun theSectionsOfDirectionB() {
        val list = CarContacts.build(
            listOf(
                "home" to listOf(
                    agent("1", CarAgentState.READY),
                    agent("2", CarAgentState.WORKING),
                    agent("3", CarAgentState.WAITING),
                    chef("c", CarAgentState.READY),
                    space(),
                ),
                "work" to listOf(overseer()),
            ),
            words,
            trial = true,
        )
        val g = AgentsScreen.groups(list)
        assertEquals(listOf("work/overseer", "home/c"), g.head.map { it.key })
        assertEquals(listOf("home/3"), g.waiting.map { it.key })
        assertEquals(listOf("home/2"), g.working.map { it.key })
        assertEquals(listOf("home/1"), g.ready.map { it.key })
        assertEquals(listOf("home/space", "trial"), g.others.map { it.key })
    }
}
