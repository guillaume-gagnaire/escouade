package dev.escouade.mobile.plugin.car

import android.Manifest
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.database.Cursor
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.car.app.CarAppService
import androidx.car.app.CarContext
import androidx.car.app.CarToast
import androidx.car.app.Screen
import androidx.car.app.Session
import androidx.car.app.connection.CarConnection
import androidx.car.app.constraints.ConstraintManager
import androidx.car.app.versioning.CarAppApiLevels
import android.text.SpannableString
import android.text.Spanned
import androidx.car.app.model.Action
import androidx.car.app.model.Badge
import androidx.car.app.model.CarColor
import androidx.car.app.model.CarIcon
import androidx.car.app.model.CarText
import androidx.car.app.model.ForegroundCarColorSpan
import androidx.car.app.model.GridItem
import androidx.car.app.model.GridSection
import androidx.car.app.model.Header
import androidx.car.app.model.ItemList
import androidx.car.app.model.ListTemplate
import androidx.car.app.model.MessageTemplate
import androidx.car.app.model.ParkedOnlyOnClickListener
import androidx.car.app.model.Row
import androidx.car.app.model.RowSection
import androidx.car.app.model.SectionedItemList
import androidx.car.app.model.SectionedItemTemplate
import androidx.car.app.model.Template
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.IconCompat
import uniffi.escouade_mobile.CarAgentState
import androidx.car.app.validation.HostValidator
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import dev.escouade.mobile.plugin.CarSpace
import dev.escouade.mobile.plugin.CarSpaces
import dev.escouade.mobile.plugin.R
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import uniffi.escouade_mobile.CarException

private const val TAG = "EscouadeCar"

/** The process's calls: one at a time, whatever surface started them. */
object CarCallsHolder {
    @Volatile private var calls: CarCalls? = null

    /** The right to the microphone: Android Auto has no call without it, and asks for none by itself. */
    fun mayRecord(context: Context): Boolean =
        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    fun get(context: Context): CarCalls = calls ?: synchronized(this) {
        calls ?: run {
            val app = context.applicationContext
            CarCalls(
                telecom = CoreTelecom(app),
                notifier = CallStyleNotifier(app),
                audio = { contact -> audio(app, contact) },
                // One thread at a time: a call's state (its outputs) belongs to its coroutines.
                scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1)),
                microphone = { mayRecord(app) },
                inCar = { CarSpaces.inUse },
            ).also { calls = it }
        }
    }

    /** The sound of a call: the trial's (the debug build alone), or the agent's voice flow to its space's core. */
    fun audio(context: Context, contact: Contact): CallAudio {
        val mouth = CallMouth(context)
        val words = ResourceCallWords(context)
        if (contact.trial) CarTrial.audio(context)?.let { return it }
        val target = contact.target
        val car = CarSpaces.car(contact.space)
        return if (target != null && car != null) VoiceFlowAudio(car, target, mouth, words) else Unreachable(mouth, words)
    }

    /** A call whose space is no longer there (its car mode turned off meanwhile): said, then ended. */
    private class Unreachable(private val mouth: CallMouth, private val words: CallWords) : CallAudio {
        override fun start(ended: () -> Unit) = mouth.say(words.unreachable) { ended() }
        override fun hold() = Unit
        override fun resume() = Unit
        override fun mute(muted: Boolean) = Unit
        override fun close() = mouth.hush()
    }
}

/**
 * Telecom at all times (`docs/CAR.md` § 2.2: Google asks for it, not only under Android Auto): the app is registered
 * with Telecom at every start of its process, before any car.
 */
class CarStartup : ContentProvider() {
    override fun onCreate(): Boolean {
        val context = context ?: return false
        try {
            CarCallsHolder.get(context).register()
        } catch (e: Exception) {
            Log.w(TAG, "Telecom: ${e.javaClass.simpleName}")
        }
        return true
    }

    override fun query(u: Uri, p: Array<out String>?, s: String?, a: Array<out String>?, o: String?): Cursor? = null
    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, s: String?, a: Array<out String>?): Int = 0
    override fun update(uri: Uri, v: ContentValues?, s: String?, a: Array<out String>?): Int = 0
}

/**
 * Escouade in the car under Android Auto (`docs/CAR.md` § 2 and 8.3): a `CarAppService` of the category
 * `androidx.car.app.category.CALLING` alone. Its screen is the list of the agents that run in the spaces whose car mode
 * is on, as contacts; touching one calls it. No messaging: no `ConversationItem`, no `MessagingStyle` for the car, no
 * `CarAudioRecord`.
 */
class EscouadeCarAppService : CarAppService() {
    override fun createHostValidator(): HostValidator =
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
            HostValidator.ALLOW_ALL_HOSTS_VALIDATOR
        } else {
            HostValidator.Builder(applicationContext)
                .addAllowedHosts(androidx.car.app.R.array.hosts_allowlist_sample)
                .build()
        }

    override fun onCreateSession(): Session = AgentsSession()
}

class AgentsSession : Session() {
    private val main = Handler(Looper.getMainLooper())
    private var driving = false
    private val still = object : Runnable {
        override fun run() {
            if (driving) tell(true)
            main.postDelayed(this, 10 * 60_000L)
        }
    }

    /** `device_car_state` to each space of the car (§ 8.1): at each change, then every 10 minutes while driving. */
    private fun tell(driving: Boolean) {
        val context = carContext.applicationContext
        background.execute {
            CarSpaces.spaces(context).forEach { space ->
                try {
                    space.car.deviceCarState(driving)
                } catch (e: CarException) {
                    Log.w(TAG, "device_car_state: ${e.javaClass.simpleName}")
                }
            }
        }
    }

    override fun onCreateScreen(intent: Intent): Screen {
        CarSpaces.inUse = true
        CarConnection(carContext).type.observe(this) { type ->
            val now = type == CarConnection.CONNECTION_TYPE_PROJECTION
            if (now != driving) {
                driving = now
                tell(now)
            }
        }
        main.postDelayed(still, 10 * 60_000L)
        lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onDestroy(owner: LifecycleOwner) {
                main.removeCallbacks(still)
                if (driving) tell(false)
                CarSpaces.inUse = false
                background.execute { CarSpaces.release() }
            }
        })
        return AgentsScreen(carContext, spacesSource(carContext), call = { CarCallsHolder.get(carContext).call(it) })
    }
}

/** A short word on the car's screen; a car that cannot show it goes without. */
private fun toast(carContext: CarContext, text: Int) {
    try {
        CarToast.makeText(carContext, text, CarToast.LENGTH_LONG).show()
    } catch (e: Exception) {
        Log.w(TAG, "toast: ${e.javaClass.simpleName}")
    }
}

/** Asks the phone for the microphone from the car: `close` once it is given, else where to give it. */
class MicrophoneAsk(
    private val request: (List<String>, (List<String>) -> Unit) -> Unit,
    private val tell: (Int) -> Unit,
    private val close: () -> Unit,
) {
    fun ask() = try {
        request(listOf(Manifest.permission.RECORD_AUDIO)) { granted ->
            if (Manifest.permission.RECORD_AUDIO in granted) close() else tell(R.string.escouade_car_microphone_settings)
        }
    } catch (e: Exception) {
        Log.w(TAG, "the microphone: ${e.javaClass.simpleName}")
        tell(R.string.escouade_car_microphone_settings)
    }
}

/**
 * What a touch says without the microphone's right (ESC-985): no call, what to do, and a button that asks for it. The
 * question shows on the phone (Android Auto), and Google has it asked parked alone: while driving the host does not run
 * the button (`ParkedOnlyOnClickListener`), and says why.
 */
class MicrophoneScreen(carContext: CarContext) : Screen(carContext) {
    // The title and the header action of level 1, as the list's.
    @Suppress("DEPRECATION")
    override fun onGetTemplate(): Template {
        val ask = MicrophoneAsk(
            request = { permissions, answer -> carContext.requestPermissions(permissions) { granted, _ -> answer(granted) } },
            tell = { toast(carContext, it) },
            close = { finish() },
        )
        return MessageTemplate.Builder(carContext.getString(R.string.escouade_car_microphone))
            .setTitle(carContext.getString(R.string.escouade_car_title))
            .setHeaderAction(Action.BACK)
            .addAction(
                Action.Builder()
                    .setTitle(carContext.getString(R.string.escouade_car_microphone_allow))
                    .setOnClickListener(ParkedOnlyOnClickListener.create { ask.ask() })
                    .build(),
            )
            .build()
    }
}

private val background = Executors.newSingleThreadExecutor { Thread(it, "escouade-car-list") }

/** The words of the list, from the app's resources (French and English, as CarPlay's). */
class ResourceWords(private val context: Context) : ContactWords {
    override fun state(state: CarAgentState) = context.getString(
        when (state) {
            CarAgentState.WAITING -> R.string.escouade_car_waiting
            CarAgentState.WORKING -> R.string.escouade_car_working
            CarAgentState.READY -> R.string.escouade_car_ready
        },
    )

    override fun join(parts: List<String>): String =
        parts.reduceOrNull { a, b -> context.getString(R.string.escouade_car_detail, a, b) } ?: ""

    override fun chef(what: String) = context.getString(R.string.escouade_car_chef, what)
    override val chefRole: String get() = context.getString(R.string.escouade_car_chef_role)
    override fun agents(count: Int) = context.resources.getQuantityString(R.plurals.escouade_car_agents, count, count)
    override val trialName: String get() = trialWord("escouade_car_trial")
    override val trialDetail: String get() = trialWord("escouade_car_trial_detail")

    /** The trial's words exist in the debug build alone. */
    private fun trialWord(name: String): String {
        val id = context.resources.getIdentifier(name, "string", context.packageName)
        return if (id != 0) context.getString(id) else name
    }
}


/** What the car's list shows: its lines, and whether a space has its car mode on at all. */
class CarList(val contacts: List<Contact>, val spaces: Int)

/** The list from each space's `car_agents` (CAR-1), the spaces whose car mode is on alone; the trial in debug. */
fun spacesSource(
    context: Context,
    spaces: () -> List<CarSpace> = { CarSpaces.spaces(context) },
    trial: Boolean = CarTrial.ENABLED,
): () -> CarList = {
    val open = spaces()
    val lists = open.mapNotNull { space ->
        try {
            space.id to space.car.carAgents()
        } catch (e: CarException) {
            Log.w(TAG, "car_agents: ${e.javaClass.simpleName}")
            null
        }
    }
    CarList(CarContacts.build(lists, ResourceWords(context), trial), open.size)
}


/**
 * The list of the agents, as contacts (§ 5.1), in direction B of `design/car-2-4` (ESC-836): the Overseer and the squad
 * leads in large round faces at the top, then those that wait for you, those that work and those at rest, in sections
 * of rows with their faces; touching one calls it. A car under level 8 of the Car App Library shows direction A instead:
 * the same sections in a list, the favourites first. Read again when the screen starts, then every 10 seconds while it
 * shows (as under CarPlay).
 */
class AgentsScreen(
    carContext: CarContext,
    private val source: () -> CarList,
    /** The car's level (`CarContext.carAppApiLevel`); a test sets its own. */
    private val level: () -> Int = { carContext.carAppApiLevel },
    /** Whether a touch may call: the microphone's right, read at each touch. */
    private val microphone: () -> Boolean = { CarCallsHolder.mayRecord(carContext) },
    /** The sound of the call under way is on the phone while the car connects: a line says it, then goes. */
    private val soundOnPhone: StateFlow<Boolean> = CarCallsHolder.get(carContext).soundOnPhone,
    private val call: (Contact) -> Unit,
) : Screen(carContext) {

    private var list: CarList? = null
    private val main = Handler(Looper.getMainLooper())
    private val again = Runnable { refresh() }

    /** The faces drawn, by what they show: the list is read again every 10 seconds, the faces rarely change. */
    private val faces = HashMap<Pair<Face, Int>, CarIcon>()

    init {
        lifecycle.addObserver(object : DefaultLifecycleObserver {
            private var sound: Job? = null

            override fun onStart(owner: LifecycleOwner) {
                refresh()
                sound = CoroutineScope(Dispatchers.Main).launch { soundOnPhone.drop(1).collect { invalidate() } }
            }

            override fun onStop(owner: LifecycleOwner) {
                main.removeCallbacks(again)
                sound?.cancel()
            }
        })
    }

    /** A touch: the call, or what to do for the app to be allowed the microphone. */
    private fun touched(contact: Contact) {
        if (microphone()) call(contact) else screenManager.push(MicrophoneScreen(carContext))
    }

    fun refresh() {
        main.removeCallbacks(again)
        background.execute {
            val read = try {
                source()
            } catch (e: Exception) {
                Log.w(TAG, "the list: ${e.javaClass.simpleName}")
                CarList(emptyList(), 0)
            }
            main.post {
                list = read
                invalidate()
                main.postDelayed(again, 10_000)
            }
        }
    }

    // The title and the header action of level 1 (Header needs level 7, which older cars lack).
    @Suppress("DEPRECATION")
    private fun template(): ListTemplate.Builder = ListTemplate.Builder()
        .setTitle(carContext.getString(R.string.escouade_car_title))
        .setHeaderAction(Action.APP_ICON)

    override fun onGetTemplate(): Template {
        val read = list ?: return template().setLoading(true).build()
        if (read.contacts.isEmpty()) {
            val empty = if (read.spaces == 0) R.string.escouade_car_no_space else R.string.escouade_car_empty
            return template().setSingleList(ItemList.Builder().setNoItemsMessage(carContext.getString(empty)).build()).build()
        }
        val sound = if (soundOnPhone.value) carContext.getString(R.string.escouade_car_sound_on_phone) else null
        val lines = shown(read.contacts, if (sound == null) limit() else (limit() - 1).coerceAtLeast(1))
        val groups = groups(lines)
        return if (level() >= CarAppApiLevels.LEVEL_8) favourites(groups, sound) else sections(groups, sound)
    }

    /** Direction B: a grid of the favourites, then a section of rows for each state (level 8). */
    private fun favourites(groups: Groups, sound: String?): Template {
        val b = SectionedItemTemplate.Builder()
            .setHeader(
                Header.Builder()
                    .setTitle(carContext.getString(R.string.escouade_car_title))
                    .setStartHeaderAction(Action.APP_ICON)
                    .build(),
            )
        if (sound != null) b.addSection(RowSection.Builder().setItems(listOf(Row.Builder().setTitle(sound).build())).build())
        if (groups.head.isNotEmpty()) {
            b.addSection(
                GridSection.Builder()
                    .setItems(groups.head.map(::gridItem))
                    .setItemSize(GridSection.ITEM_SIZE_LARGE)
                    .setItemImageShape(GridSection.ITEM_IMAGE_SHAPE_CIRCLE)
                    .build(),
            )
        }
        groups.titled(carContext).forEach { (title, rows) ->
            val s = RowSection.Builder().setItems(rows.map(::row))
            if (title != null) s.setTitle(title)
            b.addSection(s.build())
        }
        return b.build()
    }

    /** Direction A, for a car under level 8: the same sections in a list, the favourites first as rows. */
    private fun sections(groups: Groups, sound: String?): Template {
        val t = template()
        if (sound != null) {
            val line = ItemList.Builder().addItem(Row.Builder().setTitle(sound).build()).build()
            t.addSectionedList(SectionedItemList.create(line, carContext.getString(R.string.escouade_car_call)))
        }
        val all = buildList {
            if (groups.head.isNotEmpty()) add(carContext.getString(R.string.escouade_car_head) to groups.head)
            addAll(groups.titled(carContext))
        }
        // A list without a title (the spaces' counts, the trial) joins the section before it: a section needs one.
        val merged = mutableListOf<Pair<String, List<Contact>>>()
        all.forEach { (title, rows) ->
            if (title == null && merged.isNotEmpty()) {
                val (t0, r0) = merged.removeAt(merged.size - 1)
                merged += t0 to (r0 + rows)
            } else {
                merged += (title ?: carContext.getString(R.string.escouade_car_title)) to rows
            }
        }
        merged.forEach { (title, rows) ->
            val items = ItemList.Builder()
            rows.forEach { items.addItem(row(it)) }
            t.addSectionedList(SectionedItemList.create(items.build(), title))
        }
        return t.build()
    }

    private fun icon(face: Face, size: Int, badge: Boolean): CarIcon = faces.getOrPut(face to (if (badge) size else -size)) {
        CarIcon.Builder(IconCompat.createWithBitmap(CarFaces.draw(face, size, badge))).build()
    }

    /** A row: its face with the state's dot, its name (and shorter ones), its text with the state's word in colour. */
    private fun row(contact: Contact): Row {
        val title = CarText.Builder(contact.name).apply { contact.shorter.forEach { addVariant(it) } }.build()
        val row = Row.Builder().setTitle(title).addText(text(contact))
        contact.face?.let { row.setImage(icon(it, ROW_PX, badge = true), Row.IMAGE_TYPE_LARGE) }
        if (contact.callable) row.setOnClickListener { touched(contact) }
        return row.build()
    }

    /** A favourite: its large round face, the host's dot for its state (`Badge`), its name and its state (« Chef · prêt »). */
    private fun gridItem(contact: Contact): GridItem {
        val face = contact.face!!
        val item = GridItem.Builder().setTitle(contact.gridName).setText(contact.gridText ?: contact.stateWord ?: contact.detail)
        val dot = badgeColor(contact.state)
        if (dot != null) {
            item.setImage(icon(face, GRID_PX, badge = false), Badge.Builder().setHasDot(true).setBackgroundColor(dot).build())
        } else {
            item.setImage(icon(face, GRID_PX, badge = false))
        }
        if (contact.callable) item.setOnClickListener { touched(contact) }
        return item.build()
    }

    /** How many lines this car's list holds: 12 at most, fewer if the car says so (`ConstraintManager`, level 2). */
    private fun limit(): Int = try {
        if (level() >= CarAppApiLevels.LEVEL_2) {
            carContext.getCarService(ConstraintManager::class.java)
                .getContentLimit(ConstraintManager.CONTENT_LIMIT_TYPE_LIST)
                .coerceIn(1, CarContacts.MAX)
        } else {
            CarContacts.MAX
        }
    } catch (e: Exception) {
        CarContacts.MAX
    }

    /** The lines of the list by section: the favourites, those that wait, work, rest, and the rest (counts, trial). */
    class Groups(
        val head: List<Contact>,
        val waiting: List<Contact>,
        val working: List<Contact>,
        val ready: List<Contact>,
        val others: List<Contact>,
    ) {
        /** The sections of rows, their titles with their counts (« T'attendent · 2 »); the others without a title. */
        fun titled(context: Context): List<Pair<String?, List<Contact>>> = listOfNotNull(
            waiting.takeIf { it.isNotEmpty() }?.let { context.getString(R.string.escouade_car_section_waiting, it.size) to it },
            working.takeIf { it.isNotEmpty() }?.let { context.getString(R.string.escouade_car_section_working, it.size) to it },
            ready.takeIf { it.isNotEmpty() }?.let { context.getString(R.string.escouade_car_section_ready, it.size) to it },
            others.takeIf { it.isNotEmpty() }?.let { null to it },
        )
    }

    companion object {
        /** The faces' size in pixels: a large row image, a large grid item (the host scales them down to its own). */
        const val ROW_PX = 144
        const val GRID_PX = 256

        /** The first `limit` lines, the most useful first (the list's order); the trial line kept last. */
        fun shown(contacts: List<Contact>, limit: Int): List<Contact> {
            if (contacts.size <= limit) return contacts
            val trial = contacts.lastOrNull()?.takeIf { it.trial }
            val room = if (trial != null) limit - 1 else limit
            return contacts.filterNot { it.trial }.take(room.coerceAtLeast(0)) + listOfNotNull(trial)
        }

        fun groups(lines: List<Contact>): Groups {
            val (head, rest) = lines.partition { it.favourite }
            val people = rest.filter { it.face != null }
            return Groups(
                head = head,
                waiting = people.filter { it.state == CarAgentState.WAITING },
                working = people.filter { it.state == CarAgentState.WORKING },
                ready = people.filter { it.state == CarAgentState.READY },
                others = rest.filter { it.face == null },
            )
        }

        /** The host's standard colours for a state (a colour of the app's own is not allowed in a row's text). */
        fun badgeColor(state: CarAgentState?): CarColor? = when (state) {
            CarAgentState.WAITING -> CarColor.YELLOW
            CarAgentState.WORKING -> CarColor.GREEN
            else -> null
        }

        /** A line's text, the word of its state in its standard colour (`ForegroundCarColorSpan`, allowed in a row's text). */
        fun text(contact: Contact): CharSequence {
            val word = contact.stateWord ?: return contact.detail
            val color = badgeColor(contact.state) ?: return contact.detail
            val at = contact.detail.lastIndexOf(word)
            if (at < 0) return contact.detail
            return SpannableString(contact.detail).apply {
                setSpan(ForegroundCarColorSpan.create(color), at, at + word.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
    }
}
