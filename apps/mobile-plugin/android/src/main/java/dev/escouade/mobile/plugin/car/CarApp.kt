package dev.escouade.mobile.plugin.car

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.database.Cursor
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.car.app.CarAppService
import androidx.car.app.CarContext
import androidx.car.app.Screen
import androidx.car.app.Session
import androidx.car.app.connection.CarConnection
import androidx.car.app.constraints.ConstraintManager
import androidx.car.app.versioning.CarAppApiLevels
import androidx.car.app.model.Action
import androidx.car.app.model.ItemList
import androidx.car.app.model.ListTemplate
import androidx.car.app.model.Row
import androidx.car.app.model.Template
import androidx.car.app.validation.HostValidator
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import dev.escouade.mobile.plugin.CarSpace
import dev.escouade.mobile.plugin.CarSpaces
import dev.escouade.mobile.plugin.R
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import uniffi.escouade_mobile.CarException

private const val TAG = "EscouadeCar"

/** The process's calls: one at a time, whatever surface started them. */
object CarCallsHolder {
    @Volatile private var calls: CarCalls? = null

    fun get(context: Context): CarCalls = calls ?: synchronized(this) {
        calls ?: run {
            val app = context.applicationContext
            CarCalls(
                telecom = CoreTelecom(app),
                notifier = CallStyleNotifier(app),
                audio = { contact -> audio(app, contact) },
                scope = CoroutineScope(SupervisorJob() + Dispatchers.Default),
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
        return AgentsScreen(carContext, spacesSource(carContext)) { CarCallsHolder.get(carContext).call(it) }
    }
}

private val background = Executors.newSingleThreadExecutor { Thread(it, "escouade-car-list") }

/** The words of the list, from the app's resources (French and English, as CarPlay's). */
class ResourceWords(private val context: Context) : ContactWords {
    private fun with(project: String?, state: Int): String {
        val s = context.getString(state)
        return if (project.isNullOrBlank()) s else context.getString(R.string.escouade_car_detail, project, s)
    }

    override fun waiting(project: String?) = with(project, R.string.escouade_car_waiting)
    override fun working(project: String?) = with(project, R.string.escouade_car_working)
    override fun ready(project: String?) = with(project, R.string.escouade_car_ready)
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
 * The list of the agents that run, as contacts (§ 5.1): a name, a project, a state; touching a line calls it. Read
 * again when the screen starts, then every 10 seconds while it shows (as under CarPlay).
 */
class AgentsScreen(
    carContext: CarContext,
    private val source: () -> CarList,
    private val call: (Contact) -> Unit,
) : Screen(carContext) {
    private var list: CarList? = null
    private val main = Handler(Looper.getMainLooper())
    private val again = Runnable { refresh() }

    init {
        lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) = refresh()
            override fun onStop(owner: LifecycleOwner) = main.removeCallbacks(again)
        })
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
        val items = ItemList.Builder()
        if (read.contacts.isEmpty()) {
            val empty = if (read.spaces == 0) R.string.escouade_car_no_space else R.string.escouade_car_empty
            items.setNoItemsMessage(carContext.getString(empty))
        }
        shown(read.contacts, limit()).forEach { contact ->
            val row = Row.Builder().setTitle(contact.name).addText(contact.detail)
            if (contact.callable) row.setOnClickListener { call(contact) }
            items.addItem(row.build())
        }
        return template().setSingleList(items.build()).build()
    }

    /** How many lines this car's list holds: 12 at most, fewer if the car says so (`ConstraintManager`, level 2). */
    private fun limit(): Int = try {
        if (carContext.carAppApiLevel >= CarAppApiLevels.LEVEL_2) {
            carContext.getCarService(ConstraintManager::class.java)
                .getContentLimit(ConstraintManager.CONTENT_LIMIT_TYPE_LIST)
                .coerceIn(1, CarContacts.MAX)
        } else {
            CarContacts.MAX
        }
    } catch (e: Exception) {
        CarContacts.MAX
    }

    companion object {
        /** The first `limit` lines, the most useful first (the list's order); the trial line kept last. */
        fun shown(contacts: List<Contact>, limit: Int): List<Contact> {
            if (contacts.size <= limit) return contacts
            val trial = contacts.lastOrNull()?.takeIf { it.trial }
            val room = if (trial != null) limit - 1 else limit
            return contacts.filterNot { it.trial }.take(room.coerceAtLeast(0)) + listOfNotNull(trial)
        }
    }
}
