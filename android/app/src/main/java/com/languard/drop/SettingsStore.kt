package com.languard.drop

import android.content.Context
import android.os.Build
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

data class AppSettingsData(
    val deviceName: String,
    val receiveFolderUri: String? = null,
    val receiveFolderLabel: String = SettingsStore.DEFAULT_FOLDER_LABEL,
    val receivePolicy: String = "always_ask",      // "always_ask" | "auto_trusted" | "auto_all"
    val duplicatePolicy: String = "auto_rename",   // "auto_rename" | "overwrite"
    val autoSortSubfolders: Boolean = !BuildConfig.IS_TV,
    val keepScreenAwake: Boolean = true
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

    private fun load(): AppSettingsData {
        return AppSettingsData(
            deviceName = prefs.getString("device_name", null)?.takeIf { it.isNotBlank() }
                ?: defaultDeviceName(),
            receiveFolderUri = prefs.getString("receive_folder_uri", null)?.takeIf { it.isNotBlank() },
            receiveFolderLabel = prefs.getString("receive_folder_label", null)?.takeIf { it.isNotBlank() }
                ?: DEFAULT_FOLDER_LABEL,
            receivePolicy = prefs.getString("receive_policy", "always_ask") ?: "always_ask",
            duplicatePolicy = prefs.getString("duplicate_policy", "auto_rename") ?: "auto_rename",
            autoSortSubfolders = prefs.getBoolean("auto_sort_subfolders", !BuildConfig.IS_TV),
            keepScreenAwake = prefs.getBoolean("keep_screen_awake", true)
        )
    }

    fun save(updated: AppSettingsData) {
        val cleanName = updated.deviceName.trim().ifBlank { defaultDeviceName() }
        val finalData = updated.copy(deviceName = cleanName)
        prefs.edit()
            .putString("device_name", finalData.deviceName)
            .putString("receive_folder_uri", finalData.receiveFolderUri)
            .putString("receive_folder_label", finalData.receiveFolderLabel)
            .putString("receive_policy", finalData.receivePolicy)
            .putString("duplicate_policy", finalData.duplicatePolicy)
            .putBoolean("auto_sort_subfolders", finalData.autoSortSubfolders)
            .putBoolean("keep_screen_awake", finalData.keepScreenAwake)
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
}
