package com.languard.drop

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.security.KeyPair
import java.security.SecureRandom
import java.security.Signature
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import java.util.TimeZone

/**
 * Pure-Kotlin RFC 5280 DER encoder for self-signed ECDSA P-256 X.509 v3 certificates.
 * Works on Android API 21-35 and standard JVMs with zero external dependencies.
 */
internal object LanTlsCertBuilder {
    // AlgorithmIdentifier for ecdsa-with-SHA256 (1.2.840.10045.4.3.2), no NULL param per RFC 5758
    private val ECDSA_SHA256_ALG_ID = derSeq(
        derOid(byteArrayOf(0x2A, 0x86.toByte(), 0x48, 0xCE.toByte(), 0x3D, 0x04, 0x03, 0x02))
    )

    // OID 2.5.4.3 (commonName)
    private val OID_CN = byteArrayOf(0x55, 0x04, 0x03)

    // OID 2.5.29.19 (basicConstraints) = critical, CA:TRUE
    private val EXT_BASIC_CONSTRAINTS = derSeq(
        derOid(byteArrayOf(0x55, 0x1D, 0x13)),
        derBooleanTrue(),
        derOctetString(derSeq(derBooleanTrue()))
    )

    // OID 2.5.29.15 (keyUsage) = critical, digitalSignature | keyCertSign | cRLSign
    private val EXT_KEY_USAGE = derSeq(
        derOid(byteArrayOf(0x55, 0x1D, 0x0F)),
        derBooleanTrue(),
        derOctetString(byteArrayOf(0x03, 0x02, 0x01, 0x86.toByte()))
    )

    fun buildSelfSignedCertificate(keyPair: KeyPair, commonName: String): Pair<X509Certificate, ByteArray> {
        val serial = ByteArray(16).also { SecureRandom().nextBytes(it) }
        // Clear sign bit and ensure non-zero positive INTEGER per DER rules
        serial[0] = ((serial[0].toInt() and 0x7F) or 0x01).toByte()

        val name = derName(commonName.ifBlank { "LanGuard" })
        val now = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
            add(Calendar.DAY_OF_YEAR, -1)
        }
        val expiry = Calendar.getInstance(TimeZone.getTimeZone("UTC")).apply {
            add(Calendar.YEAR, 10)
        }
        val validity = derSeq(derTime(now), derTime(expiry))
        val version = derExplicit(0, byteArrayOf(0x02, 0x01, 0x02)) // v3
        val extensions = derExplicit(3, derSeq(EXT_BASIC_CONSTRAINTS, EXT_KEY_USAGE))

        val tbsCert = derSeq(
            version,
            derTlv(0x02, serial),
            ECDSA_SHA256_ALG_ID,
            name,
            validity,
            name,
            keyPair.public.encoded,
            extensions
        )

        val signer = Signature.getInstance("SHA256withECDSA").apply {
            initSign(keyPair.private)
            update(tbsCert)
        }
        val sigBytes = signer.sign()
        val sigBitString = derBitString(sigBytes)

        val certDer = derSeq(tbsCert, ECDSA_SHA256_ALG_ID, sigBitString)
        val cert = CertificateFactory.getInstance("X.509")
            .generateCertificate(ByteArrayInputStream(certDer)) as X509Certificate
        return cert to certDer
    }

    private fun derName(cn: String): ByteArray {
        val utf8 = cn.toByteArray(Charsets.UTF_8)
        val attr = derSeq(derOid(OID_CN), derTlv(0x0C, utf8))
        return derSeq(derTlv(0x31, attr))
    }

    private fun derTime(cal: Calendar): ByteArray {
        val utc = TimeZone.getTimeZone("UTC")
        return if (cal.get(Calendar.YEAR) < 2050) {
            val fmt = SimpleDateFormat("yyMMddHHmmss'Z'", Locale.US).apply { timeZone = utc }
            derTlv(0x17, fmt.format(cal.time).toByteArray(Charsets.US_ASCII))
        } else {
            val fmt = SimpleDateFormat("yyyyMMddHHmmss'Z'", Locale.US).apply { timeZone = utc }
            derTlv(0x18, fmt.format(cal.time).toByteArray(Charsets.US_ASCII))
        }
    }

    private fun derBooleanTrue(): ByteArray = byteArrayOf(0x01, 0x01, 0xFF.toByte())

    private fun derOid(content: ByteArray): ByteArray = derTlv(0x06, content)

    private fun derOctetString(content: ByteArray): ByteArray = derTlv(0x04, content)

    private fun derBitString(content: ByteArray): ByteArray {
        val payload = ByteArray(content.size + 1)
        payload[0] = 0x00 // 0 unused bits
        System.arraycopy(content, 0, payload, 1, content.size)
        return derTlv(0x03, payload)
    }

    private fun derExplicit(tagNumber: Int, content: ByteArray): ByteArray =
        derTlv(0xA0 or (tagNumber and 0x1F), content)

    private fun derSeq(vararg items: ByteArray): ByteArray {
        val out = ByteArrayOutputStream()
        for (item in items) {
            out.write(item)
        }
        return derTlv(0x30, out.toByteArray())
    }

    private fun derTlv(tag: Int, content: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(content.size + 6)
        out.write(tag)
        writeDerLength(out, content.size)
        out.write(content)
        return out.toByteArray()
    }

    private fun writeDerLength(out: ByteArrayOutputStream, length: Int) {
        if (length < 128) {
            out.write(length)
            return
        }
        val tmp = ByteArray(4)
        var n = length
        var count = 0
        while (n > 0) {
            tmp[count++] = (n and 0xFF).toByte()
            n = n ushr 8
        }
        out.write(0x80 or count)
        for (i in count - 1 downTo 0) {
            out.write(tmp[i].toInt() and 0xFF)
        }
    }
}
