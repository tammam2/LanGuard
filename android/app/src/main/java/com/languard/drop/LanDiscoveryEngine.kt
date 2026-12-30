package com.languard.drop

import android.content.Context
import android.net.wifi.WifiManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

class LanDiscoveryEngine(
    private val context: Context,
    private val scope: CoroutineScope,
    private val deviceNameProvider: () -> String,
    private val tlsPortProvider: () -> Int? = { null },
    private val certFingerprintProvider: () -> String? = { null }
) {
    companion object {
        const val DISCOVERY_PORT = 45454
        const val PING_PORT = 45455
        private const val REBIND_RETRY_MS = 1_500L
        private const val ECHO_COOLDOWN_MS = 5_000L
    }

    val peerId: String = UUID.randomUUID().toString()

    var onTransferControl: ((senderIp: String, transferId: String, action: String) -> Unit)? = null

    private val _localIp = MutableStateFlow("Detecting...")
    val localIp: StateFlow<String> = _localIp.asStateFlow()

    private val _peers = MutableStateFlow<List<PeerDevice>>(emptyList())
    val peers: StateFlow<List<PeerDevice>> = _peers.asStateFlow()

    private val peerMap = ConcurrentHashMap<String, PeerDevice>()
    private val lastEchoedMs = ConcurrentHashMap<String, Long>()
    private val pendingPings = ConcurrentHashMap<Long, Long>() // seq -> sentMs
    private var seqCounter = 1L

    private var discoverySocket: DatagramSocket? = null
    private var pingSocket: DatagramSocket? = null
    private var multicastLock: WifiManager.MulticastLock? = null
    private val jobs = mutableListOf<Job>()

    data class LanInterfaceInfo(val ip: String, val broadcast: InetAddress?)

    fun detectLanInterface(): LanInterfaceInfo {
        val candidates = mutableListOf<Pair<Int, LanInterfaceInfo>>()
        try {
            val ifaces = NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
            for (iface in ifaces) {
                if (!iface.isUp || iface.isLoopback) continue
                val name = iface.name.lowercase()
                if (name.startsWith("tun") || name.startsWith("ppp") || name.startsWith("rmnet") || name.startsWith("ccmni")) {
                    continue
                }
                val priority = when {
                    name.startsWith("wlan") || name.startsWith("ap") || name.startsWith("swlan") -> 0
                    name.startsWith("eth") || name.startsWith("rndis") -> 1
                    else -> 2
                }
                for (ifAddr in iface.interfaceAddresses) {
                    val addr = ifAddr.address
                    if (addr is Inet4Address && !addr.isLoopbackAddress) {
                        val ip = addr.hostAddress ?: continue
                        candidates.add(priority to LanInterfaceInfo(ip, ifAddr.broadcast))
                    }
                }
            }
        } catch (_: Exception) {
        }
        val best = candidates.minByOrNull { it.first }?.second
        val info = best ?: LanInterfaceInfo("No Wi-Fi LAN", null)
        _localIp.value = info.ip
        return info
    }

    fun start() {
        stop()
        try {
            val wm = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            multicastLock = wm?.createMulticastLock("LanGuardDropLock")?.apply {
                setReferenceCounted(false)
                acquire()
            }
        } catch (_: Exception) {
        }

        detectLanInterface()

        // 1. Resilient Discovery Listener on UDP 45454 with auto-rebind & unicast echo
        jobs += scope.launch(Dispatchers.IO) {
            while (isActive) {
                var sock: DatagramSocket? = null
                try {
                    sock = DatagramSocket(null).apply {
                        reuseAddress = true
                        broadcast = true
                        bind(InetSocketAddress(DISCOVERY_PORT))
                    }
                    discoverySocket = sock
                    val buf = ByteArray(4096)
                    while (isActive && !sock.isClosed) {
                        val pkt = DatagramPacket(buf, buf.size)
                        sock.receive(pkt)
                        handleDiscoveryPacket(pkt)
                    }
                } catch (_: Exception) {
                    detectLanInterface()
                } finally {
                    try { sock?.close() } catch (_: Exception) {}
                    if (discoverySocket === sock) discoverySocket = null
                }
                if (isActive) delay(REBIND_RETRY_MS)
            }
        }

        // 2. Discovery Broadcaster every 2 seconds + stale cleanup
        jobs += scope.launch(Dispatchers.IO) {
            while (isActive) {
                sendBeaconOnce()
                pruneStalePeers()
                delay(2000)
            }
        }

        // 3. Resilient Ping Listener & Responder on UDP 45455 with auto-rebind
        jobs += scope.launch(Dispatchers.IO) {
            while (isActive) {
                var sock: DatagramSocket? = null
                try {
                    sock = DatagramSocket(null).apply {
                        reuseAddress = true
                        bind(InetSocketAddress(PING_PORT))
                    }
                    pingSocket = sock
                    val buf = ByteArray(1024)
                    while (isActive && !sock.isClosed) {
                        val pkt = DatagramPacket(buf, buf.size)
                        sock.receive(pkt)
                        handlePingPacket(sock, pkt)
                    }
                } catch (_: Exception) {
                } finally {
                    try { sock?.close() } catch (_: Exception) {}
                    if (pingSocket === sock) pingSocket = null
                }
                if (isActive) delay(REBIND_RETRY_MS)
            }
        }

        // 4. Periodic ping to known peers every 3 seconds
        jobs += scope.launch(Dispatchers.IO) {
            while (isActive) {
                delay(3000)
                val sock = pingSocket ?: continue
                if (sock.isClosed) continue
                for (peer in peerMap.values) {
                    try {
                        val seq = seqCounter++
                        val now = System.currentTimeMillis()
                        pendingPings[seq] = now
                        val payload = JSONObject().put("kind", "req").put("peer_id", peerId)
                            .put("seq", seq).put("sent_ms", now).toString().toByteArray(Charsets.UTF_8)
                        val addr = InetAddress.getByName(peer.ip)
                        sock.send(DatagramPacket(payload, payload.size, addr, PING_PORT))
                    } catch (_: Exception) {
                    }
                }
            }
        }
    }

    private fun handleDiscoveryPacket(pkt: DatagramPacket) {
        val text = String(pkt.data, 0, pkt.length, Charsets.UTF_8)
        val senderIp = pkt.address.hostAddress ?: return
        try {
            val obj = JSONObject(text)
            if (obj.optString("kind", "") == "xfer_ctrl") {
                val tid = obj.optString("transfer_id", "")
                val act = obj.optString("action", "")
                if (tid.isNotEmpty() && act.isNotEmpty()) {
                    onTransferControl?.invoke(senderIp, tid, act)
                }
                return
            }
            val remoteId = obj.optString("peer_id", "")
            if (remoteId.isEmpty() || remoteId == peerId) return
            val username = obj.optString("username", senderIp)
            val hostname = obj.optString("hostname", "LAN Device")
            val rawDeviceType = obj.optString("device_type", "")
            val deviceType = rawDeviceType.takeIf { it.isNotBlank() }
                ?: if (hostname.equals("Android", ignoreCase = true)) "phone" else "desktop"
            val tlsPort = if (obj.has("tls_port") && !obj.isNull("tls_port")) {
                obj.optInt("tls_port", 0).takeIf { it in 1..65535 }
            } else null
            val certFp = obj.optString("cert_fingerprint", "").lowercase().takeIf { it.length == 64 }

            val now = System.currentTimeMillis()
            val existing = peerMap[remoteId]
            peerMap[remoteId] = PeerDevice(
                peerId = remoteId,
                username = username,
                hostname = hostname,
                ip = senderIp,
                pingMs = existing?.pingMs,
                lastSeenMs = now,
                deviceType = deviceType,
                tlsPort = tlsPort,
                certFingerprint = certFp
            )
            publishPeers()

            val lastEcho = lastEchoedMs[remoteId] ?: 0L
            if (existing == null || now - lastEcho >= ECHO_COOLDOWN_MS) {
                lastEchoedMs[remoteId] = now
                sendUnicastBeacon(pkt.address)
            }
        } catch (_: Exception) {
        }
    }

    private fun handlePingPacket(sock: DatagramSocket, pkt: DatagramPacket) {
        val text = String(pkt.data, 0, pkt.length, Charsets.UTF_8)
        try {
            val obj = JSONObject(text)
            val kind = obj.optString("kind", "")
            val remoteId = obj.optString("peer_id", "")
            val seq = obj.optLong("seq", 0L)
            val sentMs = obj.optLong("sent_ms", 0L)
            if (kind == "req" && remoteId != peerId) {
                val reply = JSONObject().put("kind", "res").put("peer_id", peerId)
                    .put("seq", seq).put("sent_ms", sentMs).toString().toByteArray(Charsets.UTF_8)
                sock.send(DatagramPacket(reply, reply.size, pkt.address, pkt.port))
            } else if (kind == "res" && remoteId != peerId) {
                val start = pendingPings.remove(seq) ?: sentMs
                val rtt = (System.currentTimeMillis() - start).coerceAtLeast(1L)
                peerMap[remoteId]?.let { existing ->
                    peerMap[remoteId] = existing.copy(pingMs = rtt, lastSeenMs = System.currentTimeMillis())
                    publishPeers()
                }
            }
        } catch (_: Exception) {
        }
    }

    fun sendTransferControl(peerIp: String, transferId: String, action: String) {
        if (peerIp.isBlank()) return
        scope.launch(Dispatchers.IO) {
            try {
                val payload = JSONObject().put("kind", "xfer_ctrl").put("transfer_id", transferId)
                    .put("action", action).toString().toByteArray(Charsets.UTF_8)
                val addr = InetAddress.getByName(peerIp.trim())
                DatagramSocket().use { sock ->
                    sock.send(DatagramPacket(payload, payload.size, addr, DISCOVERY_PORT))
                    delay(15)
                    sock.send(DatagramPacket(payload, payload.size, addr, DISCOVERY_PORT))
                }
            } catch (_: Exception) {
            }
        }
    }

    fun refreshNow() {
        scope.launch(Dispatchers.IO) {
            detectLanInterface()
            pruneStalePeers()
            sendBeaconOnce()
            delay(200)
            sendBeaconOnce()
        }
    }

    private fun buildBeaconPayload(localIpStr: String): ByteArray {
        val tlsPort = tlsPortProvider()
        val certFp = certFingerprintProvider()
        return JSONObject().apply {
            put("peer_id", peerId)
            put("username", deviceNameProvider())
            put("hostname", "Android")
            put("device_type", BuildConfig.DEVICE_TYPE)
            put("local_ip", localIpStr)
            put("data_blocked", false)
            put("active_games", JSONArray())
            put("version", APP_VERSION)
            if (tlsPort != null) put("tls_port", tlsPort)
            if (!certFp.isNullOrBlank()) put("cert_fingerprint", certFp)
        }.toString().toByteArray(Charsets.UTF_8)
    }

    private fun sendUnicastBeacon(target: InetAddress) {
        try {
            val payload = buildBeaconPayload(_localIp.value)
            DatagramSocket().use { sock ->
                sock.send(DatagramPacket(payload, payload.size, target, DISCOVERY_PORT))
            }
        } catch (_: Exception) {
        }
    }

    private fun sendBeaconOnce() {
        val info = detectLanInterface()
        val payload = buildBeaconPayload(info.ip)
        try {
            DatagramSocket().use { sock ->
                sock.broadcast = true
                if (info.broadcast != null) {
                    sock.send(DatagramPacket(payload, payload.size, info.broadcast, DISCOVERY_PORT))
                }
                val global = InetAddress.getByName("255.255.255.255")
                sock.send(DatagramPacket(payload, payload.size, global, DISCOVERY_PORT))
            }
        } catch (_: Exception) {
        }
    }

    private fun pruneStalePeers() {
        val now = System.currentTimeMillis()
        var changed = false
        val iter = peerMap.entries.iterator()
        while (iter.hasNext()) {
            val entry = iter.next()
            if (now - entry.value.lastSeenMs > 12_000L) {
                lastEchoedMs.remove(entry.key)
                iter.remove()
                changed = true
            }
        }
        if (changed) publishPeers()
    }

    private fun publishPeers() {
        _peers.value = peerMap.values.sortedBy { it.username.lowercase() }
    }

    fun stop() {
        jobs.forEach { it.cancel() }
        jobs.clear()
        try { discoverySocket?.close() } catch (_: Exception) {}
        try { pingSocket?.close() } catch (_: Exception) {}
        discoverySocket = null
        pingSocket = null
        try {
            if (multicastLock?.isHeld == true) multicastLock?.release()
        } catch (_: Exception) {}
        multicastLock = null
    }
}
