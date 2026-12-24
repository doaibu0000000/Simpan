package dev.doaibu.simpan

import android.app.Application
import android.util.Log
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL

class SimpanApp : Application() {
    @Volatile
    var engineInitialized: Boolean = false
        private set

    @Volatile
    var engineInitError: String? = null
        private set

    override fun onCreate() {
        super.onCreate()
        initEngines()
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

    companion object {
        private const val TAG = "SimpanApp"
    }
}
