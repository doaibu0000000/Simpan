package dev.doaibu.simpan

import android.app.Application
import android.content.Context
import android.util.Log
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class SimpanApp : Application() {
    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val updateLock = Any()

    @Volatile
    var engineInitialized: Boolean = false
        private set

    @Volatile
    var engineInitError: String? = null
        private set

    @Volatile
    var sessionAutoUpdateAttempted: Boolean = false
        private set

    override fun onCreate() {
        super.onCreate()
        initEngines()
        if (engineInitialized) {
            appScope.launch {
                autoUpdateYtDlpIfStale()
            }
        }
    }

    @Synchronized
    fun ensureEnginesInitialized() {
        if (engineInitialized) return
        initEngines()
    }

    private fun initEngines() {
        try {
            YoutubeDL.getInstance().init(this)
            FFmpeg.getInstance().init(this)
            engineInitialized = true
            engineInitError = null
        } catch (err: Exception) {
            engineInitialized = false
            engineInitError = err.message ?: err.javaClass.simpleName
            Log.e(TAG, "Failed to initialize youtubedl-android / FFmpeg", err)
        }
    }

    /**
     * Updates the bundled `yt-dlp` binary in the background on first launch, after an APK upgrade,
     * or once every 24 hours so extractors (YouTube, TikTok, Instagram, Facebook, X, Pinterest)
     * never stay stuck on an outdated AAR snapshot.
     */
    fun autoUpdateYtDlpIfStale() {
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val lastUpdatedMs = prefs.getLong(KEY_LAST_UPDATE_MS, 0L)
        val lastVersionCode = prefs.getInt(KEY_LAST_APK_VERSION_CODE, 0)
        val currentVersionCode = currentAppVersionCode()
        val now = System.currentTimeMillis()
        val needsUpdate = lastUpdatedMs == 0L ||
            lastVersionCode != currentVersionCode ||
            (now - lastUpdatedMs) >= UPDATE_INTERVAL_MS

        if (!needsUpdate) return

        try {
            updateYtDlpBlocking(preferNightly = false)
        } catch (err: Exception) {
            Log.w(TAG, "Background yt-dlp auto-update failed (will retry later)", err)
        }
    }

    /**
     * Runs a serialized `yt-dlp` self-update. When `preferNightly` is true (e.g. automatic retry
     * after an extractor failure or explicit user update when STABLE is already current), upgrades
     * to `UpdateChannel.NIGHTLY` so sudden platform changes (TikTok/YouTube/Meta) are picked up.
     */
    fun updateYtDlpBlocking(preferNightly: Boolean = false): String {
        ensureEnginesInitialized()
        if (!engineInitialized) {
            throw IllegalStateException(
                "Bundled yt-dlp/FFmpeg failed to initialize: ${engineInitError ?: "unknown error"}",
            )
        }

        synchronized(updateLock) {
            sessionAutoUpdateAttempted = true
            val channelOrder = if (preferNightly) {
                listOf(
                    YoutubeDL.UpdateChannel.NIGHTLY to "nightly",
                    YoutubeDL.UpdateChannel.STABLE to "stable",
                )
            } else {
                listOf(
                    YoutubeDL.UpdateChannel.STABLE to "stable",
                    YoutubeDL.UpdateChannel.NIGHTLY to "nightly",
                )
            }

            var lastError: Exception? = null
            for ((channel, label) in channelOrder) {
                try {
                    val status = YoutubeDL.getInstance().updateYoutubeDL(this, channel)
                    markUpdatedNow()
                    val ver = YoutubeDL.getInstance().version(this) ?: "latest"
                    return when (status) {
                        YoutubeDL.UpdateStatus.DONE -> "yt-dlp updated to $ver ($label)."
                        YoutubeDL.UpdateStatus.ALREADY_UP_TO_DATE -> "yt-dlp is already up to date ($ver)."
                        else -> "yt-dlp update check completed ($ver)."
                    }
                } catch (err: Exception) {
                    lastError = err
                    Log.w(TAG, "yt-dlp update via $label failed", err)
                }
            }

            throw lastError ?: IllegalStateException("Failed to update yt-dlp.")
        }
    }

    private fun markUpdatedNow() {
        getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putLong(KEY_LAST_UPDATE_MS, System.currentTimeMillis())
            .putInt(KEY_LAST_APK_VERSION_CODE, currentAppVersionCode())
            .apply()
    }

    @Suppress("DEPRECATION")
    private fun currentAppVersionCode(): Int {
        return try {
            val info = packageManager.getPackageInfo(packageName, 0)
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
                info.longVersionCode.toInt()
            } else {
                info.versionCode
            }
        } catch (_: Exception) {
            0
        }
    }

    companion object {
        private const val TAG = "SimpanApp"
        private const val PREFS_NAME = "simpan_engine_prefs"
        private const val KEY_LAST_UPDATE_MS = "last_ytdlp_update_ms"
        private const val KEY_LAST_APK_VERSION_CODE = "last_apk_version_code"
        private const val UPDATE_INTERVAL_MS = 24L * 60L * 60L * 1000L
    }
}
