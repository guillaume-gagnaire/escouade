package dev.escouade.mobile.plugin.car

import android.annotation.SuppressLint
import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.IconCompat
import dev.escouade.mobile.plugin.R

/**
 * The call's notification (`docs/CAR.md` § 2.2, C3): a `CallStyle` of an ongoing call, posted as the call is added,
 * that says **the agent's name alone** (no project, no message, no state; only where the sound is, [sound]) and nothing on the lock screen
 * (`VISIBILITY_SECRET`, no public version). It carries the call's foreground service (`phoneCall`), which keeps the
 * call's sound alive while the phone's screen is off. Its only action hangs up.
 */
class CallStyleNotifier(private val context: Context) : CallNotifier {
    private fun notification(contact: Contact, onPhone: Boolean): Notification = build(
        context,
        contact.name,
        contact.face?.let { CarFaces.draw(it, ICON_PX, badge = false) },
        if (onPhone) context.getString(R.string.escouade_car_sound_on_phone) else null,
    )

    override fun show(contact: Contact) {
        val notification = notification(contact, onPhone = false)
        synchronized(turn) {
            latest = notification
            starts++
            try {
                ContextCompat.startForegroundService(context, Intent(context, CarCallService::class.java))
            } catch (e: Exception) {
                starts--
                latest = null
                throw e
            }
        }
    }

    @SuppressLint("MissingPermission") // a call's notification is shown without POST_NOTIFICATIONS
    override fun sound(contact: Contact, onPhone: Boolean) {
        val notification = notification(contact, onPhone)
        synchronized(turn) {
            if (latest == null) return
            latest = notification
            // Android refuses a CallStyle out of a foreground service: one that is not foreground yet shows it itself.
            if (starts == 0) NotificationManagerCompat.from(context).notify(ID, notification)
        }
    }

    override fun cancel() {
        synchronized(turn) {
            latest = null
            // A start asked and not served yet: stopping the service now would have Android kill the app
            // (« did not then call Service.startForeground() »). The service stops by itself once served.
            if (starts == 0) context.stopService(Intent(context, CarCallService::class.java))
        }
        NotificationManagerCompat.from(context).cancel(ID)
    }

    companion object {
        const val CHANNEL = "escouade-car-calls"
        const val ID = 7270

        /** The face's size on the call's screen. */
        const val ICON_PX = 256

        /** The notification the service shows; null once the call ended. */
        @Volatile var latest: Notification? = null
            private set

        private val turn = Any()

        /** The starts asked of the service (`startForegroundService`) that it has not served by `startForeground` yet. */
        private var starts = 0

        /** The service went foreground for one start; whether a call still goes on. */
        internal fun served(): Boolean = synchronized(turn) {
            if (starts > 0) starts--
            latest != null
        }

        fun build(context: Context, name: String, face: Bitmap? = null, sound: String? = null): Notification {
            NotificationManagerCompat.from(context).createNotificationChannel(
                NotificationChannelCompat.Builder(CHANNEL, NotificationManagerCompat.IMPORTANCE_DEFAULT)
                    .setName(context.getString(R.string.escouade_car_channel))
                    .setSound(null, null)
                    .setVibrationEnabled(false)
                    .setLightsEnabled(false)
                    .setShowBadge(false)
                    .build(),
            )
            val hangUp = PendingIntent.getBroadcast(
                context,
                0,
                Intent(context, HangUpReceiver::class.java).setPackage(context.packageName),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            // The agent's face is the call's icon on Android Auto's call screen; no face, Android Auto's own.
            val agent = Person.Builder()
                .setName(name)
                .setImportant(true)
                .apply { face?.let { setIcon(IconCompat.createWithBitmap(it)) } }
                .build()
            val open = context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
                PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            }
            return NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(android.R.drawable.sym_action_call)
                .setStyle(NotificationCompat.CallStyle.forOngoingCall(agent, hangUp))
                .setContentText(sound) // null: CallStyle's own words (« Ongoing call »)
                .setCategory(NotificationCompat.CATEGORY_CALL)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setSilent(true)
                .setVisibility(NotificationCompat.VISIBILITY_SECRET)
                .setContentIntent(open)
                .build()
        }
    }
}

/**
 * The call's foreground service: it shows the call's notification while the call lasts. It **always** goes foreground
 * first, even for a call that ended before it started (ESC-985): Android kills the app of a service started by
 * `startForegroundService` that stops without `startForeground`.
 */
class CarCallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notification = CallStyleNotifier.latest ?: CallStyleNotifier.build(this, getString(R.string.escouade_car_title))
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL else 0
        ServiceCompat.startForeground(this, CallStyleNotifier.ID, notification, type)
        if (!CallStyleNotifier.served()) {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            stopSelf(startId) // not if a newer start is under way
        }
        return START_NOT_STICKY
    }
}

/** The notification's « Hang up »: ends the call on both sides. */
class HangUpReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        CarCallsHolder.get(context).hangUp()
    }
}
