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
    /**
     * Its name in the car (ESC-836): its ticket's title in place of its worktree's name, « Chef · Escouade » for a squad
     * lead; the only thing the call's notification says.
     */
    val name: String,
    /** Its ticket, its project and its state (« ESC-835 · Escouade · t'attend »), or the space's count. */
    val detail: String,
    val trial: Boolean = false,
    /** Its face (direction B of `design/car-2-4`); none for a space's count and the trial. */
    val face: Face? = null,
    /** Its state; none for a space's count and the trial. */
    val state: CarAgentState? = null,
    /** The word of its state in [detail], shown in its colour by Android Auto. */
    val stateWord: String? = null,
    /** Shorter names, the longest first, for a car whose line is narrow (Android Auto takes the longest that fits). */
    val shorter: List<String> = emptyList(),
    /** What a grid item says under the face: the Overseer, or a squad lead's project. */
    val gridName: String = name,
    /** What a grid item says under that name, for a squad lead: « Chef · travaille » (ESC-985); null: its state alone. */
    val gridText: String? = null,
) {
    val callable: Boolean get() = trial || target != null

    /** The Overseer and the squad leads: the favourites, at the top in large round faces. */
    val favourite: Boolean get() = face?.role == Role.OVERSEER || face?.role == Role.CHEF
}

/** The words of the list, from the app's resources. */
interface ContactWords {
    fun state(state: CarAgentState): String

    /** Parts of a line's text, joined (« ESC-835 · Escouade · t'attend »). */
    fun join(parts: List<String>): String

    /** « Chef · … »: a squad lead's name with its project, its line under its face with its state. */
    fun chef(what: String): String

    /** What a squad lead is, when its project is not known. */
    val chefRole: String
    fun agents(count: Int): String
    val trialName: String
    val trialDetail: String
}

object CarContacts {
    /** A list holds 12 lines at most (§ 5.1; the car may hold fewer). */
    const val MAX = 12

    /** The most characters of a shorter name, cut at a word (« Revoir le menu et la barre… »). */
    const val SHORT = 24

    private fun rank(a: CarAgent): Int = when {
        a.kind == CarAgentKind.OVERSEER -> 0
        a.kind == CarAgentKind.SPACE -> 5
        a.chef -> 1
        a.state == CarAgentState.WAITING -> 2
        a.state == CarAgentState.WORKING -> 3
        else -> 4
    }

    /** `text` cut at a word to `max` characters at most, an ellipsis after; itself when it fits. */
    fun shorten(text: String, max: Int = SHORT): String {
        val t = text.trim()
        if (t.length <= max) return t
        val cut = t.take(max - 1)
        val word = cut.lastIndexOf(' ').takeIf { it >= max / 2 } ?: cut.length
        return cut.take(word).trimEnd(' ', ',', ';', ':', '·', '-') + "…"
    }

    private fun line(space: String, a: CarAgent, words: ContactWords): Contact {
        val state = words.state(a.state)
        val color = Oklch.parse(a.color)
        return when {
            a.kind == CarAgentKind.OVERSEER -> Contact(
                key = "$space/overseer",
                space = space,
                target = CarTarget.Overseer,
                name = a.name,
                detail = state,
                face = Face(Role.OVERSEER, a.state, Oklch.DEFAULT, ""),
                state = a.state,
                stateWord = state,
            )
            a.chef -> {
                val project = a.project?.takeIf { it.isNotBlank() }
                Contact(
                    key = "$space/${a.id}",
                    space = space,
                    target = CarTarget.Agent(a.id),
                    name = project?.let(words::chef) ?: a.name,
                    detail = words.join(listOf(words.chefRole, state)),
                    face = Face(Role.CHEF, a.state, color, a.letters?.takeIf { it.isNotBlank() } ?: CarFaces.initials(project ?: a.name)),
                    state = a.state,
                    stateWord = state,
                    shorter = listOfNotNull(project),
                    gridName = project ?: a.name,
                    gridText = words.chef(state),
                )
            }
            else -> {
                val title = a.title?.trim()?.takeIf { it.isNotEmpty() }
                val name = title ?: a.name
                Contact(
                    key = "$space/${a.id}",
                    space = space,
                    target = CarTarget.Agent(a.id),
                    name = name,
                    detail = words.join(listOfNotNull(a.ticket, a.project?.takeIf { it.isNotBlank() }, state)),
                    face = Face(Role.AGENT, a.state, color, CarFaces.agentLabel(a.ticket, a.name)),
                    state = a.state,
                    stateWord = state,
                    shorter = listOfNotNull(shorten(name).takeIf { it != name }, a.ticket).distinct(),
                    gridName = shorten(name),
                )
            }
        }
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
                if (a.kind == CarAgentKind.SPACE) {
                    Contact(
                        key = "$space/space",
                        space = space,
                        target = null,
                        name = a.name,
                        detail = words.agents((a.count ?: 0u).toInt()),
                    )
                } else {
                    line(space, a, words)
                }
            }
        val room = if (trial) MAX - 1 else MAX
        val list = rows.take(room)
        return if (trial) list + Contact("trial", "", null, words.trialName, words.trialDetail, trial = true) else list
    }
}
