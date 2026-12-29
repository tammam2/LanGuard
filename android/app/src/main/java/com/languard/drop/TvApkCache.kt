package com.languard.drop

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import java.io.File

object TvApkCache {
    const val TV_ASSET_PREFIX = "LanGuard-TV-v"
    private const val CACHE_SUBDIR = "tv_apk"

    private val _state = MutableStateFlow(AndroidUpdateState())
    val state: StateFlow<AndroidUpdateState> = _state.asStateFlow()

    fun cachedTvApk(context: Context): File? {
        val dir = File(context.cacheDir, CACHE_SUBDIR)
        if (!dir.isDirectory) return null
        val prefixLower = TV_ASSET_PREFIX.lowercase()
        return dir.listFiles()
            ?.filter { f ->
                f.isFile &&
                    f.length() > 0L &&
                    f.name.lowercase().startsWith(prefixLower) &&
                    f.name.lowercase().endsWith(".apk")
            }
            ?.maxByOrNull { it.lastModified() }
    }

    suspend fun downloadLatestTvApk(context: Context): Result<File> = withContext(Dispatchers.IO) {
        if (_state.value.downloading) {
            val cached = cachedTvApk(context)
            return@withContext if (cached != null) {
                Result.success(cached)
            } else {
                Result.failure(IllegalStateException("TV APK download already in progress"))
            }
        }
        _state.value = AndroidUpdateState(
            checking = true,
            statusMessage = "Checking GitHub for TV APK..."
        )
        try {
            val info = GitHubUpdater.fetchLatestAsset(TV_ASSET_PREFIX)
                ?: run {
                    val msg = "No LanGuard TV APK published in GitHub releases yet."
                    _state.value = AndroidUpdateState(error = msg)
                    return@withContext Result.failure(IllegalStateException(msg))
                }

            _state.value = AndroidUpdateState(
                available = info,
                downloading = true,
                progressPct = 0,
                statusMessage = "Downloading ${info.assetName}..."
            )

            val file = GitHubUpdater.downloadAssetToCache(context, info, CACHE_SUBDIR) { pct, msg ->
                _state.value = _state.value.copy(progressPct = pct, statusMessage = msg)
            }

            val dir = File(context.cacheDir, CACHE_SUBDIR)
            dir.listFiles()?.forEach { existing ->
                if (existing.isFile && existing.name != file.name) {
                    existing.delete()
                }
            }

            _state.value = AndroidUpdateState(
                available = info,
                progressPct = 100,
                statusMessage = "Cached ${file.name}"
            )
            Result.success(file)
        } catch (e: Exception) {
            _state.value = _state.value.copy(
                checking = false,
                downloading = false,
                error = e.message ?: "TV APK download failed"
            )
            Result.failure(e)
        }
    }
}
