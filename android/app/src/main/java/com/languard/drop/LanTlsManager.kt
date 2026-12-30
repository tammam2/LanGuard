package com.languard.drop

import android.content.Context
import java.io.ByteArrayInputStream
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import java.security.spec.PKCS8EncodedKeySpec
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocket
import javax.net.ssl.SSLSocket
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

object LanTlsManager {
    const val TLS_DROP_PORT = 45460
    private const val CERT_FILE = "tls_cert.der"
    private const val KEY_FILE = "tls_key.der"
    private const val KEY_ALIAS = "languard"
    private val ENABLED_PROTOCOLS = arrayOf("TLSv1.3", "TLSv1.2")

    data class IdentitySummary(val fingerprint: String, val pairingCode: String)

    data class Identity(
        val certificate: X509Certificate,
        val privateKey: PrivateKey,
        val certDer: ByteArray,
        val fingerprint: String,
        val pairingCode: String
    )

    @Volatile
    private var cachedIdentity: Identity? = null

    val fingerprint: String?
        get() = cachedIdentity?.fingerprint

    val pairingCode: String?
        get() = cachedIdentity?.pairingCode

    fun getPairingSummary(context: Context): IdentitySummary? {
        val id = getOrInit(context) ?: return null
        return IdentitySummary(fingerprint = id.fingerprint, pairingCode = id.pairingCode)
    }

    @Synchronized
    fun getOrInit(context: Context): Identity? {
        cachedIdentity?.let { return it }
        return try {
            val dir = File(context.applicationContext.filesDir, "languard_tls").apply { mkdirs() }
            val certFile = File(dir, CERT_FILE)
            val keyFile = File(dir, KEY_FILE)
            val loaded = if (certFile.exists() && keyFile.exists()) {
                loadIdentity(certFile, keyFile)
            } else {
                null
            }
            val identity = loaded ?: generateAndPersist(certFile, keyFile)
            cachedIdentity = identity
            identity
        } catch (_: Exception) {
            null
        }
    }

    private fun loadIdentity(certFile: File, keyFile: File): Identity? = try {
        val certDer = certFile.readBytes()
        val keyDer = keyFile.readBytes()
        val cert = CertificateFactory.getInstance("X.509")
            .generateCertificate(ByteArrayInputStream(certDer)) as X509Certificate
        val privateKey = KeyFactory.getInstance("EC")
            .generatePrivate(PKCS8EncodedKeySpec(keyDer))
        buildIdentity(cert, privateKey, certDer)
    } catch (_: Exception) {
        null
    }

    private fun generateAndPersist(certFile: File, keyFile: File): Identity {
        val kpg = KeyPairGenerator.getInstance("EC").apply {
            initialize(ECGenParameterSpec("secp256r1"))
        }
        val keyPair = kpg.generateKeyPair()
        val (cert, certDer) = LanTlsCertBuilder.buildSelfSignedCertificate(keyPair, "LanGuard")
        certFile.writeBytes(certDer)
        keyFile.writeBytes(keyPair.private.encoded)
        return buildIdentity(cert, keyPair.private, certDer)
    }

    private fun buildIdentity(cert: X509Certificate, privateKey: PrivateKey, certDer: ByteArray): Identity {
        val digest = MessageDigest.getInstance("SHA-256").digest(certDer)
        val fp = digest.joinToString("") { "%02x".format(it) }
        val num = (((digest[0].toInt() and 0xFF) shl 8) or (digest[1].toInt() and 0xFF)) % 10000
        val code = "%04d".format(num)
        return Identity(cert, privateKey, certDer, fp, code)
    }

    internal fun sha256Hex(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun createServerSocket(context: Context): ServerSocket? {
        val id = getOrInit(context) ?: return null
        return try {
            val ks = KeyStore.getInstance(KeyStore.getDefaultType()).apply {
                load(null, null)
                setKeyEntry(KEY_ALIAS, id.privateKey, charArrayOf(), arrayOf(id.certificate))
            }
            val kmf = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply {
                init(ks, charArrayOf())
            }
            val sslContext = SSLContext.getInstance("TLS").apply {
                init(kmf.keyManagers, null, null)
            }
            val serverSocket = sslContext.serverSocketFactory.createServerSocket() as SSLServerSocket
            serverSocket.reuseAddress = true
            restrictProtocols(serverSocket.supportedProtocols)?.let {
                serverSocket.enabledProtocols = it
            }
            serverSocket.bind(InetSocketAddress(TLS_DROP_PORT))
            serverSocket
        } catch (_: Exception) {
            null
        }
    }

    fun connectTls(
        peerIp: String,
        port: Int,
        expectedFingerprint: String?,
        timeoutMs: Int = FileDropProtocol.CONNECT_TIMEOUT_MS
    ): Socket {
        val normalizedExpected = expectedFingerprint?.trim()?.lowercase()?.takeIf { it.length == 64 }
        val trustManager = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
            override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                val leaf = chain?.firstOrNull()
                    ?: throw CertificateException("Peer presented no TLS certificate")
                if (normalizedExpected != null) {
                    val actual = sha256Hex(leaf.encoded)
                    if (!actual.equals(normalizedExpected, ignoreCase = true)) {
                        throw CertificateException("Peer TLS certificate fingerprint mismatch")
                    }
                }
            }
            override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
        }
        val sslContext = SSLContext.getInstance("TLS").apply {
            init(null, arrayOf<TrustManager>(trustManager), null)
        }
        val socket = sslContext.socketFactory.createSocket() as SSLSocket
        try {
            socket.tcpNoDelay = true
            restrictProtocols(socket.supportedProtocols)?.let {
                socket.enabledProtocols = it
            }
            socket.connect(InetSocketAddress(peerIp.trim(), port), timeoutMs)
            socket.soTimeout = timeoutMs
            socket.startHandshake()
            socket.soTimeout = 0
            return socket
        } catch (e: Exception) {
            try { socket.close() } catch (_: Exception) {}
            throw e
        }
    }

    private fun restrictProtocols(supported: Array<String>?): Array<String>? {
        if (supported == null) return null
        val filtered = ENABLED_PROTOCOLS.filter { supported.contains(it) }.toTypedArray()
        return if (filtered.isNotEmpty()) filtered else null
    }
}
