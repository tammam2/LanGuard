package com.languard.drop

import android.content.Context
import android.os.Build
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject

data class AppSettingsData(
    val deviceName: String,
    val receiveFolderUri: String? = null,
    val receiveFolderLabel: String = SettingsStore.DEFAULT_FOLDER_LABEL,
    val receivePolicy: String = "always_ask",      // "always_ask" | "auto_trusted" | "auto_all"
    val duplicatePolicy: String = "auto_rename",   // "auto_rename" | "overwrite"
    val autoSortSubfolders: Boolean = !BuildConfig.IS_TV,
    val keepScreenAwake: Boolean = true,
    val maxTransferMbps: Int? = null,
    val compressionMode: String = "auto",          // "auto" | "off"
    val allowLegacyPlaintext: Boolean = true,
    val trustedPeerCerts: Map<String, String> = emptyMap()
)

class SettingsStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences(
        "languard_settings",
        Context.MODE_PRIVATE
    )

    companion object {
        val DEFAULT_FOLDER_LABEL: String
            get() = if (BuildConfig.IS_TV) "Downloads" else "Downloads/LanGuard Drops"

        fun defaultDeviceName(): String {
            val mfr = Build.MANUFACTURER.orEmpty().trim()
            val model = Build.MODEL.orEmpty().trim()
            return if (model.lowercase().startsWith(mfr.lowercase())) {
                model.ifBlank { "Android Device" }
            } else {
                "${mfr.replaceFirstChar { it.uppercase() }} $model".trim().ifBlank { "Android Device" }
            }
        }
    }

    private val _settings = MutableStateFlow(load())
    val settings: StateFlow<AppSettingsData> = _settings.asStateFlow()

    val current: AppSettingsData
        get() = _settings.value

    private fun decodeTrustedCerts(raw: String?): Map<String, String> {
        if (raw.isNullOrBlank()) return emptyMap()
        return try {
            val json = JSONObject(raw)
            val result = mutableMapOf<String, String>()
            val keys = json.keys()
            while (keys.hasNext()) {
                val key = keys.next()
                val value = json.optString(key, "").lowercase()
                if (key.isNotBlank() && value.length == 64) {
                    result[key] = value
                }
            }
            result
        } catch (_: Exception) {
            emptyMap()
        }
    }

    private fun encodeTrustedCerts(map: Map<String, String>): String {
        val json = JSONObject()
        for ((key, value) in map) {
            json.put(key, value.lowercase())
        }
        return json.toString()
    }

    private fun load(): AppSettingsData {
        val maxMbpsRaw = prefs.getInt("max_transfer_mbps", 0)
        return AppSettingsData(
            deviceName = prefs.getString("device_name", null)?.takeIf { it.isNotBlank() }
                ?: defaultDeviceName(),
            receiveFolderUri = prefs.getString("receive_folder_uri", null)?.takeIf { it.isNotBlank() },
            receiveFolderLabel = prefs.getString("receive_folder_label", null)?.takeIf { it.isNotBlank() }
                ?: DEFAULT_FOLDER_LABEL,
            receivePolicy = prefs.getString("receive_policy", "always_ask") ?: "always_ask",
            duplicatePolicy = prefs.getString("duplicate_policy", "auto_rename") ?: "auto_rename",
            autoSortSubfolders = prefs.getBoolean("auto_sort_subfolders", !BuildConfig.IS_TV),
            keepScreenAwake = prefs.getBoolean("keep_screen_awake", true),
            maxTransferMbps = maxMbpsRaw.takeIf { it > 0 },
            compressionMode = prefs.getString("compression_mode", "auto")?.takeIf { it == "auto" || it == "off" }
                ?: "auto",
            allowLegacyPlaintext = prefs.getBoolean("allow_legacy_plaintext", true),
            trustedPeerCerts = decodeTrustedCerts(prefs.getString("trusted_peer_certs", null))
        )
    }

    fun save(updated: AppSettingsData) {
        val cleanName = updated.deviceName.trim().ifBlank { defaultDeviceName() }
        val cleanMode = if (updated.compressionMode == "off") "off" else "auto"
        val cleanMbps = updated.maxTransferMbps?.takeIf { it > 0 }
        val finalData = updated.copy(
            deviceName = cleanName,
            maxTransferMbps = cleanMbps,
            compressionMode = cleanMode
        )
        prefs.edit()
            .putString("device_name", finalData.deviceName)
            .putString("receive_folder_uri", finalData.receiveFolderUri)
            .putString("receive_folder_label", finalData.receiveFolderLabel)
            .putString("receive_policy", finalData.receivePolicy)
            .putString("duplicate_policy", finalData.duplicatePolicy)
            .putBoolean("auto_sort_subfolders", finalData.autoSortSubfolders)
            .putBoolean("keep_screen_awake", finalData.keepScreenAwake)
            .putInt("max_transfer_mbps", cleanMbps ?: 0)
            .putString("compression_mode", cleanMode)
            .putBoolean("allow_legacy_plaintext", finalData.allowLegacyPlaintext)
            .putString("trusted_peer_certs", encodeTrustedCerts(finalData.trustedPeerCerts))
            .apply()
        _settings.value = finalData
    }

    fun update(transform: (AppSettingsData) -> AppSettingsData) {
        save(transform(_settings.value))
    }

    fun setReceiveFolder(uriString: String, label: String) {
        update {
            it.copy(
                receiveFolderUri = uriString,
                receiveFolderLabel = label.ifBlank { "Custom Folder" }
            )
        }
    }

    fun resetReceiveFolder() {
        update {
            it.copy(
                receiveFolderUri = null,
                receiveFolderLabel = DEFAULT_FOLDER_LABEL
            )
        }
    }

    fun trustPeerCert(peerId: String, fingerprint: String) {
        val cleanId = peerId.trim()
        val cleanFp = fingerprint.trim().lowercase()
        if (cleanId.isEmpty() || cleanFp.length != 64) return
        update { current ->
            current.copy(trustedPeerCerts = current.trustedPeerCerts + (cleanId to cleanFp))
        }
    }

    fun removeTrustedPeerCert(peerId: String) {
        update { current ->
            current.copy(trustedPeerCerts = current.trustedPeerCerts - peerId.trim())
        }
    }
}
