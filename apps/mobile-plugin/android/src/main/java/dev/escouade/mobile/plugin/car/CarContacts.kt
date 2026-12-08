package dev.escouade.mobile.plugin.car

import uniffi.escouade_mobile.CarAgent
import uniffi.escouade_mobile.CarAgentKind
import uniffi.escouade_mobile.CarAgentState
import uniffi.escouade_mobile.CarTarget

/**
 * A line of the car's list (`docs/CAR.md` § 5.1): an agent or the Overseer, to call; a space under
 * `servers.aggregateView`, a count that is not called; or, in the debug build, the trial call of the Desktop Head Unit
 * (a sound played by the app, then what the car's microphone heard played back: § 2.5, step 1).
 */
data class Contact(
    /** Unique in the list: the space and the agent. */
    val key: String,
    /** The space it belongs to (empty for the trial). */
    val space: String,
    /** What the call opens; null for a line that is not called. */
    val target: CarTarget?,
    /** The agent's name, the only thing the call's notification says. */
    val name: String,
    /** Its project and state, or the space's count. */
    val detail: String,
    val trial: Boolean = false,
) {
    val callable: Boolean get() = trial || target != null
}

/** The words of the list, from the app's resources. */
interface ContactWords {
    fun waiting(project: String?): String
    fun working(project: String?): String
    fun ready(project: String?): String
    fun agents(count: Int): String
    val trialName: String
    val trialDetail: String
}

object CarContacts {
    /** A list holds 12 lines at most (§ 5.1; the car may hold fewer). */
    const val MAX = 12

    private fun rank(a: CarAgent): Int = when {
        a.kind == CarAgentKind.OVERSEER -> 0
        a.kind == CarAgentKind.SPACE -> 5
        a.chef -> 1
        a.state == CarAgentState.WAITING -> 2
        a.state == CarAgentState.WORKING -> 3
        else -> 4
    }

    private fun state(a: CarAgent, words: ContactWords): String = when (a.state) {
        CarAgentState.WAITING -> words.waiting(a.project)
        CarAgentState.WORKING -> words.working(a.project)
        CarAgentState.READY -> words.ready(a.project)
    }

    /**
     * The car's list from each space's `car_agents` (in the core's order): the Overseers first, then the squad leads,
     * then the agents that wait, then those that work, then those at rest (« prêt »), then the counts of the spaces;
     * 12 lines at most, the trial line last when asked.
     */
    fun build(spaces: List<Pair<String, List<CarAgent>>>, words: ContactWords, trial: Boolean = false): List<Contact> {
        val rows = spaces
            .flatMap { (space, agents) -> agents.map { space to it } }
            .sortedBy { (_, a) -> rank(a) } // stable: the core's order within a group
            .map { (space, a) ->
                when (a.kind) {
                    CarAgentKind.SPACE -> Contact(
                        key = "$space/space",
                        space = space,
                        target = null,
                        name = a.name,
                        detail = words.agents((a.count ?: 0u).toInt()),
                    )
                    CarAgentKind.OVERSEER -> Contact(
                        key = "$space/overseer",
                        space = space,
                        target = CarTarget.Overseer,
                        name = a.name,
                        detail = state(a, words),
                    )
                    CarAgentKind.AGENT -> Contact(
                        key = "$space/${a.id}",
                        space = space,
                        target = CarTarget.Agent(a.id),
                        name = a.name,
                        detail = state(a, words),
                    )
                }
            }
        val room = if (trial) MAX - 1 else MAX
        val list = rows.take(room)
        return if (trial) list + Contact("trial", "", null, words.trialName, words.trialDetail, trial = true) else list
    }
}
