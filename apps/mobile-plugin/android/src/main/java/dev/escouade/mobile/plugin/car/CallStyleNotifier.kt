package dev.escouade.mobile.plugin.car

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
 * that says **the agent's name alone** (no project, no message, no state) and nothing on the lock screen
 * (`VISIBILITY_SECRET`, no public version). It carries the call's foreground service (`phoneCall`), which keeps the
 * call's sound alive while the phone's screen is off. Its only action hangs up.
 */
class CallStyleNotifier(private val context: Context) : CallNotifier {
    override fun show(contact: Contact) {
        val face = contact.face?.let { CarFaces.draw(it, ICON_PX, badge = false) }
        val notification = build(context, contact.name, face)
        latest = notification
        ContextCompat.startForegroundService(context, Intent(context, CarCallService::class.java))
    }

    override fun cancel() {
        latest = null
        context.stopService(Intent(context, CarCallService::class.java))
        NotificationManagerCompat.from(context).cancel(ID)
    }

    companion object {
        const val CHANNEL = "escouade-car-calls"
        const val ID = 7270

        /** The face's size on the call's screen. */
        const val ICON_PX = 256

        /** The notification the service shows; null once the call ended. */
        @Volatile var latest: Notification? = null

        fun build(context: Context, name: String, face: Bitmap? = null): Notification {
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

/** The call's foreground service: it shows the call's notification while the call lasts. */
class CarCallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notification = CallStyleNotifier.latest ?: run {
            stopSelf()
            return START_NOT_STICKY
        }
        val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL else 0
        ServiceCompat.startForeground(this, CallStyleNotifier.ID, notification, type)
        return START_NOT_STICKY
    }
}

/** The notification's « Hang up »: ends the call on both sides. */
class HangUpReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        CarCallsHolder.get(context).hangUp()
    }
}
