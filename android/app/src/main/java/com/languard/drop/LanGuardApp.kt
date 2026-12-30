package com.languard.drop

import android.app.Application
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.atomic.AtomicBoolean

class LanGuardApp : Application() {
    val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    lateinit var settingsStore: SettingsStore
        private set
    lateinit var discovery: LanDiscoveryEngine
        private set
    lateinit var fileDrop: FileDropEngine
        private set
    lateinit var selfShare: SelfShareServer
        private set

    private val enginesStarted = AtomicBoolean(false)

    private val _isForeground = MutableStateFlow(false)
    val isForeground: StateFlow<Boolean> = _isForeground.asStateFlow()

    private val _exitRequested = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    val exitRequested: SharedFlow<Unit> = _exitRequested.asSharedFlow()

    override fun onCreate() {
        super.onCreate()
        settingsStore = SettingsStore(this)
        LanTlsManager.getOrInit(this)
        discovery = LanDiscoveryEngine(
            context = this,
            scope = appScope,
            deviceNameProvider = { settingsStore.current.deviceName },
            tlsPortProvider = { if (LanTlsManager.fingerprint != null) LanTlsManager.TLS_DROP_PORT else null },
            certFingerprintProvider = { LanTlsManager.fingerprint }
        )
        fileDrop = FileDropEngine(
            context = this,
            scope = appScope,
            settingsStore = settingsStore,
            peerLookup = { ip -> discovery.peers.value.firstOrNull { it.ip == ip.trim() } }
        )
        discovery.onTransferControl = { senderIp, tid, act -> fileDrop.onPeerControl(senderIp, tid, act) }
        fileDrop.sendControlCallback = { ip, tid, act -> discovery.sendTransferControl(ip, tid, act) }
        selfShare = SelfShareServer(this, appScope)
    }

    fun ensureEnginesStarted() {
        if (enginesStarted.compareAndSet(false, true)) {
            discovery.start()
            fileDrop.startServer()
        }
    }

    fun setForeground(foreground: Boolean) {
        _isForeground.value = foreground
    }

    fun shutdownAll() {
        enginesStarted.set(false)
        discovery.stop()
        fileDrop.stopServer()
        selfShare.stop()
        _exitRequested.tryEmit(Unit)
    }
}
