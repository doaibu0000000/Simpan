package dev.doaibu.simpan

import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.os.Environment
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.WebView
import androidx.core.content.FileProvider
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicReference

class SimpanAndroidBridge(
    private val context: Context,
    private val webView: WebView,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val cancelledTasks = ConcurrentHashMap.newKeySet<String>()
    private val pendingShareUrl = AtomicReference<String>("")

    fun dispose() {
        scope.cancel()
    }

    fun enqueueSharedUrl(url: String) {
        pendingShareUrl.set(url)
        dispatchEvent("simpan://share-url", url)
    }

    private fun ensureEngineReady() {
        val app = context.applicationContext as? SimpanApp
        app?.ensureEnginesInitialized()
        if (app != null && !app.engineInitialized) {
            throw IllegalStateException(
                "Bundled yt-dlp/FFmpeg failed to initialize: ${app.engineInitError ?: "unknown error"}",
            )
        }
    }

    private fun resolveOutputDirectory(requested: String? = null): File {
        val requestedFile = requested?.trim()?.takeIf { it.isNotEmpty() }?.let { File(it) }
        if (requestedFile != null && (requestedFile.exists() || requestedFile.mkdirs()) && requestedFile.canWrite()) {
            return requestedFile
        }

        val publicDownloads = Environment.getExternalStoragePublicDirectory(
            Environment.DIRECTORY_DOWNLOADS,
        )
        val simpanPublicDir = File(publicDownloads, "Simpan")
        if ((simpanPublicDir.exists() || simpanPublicDir.mkdirs()) && simpanPublicDir.canWrite()) {
            return simpanPublicDir
        }

        val appExternalDir = File(
            context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir,
            "Simpan",
        )
        appExternalDir.mkdirs()
        return appExternalDir
    }

    private fun dispatchCallback(requestId: String, ok: Boolean, payload: String) {
        val js = "window.__simpanAndroidCallback && window.__simpanAndroidCallback(" +
            "${JSONObject.quote(requestId)}, ${if (ok) "true" else "false"}, ${JSONObject.quote(payload)});"
        webView.post { webView.evaluateJavascript(js, null) }
    }

    private fun dispatchEvent(eventName: String, payload: String) {
        val js = "window.__simpanAndroidEvent && window.__simpanAndroidEvent(" +
            "${JSONObject.quote(eventName)}, ${JSONObject.quote(payload)});"
        webView.post { webView.evaluateJavascript(js, null) }
    }

    @JavascriptInterface
    fun getDefaultDownloadDir(): String {
        return resolveOutputDirectory().absolutePath
    }

    @JavascriptInterface
    fun getYtDlpVersion(): String {
        return try {
            ensureEngineReady()
            YoutubeDL.getInstance().version(context) ?: "bundled"
        } catch (_: Exception) {
            "bundled"
        }
    }

    @JavascriptInterface
    fun consumePendingShareUrl(): String {
        return pendingShareUrl.getAndSet("")
    }

    @JavascriptInterface
    fun fetchMediaInfo(requestId: String, url: String, proxyUrl: String) {
        scope.launch {
            try {
                ensureEngineReady()
                val req = YoutubeDLRequest(url).apply {
                    addOption("--dump-single-json")
                    addOption("--no-warnings")
                    addOption("--no-check-certificates")
                    if (!url.contains("instagram.com/p/") && !url.contains("threads.")) {
                        addOption("--no-playlist")
                    }
                    if (proxyUrl.isNotBlank()) {
                        addOption("--proxy", proxyUrl.trim())
                    }
                }
                val response = YoutubeDL.getInstance().execute(req)
                val out = response.out.trim()
                if (out.isEmpty()) {
                    throw IllegalStateException("yt-dlp returned empty metadata.")
                }
                dispatchCallback(requestId, true, out)
            } catch (err: Exception) {
                Log.w(TAG, "fetchMediaInfo failed", err)
                dispatchCallback(requestId, false, friendlyErrorMessage(err))
            }
        }
    }

    @JavascriptInterface
    fun fetchPlaylistInfo(requestId: String, url: String, proxyUrl: String) {
        scope.launch {
            try {
                ensureEngineReady()
                val req = YoutubeDLRequest(url).apply {
                    addOption("--flat-playlist")
                    addOption("--dump-single-json")
                    addOption("--no-warnings")
                    if (proxyUrl.isNotBlank()) {
                        addOption("--proxy", proxyUrl.trim())
                    }
                }
                val response = YoutubeDL.getInstance().execute(req)
                dispatchCallback(requestId, true, response.out.trim())
            } catch (err: Exception) {
                Log.w(TAG, "fetchPlaylistInfo failed", err)
                dispatchCallback(requestId, false, friendlyErrorMessage(err))
            }
        }
    }

    @JavascriptInterface
    fun startDownload(taskId: String, payloadJson: String) {
        cancelledTasks.remove(taskId)
        scope.launch {
            try {
                ensureEngineReady()
                val spec = JSONObject(payloadJson)
                val url = spec.getString("url")
                val outputDir = resolveOutputDirectory(spec.optString("outputDir"))
                val presetType = spec.optString("presetType", "best")
                val formatId = spec.optString("formatId", "")
                val audioQuality = spec.optString("audioQuality", "best")
                val subtitleMode = spec.optString("subtitleMode", "none")
                val subtitleLang = spec.optString("subtitleLang", "id,en")
                val includeAutoSubs = spec.optBoolean("includeAutoSubtitles", false)
                val embedMetadata = spec.optBoolean("embedMetadata", true)
                val embedThumbnail = spec.optBoolean("embedThumbnail", true)
                val playlistItems = spec.optString("playlistItems", "")
                val rateLimit = spec.optString("rateLimit", "")
                val proxyUrl = spec.optString("proxyUrl", "")
                val rawTemplate = spec.optString("filenameTemplate", "%(title).120B [%(id)s].%(ext)s")
                    .replace("..", "")
                    .replace("/", "_")
                    .replace("\\", "_")
                    .ifBlank { "%(title).120B [%(id)s].%(ext)s" }

                emitStatus(taskId, "downloading", null, null, null)

                val req = YoutubeDLRequest(url).apply {
                    addOption("--no-mtime")
                    addOption("--no-warnings")
                    addOption("--newline")
                    addOption("--restrict-filenames")
                    addOption("-o", File(outputDir, rawTemplate).absolutePath)
                    addOption("--print", "after_move:SIMPAN_FILE:%(filepath)s")

                    if (playlistItems.isNotBlank()) {
                        addOption("--playlist-items", playlistItems)
                    } else {
                        addOption("--no-playlist")
                    }

                    if (rateLimit.isNotBlank()) {
                        addOption("--limit-rate", rateLimit)
                    }
                    if (proxyUrl.isNotBlank()) {
                        addOption("--proxy", proxyUrl)
                    }

                    when (presetType) {
                        "audio_mp3" -> {
                            addOption("-x")
                            addOption("--audio-format", "mp3")
                            addOption("--audio-quality", mapAudioQuality(audioQuality))
                            if (embedMetadata) addOption("--embed-metadata")
                            if (embedThumbnail) {
                                addOption("--embed-thumbnail")
                                addOption("--convert-thumbnails", "jpg")
                            }
                        }
                        "audio_m4a" -> {
                            addOption("-x")
                            addOption("--audio-format", "m4a")
                            addOption("--audio-quality", mapAudioQuality(audioQuality))
                            if (embedMetadata) addOption("--embed-metadata")
                            if (embedThumbnail) {
                                addOption("--embed-thumbnail")
                                addOption("--convert-thumbnails", "jpg")
                            }
                        }
                        "p1080" -> {
                            addOption("-f", "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]/best")
                            addOption("--merge-output-format", "mp4")
                        }
                        "p720" -> {
                            addOption("-f", "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]/best")
                            addOption("--merge-output-format", "mp4")
                        }
                        "p480" -> {
                            addOption("-f", "bestvideo[height<=480][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=480]+bestaudio/best[height<=480]/best")
                            addOption("--merge-output-format", "mp4")
                        }
                        "custom" -> {
                            if (formatId.isNotBlank()) {
                                addOption("-f", formatId)
                            }
                        }
                        else -> {
                            addOption("-f", "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best")
                            addOption("--merge-output-format", "mp4")
                        }
                    }

                    if (subtitleMode == "srt_file" || subtitleMode == "embed") {
                        addOption("--write-subs")
                        if (includeAutoSubs) addOption("--write-auto-subs")
                        if (subtitleLang.isNotBlank()) addOption("--sub-langs", subtitleLang)
                        if (subtitleMode == "srt_file") {
                            addOption("--convert-subs", "srt")
                        } else {
                            addOption("--embed-subs")
                        }
                    }
                }

                var detectedOutputPath: String? = null
                val response = YoutubeDL.getInstance().execute(req, taskId) { progress: Float, etaInSeconds: Long, line: String ->
                    if (cancelledTasks.contains(taskId)) return@execute

                    if (line.contains("SIMPAN_FILE:")) {
                        val parsedPath = line.substringAfter("SIMPAN_FILE:").trim()
                        if (parsedPath.isNotEmpty()) {
                            detectedOutputPath = parsedPath
                        }
                    } else if (line.contains("[Merger]") || line.contains("[ExtractAudio]") || line.contains("[ffmpeg]")) {
                        emitStatus(taskId, "muxing", null, null, "FFmpeg")
                    } else if (progress >= 0f) {
                        val progJson = JSONObject().apply {
                            put("taskId", taskId)
                            put("percent", progress.coerceIn(0f, 100f).toDouble())
                            put("downloadedBytes", 0)
                            if (etaInSeconds >= 0L) put("etaSeconds", etaInSeconds)
                        }
                        dispatchEvent("download://progress", progJson.toString())
                    }
                }

                if (cancelledTasks.remove(taskId)) {
                    emitStatus(taskId, "cancelled", null, null, null)
                    return@launch
                }

                if (detectedOutputPath == null) {
                    detectedOutputPath = response.out
                        .lineSequence()
                        .map { it.trim() }
                        .filter { it.startsWith("SIMPAN_FILE:") }
                        .map { it.removePrefix("SIMPAN_FILE:").trim() }
                        .lastOrNull { it.isNotEmpty() }
                }

                detectedOutputPath?.let { path ->
                    val file = File(path)
                    if (file.exists()) {
                        MediaScannerConnection.scanFile(
                            context,
                            arrayOf(file.absolutePath),
                            null,
                            null,
                        )
                    }
                }

                emitStatus(taskId, "completed", detectedOutputPath, null, null)
            } catch (err: Exception) {
                if (cancelledTasks.remove(taskId)) {
                    emitStatus(taskId, "cancelled", null, null, null)
                } else {
                    Log.w(TAG, "Download failed for $taskId", err)
                    emitStatus(taskId, "failed", null, friendlyErrorMessage(err), null)
                }
            }
        }
    }

    @JavascriptInterface
    fun cancelDownload(taskId: String): Boolean {
        cancelledTasks.add(taskId)
        return try {
            YoutubeDL.getInstance().destroyProcessById(taskId)
        } catch (_: Exception) {
            false
        }
    }

    @JavascriptInterface
    fun updateYtDlp(requestId: String) {
        scope.launch {
            try {
                ensureEngineReady()
                val status = YoutubeDL.getInstance().updateYoutubeDL(context)
                val msg = when (status) {
                    YoutubeDL.UpdateStatus.DONE -> "yt-dlp updated to ${YoutubeDL.getInstance().version(context) ?: "latest"}."
                    YoutubeDL.UpdateStatus.ALREADY_UP_TO_DATE -> "yt-dlp is already up to date."
                    else -> "yt-dlp update check completed."
                }
                dispatchCallback(requestId, true, msg)
            } catch (err: Exception) {
                dispatchCallback(requestId, false, err.message ?: "Failed to update yt-dlp.")
            }
        }
    }

    @JavascriptInterface
    fun openFile(path: String): Boolean {
        return try {
            val file = File(path)
            if (!file.exists()) return false
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                file,
            )
            val ext = file.extension.lowercase()
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "*/*"
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, mime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(Intent.createChooser(intent, "Open with"))
            true
        } catch (err: Exception) {
            Log.w(TAG, "openFile failed for $path", err)
            false
        }
    }

    @JavascriptInterface
    fun openFolder(path: String): Boolean {
        return try {
            val intent = Intent(DownloadManager.ACTION_VIEW_DOWNLOADS).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            true
        } catch (err: Exception) {
            Log.w(TAG, "openFolder failed for $path", err)
            false
        }
    }

    private fun emitStatus(
        taskId: String,
        status: String,
        outputPath: String?,
        errorMessage: String?,
        postprocessor: String?,
    ) {
        val obj = JSONObject().apply {
            put("taskId", taskId)
            put("status", status)
            if (outputPath != null) put("outputPath", outputPath)
            if (errorMessage != null) put("errorMessage", errorMessage)
            if (postprocessor != null) put("postprocessor", postprocessor)
        }
        dispatchEvent("download://status", obj.toString())
    }

    private fun mapAudioQuality(quality: String): String = when (quality) {
        "kbps320" -> "320K"
        "kbps192" -> "192K"
        "kbps128" -> "128K"
        else -> "0"
    }

    private fun friendlyErrorMessage(err: Exception): String {
        val raw = err.message?.trim().orEmpty()
        val lower = raw.lowercase()
        return when {
            lower.contains("drm") -> "This content is DRM protected. Simpan only supports public, non-DRM media."
            lower.contains("private") || lower.contains("sign in") || lower.contains("login required") ->
                "This content is private or requires login. Simpan only supports public media."
            lower.contains("429") || lower.contains("too many requests") ->
                "Rate limited by platform (HTTP 429). Please wait and try again."
            raw.isNotEmpty() -> raw.lines().lastOrNull { it.isNotBlank() }?.take(220) ?: raw.take(220)
            else -> "Unable to process media link."
        }
    }

    companion object {
        private const val TAG = "SimpanAndroidBridge"
    }
}
