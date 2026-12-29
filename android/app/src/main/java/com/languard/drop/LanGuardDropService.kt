package com.languard.drop

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

class LanGuardDropService : Service() {
    companion object {
        const val CHANNEL_STATUS = "languard_status"
        const val CHANNEL_INCOMING = "languard_incoming"
        const val STATUS_NOTIF_ID = 4545
        const val INCOMING_NOTIF_ID = 4546

        const val ACTION_START = "com.languard.drop.ACTION_START"
        const val ACTION_EXIT = "com.languard.drop.ACTION_EXIT"
        const val ACTION_ALLOW_INCOMING = "com.languard.drop.ACTION_ALLOW_INCOMING"
        const val ACTION_REJECT_INCOMING = "com.languard.drop.ACTION_REJECT_INCOMING"
        const val EXTRA_TRANSFER_ID = "transfer_id"

        fun start(context: Context) {
            val intent = Intent(context, LanGuardDropService::class.java).apply {
                action = ACTION_START
            }
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            } catch (_: Exception) {
            }
        }

        fun stopAndExit(context: Context) {
            val intent = Intent(context, LanGuardDropService::class.java).apply {
                action = ACTION_EXIT
            }
            try {
                context.startService(intent)
            } catch (_: Exception) {
            }
        }
    }

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var statusJob: Job? = null
    private var incomingJob: Job? = null
    private var lastStatusUpdateMs = 0L
    private var lastNotifiedIncomingId: String? = null

    private val app: LanGuardApp
        get() = application as LanGuardApp

    private val notifManager: NotificationManager
        get() = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        createChannels()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_EXIT -> {
                performFullExit()
                return START_NOT_STICKY
            }
            ACTION_ALLOW_INCOMING -> {
                val id = intent.getStringExtra(EXTRA_TRANSFER_ID)
                if (!id.isNullOrBlank()) {
                    app.fileDrop.respondToIncoming(id, accept = true, trustSender5Min = false)
                }
                notifManager.cancel(INCOMING_NOTIF_ID)
                lastNotifiedIncomingId = null
                return START_STICKY
            }
            ACTION_REJECT_INCOMING -> {
                val id = intent.getStringExtra(EXTRA_TRANSFER_ID)
                if (!id.isNullOrBlank()) {
                    app.fileDrop.respondToIncoming(id, accept = false, trustSender5Min = false)
                }
                notifManager.cancel(INCOMING_NOTIF_ID)
                lastNotifiedIncomingId = null
                return START_STICKY
            }
            else -> {
                app.ensureEnginesStarted()
                val initialNotif = buildStatusNotification(
                    localIp = app.discovery.localIp.value,
                    deviceName = app.settingsStore.current.deviceName,
                    transfers = app.fileDrop.transfers.value
                )
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    startForeground(
                        STATUS_NOTIF_ID,
                        initialNotif,
                        ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                    )
                } else {
                    startForeground(STATUS_NOTIF_ID, initialNotif)
                }
                startCollectors()
                return START_STICKY
            }
        }
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // User swiped LanGuard Drop away from Recents: fully close, remove notification, stop LAN broadcast
        performFullExit()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        statusJob?.cancel()
        incomingJob?.cancel()
        serviceScope.cancel()
        super.onDestroy()
    }

    private fun performFullExit() {
        statusJob?.cancel()
        incomingJob?.cancel()
        notifManager.cancel(INCOMING_NOTIF_ID)
        notifManager.cancel(STATUS_NOTIF_ID)
        app.shutdownAll()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf()
    }

    private fun createChannels() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val statusChannel = NotificationChannel(
                CHANNEL_STATUS,
                "LanGuard Transfer Status",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Live transfer speed, ETA, files sent/received, and quick Exit control"
                setShowBadge(false)
            }
            val incomingChannel = NotificationChannel(
                CHANNEL_INCOMING,
                "Incoming LAN Transfers",
                NotificationManager.IMPORTANCE_HIGH
            ).apply {
                description = "Allow or reject incoming file transfers while LanGuard is in the background"
                enableVibration(true)
            }
            notifManager.createNotificationChannel(statusChannel)
            notifManager.createNotificationChannel(incomingChannel)
        }
    }

    private fun startCollectors() {
        if (statusJob == null) {
            statusJob = serviceScope.launch {
                combine(
                    app.discovery.localIp,
                    app.settingsStore.settings,
                    app.fileDrop.transfers
                ) { ip, settings, transfers ->
                    Triple(ip, settings.deviceName, transfers)
                }.collect { (ip, deviceName, transfers) ->
                    val now = System.currentTimeMillis()
                    val hasActive = transfers.any {
                        it.status == "transferring" || it.status == "connecting"
                    }
                    // Throttle rapid progress updates to ~450ms so Android doesn't rate-limit the notification
                    if (!hasActive || now - lastStatusUpdateMs >= 450L) {
                        lastStatusUpdateMs = now
                        notifManager.notify(
                            STATUS_NOTIF_ID,
                            buildStatusNotification(ip, deviceName, transfers)
                        )
                    }
                }
            }
        }

        if (incomingJob == null) {
            incomingJob = serviceScope.launch {
                combine(
                    app.fileDrop.pendingIncoming,
                    app.isForeground
                ) { pending, foreground ->
                    pending.firstOrNull() to foreground
                }.collect { (req, foreground) ->
                    if (req == null || foreground) {
                        if (lastNotifiedIncomingId != null) {
                            notifManager.cancel(INCOMING_NOTIF_ID)
                            lastNotifiedIncomingId = null
                        }
                    } else if (lastNotifiedIncomingId != req.transferId) {
                        lastNotifiedIncomingId = req.transferId
                        notifManager.notify(INCOMING_NOTIF_ID, buildIncomingNotification(req))
                    }
                }
            }
        }
    }

    private fun immutablePiFlag(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0

    private fun openAppPendingIntent(): PendingIntent {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        return PendingIntent.getActivity(
            this,
            100,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or immutablePiFlag()
        )
    }

    private fun exitPendingIntent(): PendingIntent {
        val exitIntent = Intent(this, LanGuardDropService::class.java).apply {
            action = ACTION_EXIT
        }
        return PendingIntent.getService(
            this,
            101,
            exitIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or immutablePiFlag()
        )
    }

    private fun buildStatusNotification(
        localIp: String,
        deviceName: String,
        transfers: List<TransferItem>
    ): Notification {
        val sentFiles = transfers.count { !it.isText && it.direction == "send" && it.status == "completed" }
        val recvFiles = transfers.count { !it.isText && it.direction == "receive" && it.status == "completed" }
        val active = transfers.firstOrNull {
            !it.isText && (it.status == "transferring" || it.status == "connecting")
        }

        val builder = NotificationCompat.Builder(this, CHANNEL_STATUS)
            .setSmallIcon(R.drawable.ic_stat_languard)
            .setColor(0xFF10B981.toInt())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openAppPendingIntent())
            .addAction(0, "Exit", exitPendingIntent())

        if (active != null) {
            val pct = if (active.totalBytes > 0L) {
                ((active.bytesTransferred * 100L) / active.totalBytes).toInt().coerceIn(0, 100)
            } else 0
            val speed = formatSpeed(active.speedBps)
            val eta = formatEta(active.etaSecs)
            val dirLabel = if (active.direction == "receive") "Receiving" else "Sending"
            val title = buildString {
                append(dirLabel)
                if (speed.isNotEmpty()) append(" • $speed")
                if (eta.isNotEmpty()) append(" • $eta")
            }
            val body = "Sent: $sentFiles • Received: $recvFiles • ${active.filename}"
            builder
                .setContentTitle(title)
                .setContentText(body)
                .setSubText("$pct%")
                .setProgress(100, pct, active.totalBytes <= 0L)
        } else {
            val stats = if (sentFiles > 0 || recvFiles > 0) {
                "Sent: $sentFiles • Received: $recvFiles • $localIp"
            } else {
                "Ready on $localIp • $deviceName"
            }
            builder
                .setContentTitle("LanGuard Drop • Active on LAN")
                .setContentText(stats)
                .setProgress(0, 0, false)
        }

        return builder.build()
    }

    private fun buildIncomingNotification(req: PendingIncomingTransfer): Notification {
        val allowIntent = Intent(this, LanGuardDropService::class.java).apply {
            action = ACTION_ALLOW_INCOMING
            putExtra(EXTRA_TRANSFER_ID, req.transferId)
        }
        val rejectIntent = Intent(this, LanGuardDropService::class.java).apply {
            action = ACTION_REJECT_INCOMING
            putExtra(EXTRA_TRANSFER_ID, req.transferId)
        }
        val allowPi = PendingIntent.getService(
            this,
            201,
            allowIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or immutablePiFlag()
        )
        val rejectPi = PendingIntent.getService(
            this,
            202,
            rejectIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or immutablePiFlag()
        )

        val title = if ((req.batchTotal ?: 1L) > 1L) {
            "Incoming Batch (${req.batchTotal} files) from ${req.senderName}"
        } else {
            "Incoming from ${req.senderName}"
        }
        val body = buildString {
            append(req.filename)
            append(" (${formatBytes(req.totalBytes)})")
            if (req.isFolder) append(" • Folder (${req.fileCount} files)")
        }

        return NotificationCompat.Builder(this, CHANNEL_INCOMING)
            .setSmallIcon(R.drawable.ic_stat_languard)
            .setColor(0xFF10B981.toInt())
            .setContentTitle(title)
            .setContentText(body)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setAutoCancel(true)
            .setContentIntent(openAppPendingIntent())
            .addAction(0, "Allow", allowPi)
            .addAction(0, "Reject", rejectPi)
            .build()
    }
}
