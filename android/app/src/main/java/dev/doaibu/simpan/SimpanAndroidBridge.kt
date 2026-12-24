package dev.doaibu.simpan

import android.app.DownloadManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.WebView
import androidx.core.content.FileProvider
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLRequest
import com.yausername.youtubedl_android.YoutubeDLResponse
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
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

    private fun simpanApp(): SimpanApp? = context.applicationContext as? SimpanApp

    private fun ensureEngineReady() {
        val app = simpanApp()
        app?.ensureEnginesInitialized()
        if (app != null && !app.engineInitialized) {
            throw IllegalStateException(
                "Bundled yt-dlp/FFmpeg failed to initialize: ${app.engineInitError ?: "unknown error"}",
            )
        }
    }

    private fun cookiesFile(): File = File(context.filesDir, COOKIES_FILENAME)

    private fun activeCookiesPath(): String? {
        val file = cookiesFile()
        return if (file.exists() && file.length() > 0L) file.absolutePath else null
    }

    private fun resolveQuickJsPath(): String? {
        val nativeDir = context.applicationInfo.nativeLibraryDir ?: return null
        val qjs = File(nativeDir, "libqjs.so")
        return if (qjs.exists() && qjs.canExecute()) qjs.absolutePath else null
    }

    private fun isDirectoryActuallyWritable(dir: File): Boolean {
        return try {
            if (!dir.exists() && !dir.mkdirs()) return false
            if (!dir.isDirectory || !dir.canWrite()) return false
            val probe = File.createTempFile(".simpan_probe_", ".tmp", dir)
            probe.delete()
            true
        } catch (_: Exception) {
            false
        }
    }

    private fun resolveOutputDirectory(requested: String? = null): Pair<File, Boolean> {
        val requestedFile = requested?.trim()?.takeIf { it.isNotEmpty() }?.let { File(it) }
        if (requestedFile != null && isDirectoryActuallyWritable(requestedFile)) {
            return requestedFile to false
        }

        val publicDownloads = Environment.getExternalStoragePublicDirectory(
            Environment.DIRECTORY_DOWNLOADS,
        )
        val simpanPublicDir = File(publicDownloads, "Simpan")
        if (isDirectoryActuallyWritable(simpanPublicDir)) {
            return simpanPublicDir to false
        }

        val appExternalDir = File(
            context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir,
            "Simpan",
        )
        appExternalDir.mkdirs()
        // On strict Android 10+ Scoped Storage devices, download privately then export via MediaStore.
        return appExternalDir to (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q)
    }

    private fun exportToPublicMediaStoreDownloads(sourceFile: File): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || !sourceFile.exists()) return false
        return try {
            val ext = sourceFile.extension.lowercase()
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
                ?: "application/octet-stream"
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, sourceFile.name)
                put(MediaStore.Downloads.MIME_TYPE, mime)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Simpan")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: return false
            resolver.openOutputStream(uri)?.use { out ->
                sourceFile.inputStream().use { input -> input.copyTo(out) }
            }
            values.clear()
            values.put(MediaStore.Downloads.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            true
        } catch (err: Exception) {
            Log.w(TAG, "MediaStore export failed for ${sourceFile.name}", err)
            false
        }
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

    private fun isThreadsUrl(url: String): Boolean {
        val lower = url.lowercase()
        return lower.contains("://threads.com/") ||
            lower.contains(".threads.com/") ||
            lower.contains("://threads.net/") ||
            lower.contains(".threads.net/")
    }

    private fun isTikTokUrl(url: String): Boolean {
        val lower = url.lowercase()
        return lower.contains("tiktok.com/")
    }

    private fun isYouTubeUrl(url: String): Boolean {
        val lower = url.lowercase()
        return lower.contains("youtube.com/") ||
            lower.contains("youtu.be/") ||
            lower.contains("youtube-nocookie.com/")
    }

    private fun isMultiMediaPostUrl(url: String): Boolean {
        val lower = url.lowercase()
        return lower.contains("instagram.com/p/") ||
            lower.contains("instagram.com/share/p/") ||
            lower.contains("instagr.am/p/") ||
            isThreadsUrl(lower) ||
            (isTikTokUrl(lower) && lower.contains("/photo/"))
    }

    private fun shouldRetryAfterEngineUpdate(err: Exception): Boolean {
        val lower = err.message.orEmpty().lowercase()
        return lower.contains("unable to extract") ||
            lower.contains("confirm you are on the latest version") ||
            lower.contains("cannot parse data") ||
            lower.contains("http error 403") ||
            lower.contains("status code 0") ||
            lower.contains("no supported javascript runtime") ||
            lower.contains("nsig extraction failed") ||
            lower.contains("signature extraction failed")
    }

    private fun applyBaseOptions(
        req: YoutubeDLRequest,
        proxyUrl: String,
        includeQuickJs: Boolean,
        extraExtractorArgs: String? = null,
    ) {
        req.addOption("--no-warnings")
        req.addOption("--no-check-certificates")
        req.addOption("--socket-timeout", "25")
        req.addOption("--retries", "3")

        if (includeQuickJs) {
            resolveQuickJsPath()?.let { qjsPath ->
                req.addOption("--js-runtimes", "quickjs:$qjsPath")
            }
        }

        if (proxyUrl.isNotBlank()) {
            req.addOption("--proxy", proxyUrl.trim())
        }

        activeCookiesPath()?.let { cookiePath ->
            req.addOption("--cookies", cookiePath)
        }

        if (!extraExtractorArgs.isNullOrBlank()) {
            req.addOption("--extractor-args", extraExtractorArgs)
        }
    }

    private fun executeWithQuickJsFallback(
        taskId: String?,
        requestFactory: (includeQuickJs: Boolean) -> YoutubeDLRequest,
        progressCallback: ((Float, Long, String) -> Unit)? = null,
    ): YoutubeDLResponse {
        val hasQjs = resolveQuickJsPath() != null
        return try {
            val req = requestFactory(hasQjs)
            if (taskId != null && progressCallback != null) {
                YoutubeDL.getInstance().execute(req, taskId, progressCallback)
            } else {
                YoutubeDL.getInstance().execute(req)
            }
        } catch (err: Exception) {
            val msg = err.message.orEmpty().lowercase()
            if (hasQjs && (msg.contains("no such option: --js-runtimes") || msg.contains("unrecognized arguments: --js-runtimes"))) {
                val fallbackReq = requestFactory(false)
                if (taskId != null && progressCallback != null) {
                    YoutubeDL.getInstance().execute(fallbackReq, taskId, progressCallback)
                } else {
                    YoutubeDL.getInstance().execute(fallbackReq)
                }
            } else {
                throw err
            }
        }
    }

    private fun executeMetadataRequest(
        url: String,
        proxyUrl: String,
        extraExtractorArgs: String? = null,
    ): String {
        val response = executeWithQuickJsFallback(
            taskId = null,
            requestFactory = { includeQuickJs ->
                YoutubeDLRequest(url).apply {
                    addOption("--dump-single-json")
                    if (!isMultiMediaPostUrl(url)) {
                        addOption("--no-playlist")
                    }
                    applyBaseOptions(this, proxyUrl, includeQuickJs, extraExtractorArgs)
                }
            },
        )
        val out = response.out.trim()
        if (out.isEmpty()) {
            throw IllegalStateException("yt-dlp returned empty metadata.")
        }
        return out
    }

    @JavascriptInterface
    fun getDefaultDownloadDir(): String {
        return resolveOutputDirectory().first.absolutePath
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
    fun getCookiesStatus(): String {
        return if (activeCookiesPath() != null) "configured" else ""
    }

    @JavascriptInterface
    fun saveCookiesText(content: String): Boolean {
        return try {
            val trimmed = content.trim()
            val file = cookiesFile()
            if (trimmed.isEmpty()) {
                if (file.exists()) file.delete()
                true
            } else {
                file.writeText(trimmed, Charsets.UTF_8)
                true
            }
        } catch (err: Exception) {
            Log.w(TAG, "saveCookiesText failed", err)
            false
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
                val out = fetchMediaInfoWithRecovery(url, proxyUrl)
                dispatchCallback(requestId, true, out)
            } catch (err: Exception) {
                Log.w(TAG, "fetchMediaInfo failed for $url", err)
                dispatchCallback(requestId, false, friendlyErrorMessage(err, url))
            }
        }
    }

    private fun fetchMediaInfoWithRecovery(url: String, proxyUrl: String): String {
        try {
            return executeMetadataRequest(url, proxyUrl)
        } catch (firstErr: Exception) {
            val lower = firstErr.message.orEmpty().lowercase()

            // 1. Threads fallback: core yt-dlp does not ship a native Threads extractor yet.
            if (isThreadsUrl(url) && (lower.contains("unsupported url") || lower.contains("empty metadata"))) {
                extractPublicThreadsJson(url)?.let { return it }
            }

            // 2. If yt-dlp looks outdated / extractor broke, auto-update once per session and retry.
            val app = simpanApp()
            if (app != null && !app.sessionAutoUpdateAttempted && shouldRetryAfterEngineUpdate(firstErr)) {
                try {
                    Log.i(TAG, "Auto-updating yt-dlp to recover extractor for $url")
                    app.updateYtDlpBlocking(preferNightly = true)
                    return executeMetadataRequest(url, proxyUrl)
                } catch (afterUpdateErr: Exception) {
                    Log.w(TAG, "Retry after yt-dlp auto-update failed", afterUpdateErr)
                    return tryPlatformSpecificFallback(url, proxyUrl, afterUpdateErr)
                }
            }

            return tryPlatformSpecificFallback(url, proxyUrl, firstErr)
        }
    }

    private fun tryPlatformSpecificFallback(
        url: String,
        proxyUrl: String,
        originalErr: Exception,
    ): String {
        // TikTok mobile API hostname fallback when webpage JS/TLS check blocks Android urllib.
        if (isTikTokUrl(url)) {
            val lower = originalErr.message.orEmpty().lowercase()
            if (lower.contains("unable to extract") || lower.contains("status code 0") || lower.contains("403")) {
                try {
                    return executeMetadataRequest(
                        url = url,
                        proxyUrl = proxyUrl,
                        extraExtractorArgs = TIKTOK_FALLBACK_EXTRACTOR_ARGS,
                    )
                } catch (fallbackErr: Exception) {
                    Log.w(TAG, "TikTok fallback extractor args failed", fallbackErr)
                }
            }
        }

        // YouTube Android VR/Web client fallback when default JS/client extraction hits 403/JS errors.
        if (isYouTubeUrl(url)) {
            val lower = originalErr.message.orEmpty().lowercase()
            if (lower.contains("403") || lower.contains("javascript") || lower.contains("sign in to confirm") || lower.contains("nsig")) {
                try {
                    return executeMetadataRequest(
                        url = url,
                        proxyUrl = proxyUrl,
                        extraExtractorArgs = YOUTUBE_FALLBACK_EXTRACTOR_ARGS,
                    )
                } catch (fallbackErr: Exception) {
                    Log.w(TAG, "YouTube fallback player_client failed", fallbackErr)
                }
            }
        }

        throw originalErr
    }

    /**
     * Public-only fallback for Meta Threads posts (`threads.com` / `threads.net`) when `yt-dlp`
     * lacks a native Threads extractor. Performs a standard HTTP GET and parses publicly served
     * OpenGraph (`og:video`, `og:title`, `og:image`) or embedded public `video_versions` JSON.
     */
    private fun extractPublicThreadsJson(postUrl: String): String? {
        return try {
            val html = fetchPublicPageHtml(postUrl) ?: return null
            val videoUrls = LinkedHashSet<String>()

            // 1. Standard OpenGraph og:video / og:video:secure_url meta tags
            for (pattern in listOf(
                """<meta[^>]+property=["']og:video(?::secure_url)?["'][^>]+content=["']([^"']+)["']""",
                """<meta[^>]+content=["']([^"']+)["'][^>]+property=["']og:video(?::secure_url)?["']""",
            )) {
                Regex(pattern, RegexOption.IGNORE_CASE).findAll(html).forEach { match ->
                    val decoded = decodeHtmlEntities(match.groupValues[1])
                    if (isAllowedMetaCdnVideoUrl(decoded)) {
                        videoUrls.add(decoded)
                    }
                }
            }

            // 2. Public embedded video_versions JSON entries inside page data scripts
            val versionRegex = Regex(
                "\"video_versions\"\\s*:\\s*\\[([^\\]]{1,6000})\\]",
                RegexOption.DOT_MATCHES_ALL,
            )
            val urlFieldRegex = Regex("\"url\"\\s*:\\s*\"(https?:\\\\?/\\\\?/[^\"]+)\"")
            versionRegex.findAll(html).forEach { block ->
                urlFieldRegex.findAll(block.groupValues[1]).forEach { uMatch ->
                    val unescaped = uMatch.groupValues[1]
                        .replace("\\/", "/")
                        .replace("\\u0026", "&")
                    if (isAllowedMetaCdnVideoUrl(unescaped)) {
                        videoUrls.add(unescaped)
                    }
                }
            }

            if (videoUrls.isEmpty()) return null

            val title = extractMetaContent(html, "og:title")
                ?.takeIf { it.isNotBlank() }
                ?: "Threads Public Video"
            val thumbnail = extractMetaContent(html, "og:image")
            val postCode = Regex("""/(?:post|t)/([A-Za-z0-9_-]{5,64})""")
                .find(postUrl)?.groupValues?.getOrNull(1)
                ?: "threads"

            val formatsArr = JSONArray()
            videoUrls.forEachIndexed { idx, streamUrl ->
                formatsArr.put(
                    JSONObject().apply {
                        put("format_id", "threads-$idx")
                        put("url", streamUrl)
                        put("ext", "mp4")
                        put("vcodec", "h264")
                        put("acodec", "mp4a")
                        put("height", if (idx == 0) 1080 else 720)
                    },
                )
            }

            JSONObject().apply {
                put("id", postCode)
                put("title", title)
                put("webpage_url", postUrl)
                put("url", videoUrls.first())
                put("ext", "mp4")
                if (!thumbnail.isNullOrBlank()) put("thumbnail", thumbnail)
                put("formats", formatsArr)
            }.toString()
        } catch (err: Exception) {
            Log.w(TAG, "Public Threads HTML extraction failed", err)
            null
        }
    }

    private fun resolveThreadsDirectStreamUrl(postUrl: String): String? {
        val raw = extractPublicThreadsJson(postUrl) ?: return null
        return try {
            val obj = JSONObject(raw)
            obj.optString("url").takeIf { isAllowedMetaCdnVideoUrl(it) }
        } catch (_: Exception) {
            null
        }
    }

    private fun fetchPublicPageHtml(pageUrl: String): String? {
        val conn = (URL(pageUrl).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            instanceFollowRedirects = true
            connectTimeout = 12_000
            readTimeout = 15_000
            setRequestProperty("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
            setRequestProperty("Accept-Language", "en-US,en;q=0.9")
        }
        return try {
            val code = conn.responseCode
            if (code !in 200..299) return null
            conn.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
                val buffer = CharArray(8192)
                val sb = StringBuilder()
                var read: Int
                while (reader.read(buffer).also { read = it } != -1 && sb.length < 1_500_000) {
                    sb.append(buffer, 0, read)
                }
                sb.toString()
            }
        } finally {
            conn.disconnect()
        }
    }

    private fun extractMetaContent(html: String, propertyName: String): String? {
        val escaped = Regex.escape(propertyName)
        val patterns = listOf(
            """<meta[^>]+property=["']$escaped["'][^>]+content=["']([^"']+)["']""",
            """<meta[^>]+content=["']([^"']+)["'][^>]+property=["']$escaped["']""",
        )
        for (pattern in patterns) {
            val match = Regex(pattern, RegexOption.IGNORE_CASE).find(html)
            if (match != null) {
                return decodeHtmlEntities(match.groupValues[1]).trim()
            }
        }
        return null
    }

    private fun decodeHtmlEntities(raw: String): String = raw
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")

    private fun isAllowedMetaCdnVideoUrl(candidate: String): Boolean {
        if (!candidate.startsWith("https://")) return false
        return try {
            val host = URL(candidate).host.lowercase()
            host.endsWith(".cdninstagram.com") ||
                host.endsWith(".fbcdn.net") ||
                host.endsWith(".fbsbx.com")
        } catch (_: Exception) {
            false
        }
    }

    @JavascriptInterface
    fun fetchPlaylistInfo(requestId: String, url: String, proxyUrl: String) {
        scope.launch {
            try {
                ensureEngineReady()
                val response = executeWithQuickJsFallback(
                    taskId = null,
                    requestFactory = { includeQuickJs ->
                        YoutubeDLRequest(url).apply {
                            addOption("--flat-playlist")
                            addOption("--dump-single-json")
                            applyBaseOptions(this, proxyUrl, includeQuickJs)
                        }
                    },
                )
                dispatchCallback(requestId, true, response.out.trim())
            } catch (err: Exception) {
                Log.w(TAG, "fetchPlaylistInfo failed", err)
                dispatchCallback(requestId, false, friendlyErrorMessage(err, url))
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
                val rawUrl = spec.getString("url")
                val (outputDir, needsMediaStoreExport) = resolveOutputDirectory(spec.optString("outputDir"))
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

                val effectiveUrl = if (isThreadsUrl(rawUrl)) {
                    resolveThreadsDirectStreamUrl(rawUrl) ?: rawUrl
                } else {
                    rawUrl
                }

                val isTikTok = isTikTokUrl(rawUrl)
                val isMultiMedia = isMultiMediaPostUrl(rawUrl)

                fun buildRequest(
                    includeQuickJs: Boolean,
                    extraExtractorArgs: String? = null,
                ): YoutubeDLRequest = YoutubeDLRequest(effectiveUrl).apply {
                    addOption("--no-mtime")
                    addOption("--newline")
                    addOption("--windows-filenames")
                    addOption("-o", File(outputDir, rawTemplate).absolutePath)
                    addOption("--print", "after_move:SIMPAN_FILE:%(filepath)s")
                    applyBaseOptions(this, proxyUrl, includeQuickJs, extraExtractorArgs)

                    if (playlistItems.isNotBlank()) {
                        addOption("--playlist-items", playlistItems)
                    } else if (!isMultiMedia) {
                        addOption("--no-playlist")
                    }

                    if (rateLimit.isNotBlank()) {
                        addOption("--limit-rate", rateLimit)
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
                            addOption(
                                "-f",
                                "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]/bestvideo[height<=1080]/best/bestvideo",
                            )
                            if (isTikTok) addOption("-S", TIKTOK_SORT_SPEC)
                            addOption("--merge-output-format", "mp4")
                        }
                        "p720" -> {
                            addOption(
                                "-f",
                                "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]/bestvideo[height<=720]/best/bestvideo",
                            )
                            if (isTikTok) addOption("-S", TIKTOK_SORT_SPEC)
                            addOption("--merge-output-format", "mp4")
                        }
                        "p480" -> {
                            addOption(
                                "-f",
                                "bestvideo[height<=480][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=480]+bestaudio/best[height<=480]/bestvideo[height<=480]/best/bestvideo",
                            )
                            if (isTikTok) addOption("-S", TIKTOK_SORT_SPEC)
                            addOption("--merge-output-format", "mp4")
                        }
                        "custom" -> {
                            if (formatId.isNotBlank() && !formatId.startsWith("threads-")) {
                                addOption("-f", formatId)
                            }
                        }
                        else -> {
                            addOption(
                                "-f",
                                "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best/bestvideo[ext=mp4]/bestvideo",
                            )
                            if (isTikTok) addOption("-S", TIKTOK_SORT_SPEC)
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
                val progressHandler: (Float, Long, String) -> Unit = { progress, etaInSeconds, line ->
                    if (!cancelledTasks.contains(taskId)) {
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
                }

                val response = try {
                    executeWithQuickJsFallback(
                        taskId = taskId,
                        requestFactory = { includeQuickJs -> buildRequest(includeQuickJs) },
                        progressCallback = progressHandler,
                    )
                } catch (firstErr: Exception) {
                    if (cancelledTasks.contains(taskId)) throw firstErr
                    val fallbackArgs = when {
                        isTikTok -> TIKTOK_FALLBACK_EXTRACTOR_ARGS
                        isYouTubeUrl(rawUrl) -> YOUTUBE_FALLBACK_EXTRACTOR_ARGS
                        else -> null
                    }
                    if (fallbackArgs != null && shouldRetryAfterEngineUpdate(firstErr)) {
                        executeWithQuickJsFallback(
                            taskId = taskId,
                            requestFactory = { includeQuickJs -> buildRequest(includeQuickJs, fallbackArgs) },
                            progressCallback = progressHandler,
                        )
                    } else {
                        throw firstErr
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
                        if (needsMediaStoreExport) {
                            exportToPublicMediaStoreDownloads(file)
                        } else {
                            MediaScannerConnection.scanFile(
                                context,
                                arrayOf(file.absolutePath),
                                null,
                                null,
                            )
                        }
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
                val app = simpanApp()
                val msg = if (app != null) {
                    app.updateYtDlpBlocking(preferNightly = true)
                } else {
                    ensureEngineReady()
                    val status = YoutubeDL.getInstance().updateYoutubeDL(
                        context,
                        YoutubeDL.UpdateChannel.NIGHTLY,
                    )
                    val ver = YoutubeDL.getInstance().version(context) ?: "latest"
                    if (status == YoutubeDL.UpdateStatus.DONE) {
                        "yt-dlp updated to $ver."
                    } else {
                        "yt-dlp is already up to date ($ver)."
                    }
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

    private fun friendlyErrorMessage(err: Exception, url: String = ""): String {
        val raw = err.message?.trim().orEmpty()
        val lower = raw.lowercase()
        val hasCookies = activeCookiesPath() != null

        return when {
            lower.contains("drm") || lower.contains("widevine") || lower.contains("fairplay") ->
                "This content is DRM protected. Simpan only supports public, non-DRM media."

            lower.contains("429") || lower.contains("too many requests") || lower.contains("rate-limit") || lower.contains("rate limit") ->
                if (hasCookies) {
                    "Rate limited by platform. Please wait a moment and try again."
                } else {
                    "Platform rate-limited anonymous access (or requested login). Wait a moment, switch network, or add optional cookies.txt in Settings."
                }

            lower.contains("empty media response") || lower.contains("logged-in") || lower.contains("use --cookies") ->
                if (hasCookies) {
                    "This post is private, deleted, or your cookies.txt session has expired."
                } else {
                    "Platform requested a login session for this post. Add optional cookies.txt in Settings (Advanced) or verify the post is public."
                }

            lower.contains("private video") || lower.contains("this video is private") || lower.contains("login required") || lower.contains("sign in") ->
                if (hasCookies) {
                    "This content is private or requires an authorized account."
                } else {
                    "This content requires login or is private. For public posts behind a login wall, add optional cookies.txt in Settings."
                }

            lower.contains("no video formats found") || lower.contains("no video could be found") || lower.contains("no video found") ->
                "No downloadable video was found in this post (it may be photo-only or require login)."

            lower.contains("unable to extract") || lower.contains("confirm you are on the latest version") || lower.contains("cannot parse data") || lower.contains("status code 0") ->
                if (isTikTokUrl(url)) {
                    "TikTok blocked extraction on Android. Tap Update yt-dlp below (or try Simpan on Windows, where full TLS impersonation is built in)."
                } else {
                    "Extractor failed to parse this link. Tap Update yt-dlp in Settings and try again."
                }

            lower.contains("unsupported url") && isThreadsUrl(url) ->
                "No public video found in this Threads post (it may be text/photo-only or require login)."

            lower.contains("not available in your country") || lower.contains("geo-restricted") ->
                "This media is geo-restricted by the source platform."

            lower.contains("video unavailable") || lower.contains("has been removed") || lower.contains("been deleted") || lower.contains("http error 404") ->
                "Media is unavailable, deleted, or the link is no longer valid."

            raw.isNotEmpty() -> raw.lines().lastOrNull { it.isNotBlank() }?.take(220) ?: raw.take(220)
            else -> "Unable to process media link."
        }
    }

    companion object {
        private const val TAG = "SimpanAndroidBridge"
        private const val COOKIES_FILENAME = "cookies.txt"
        private const val TIKTOK_SORT_SPEC = "vcodec:h264,res,ext:mp4:m4a"
        private const val TIKTOK_FALLBACK_EXTRACTOR_ARGS =
            "tiktok:api_hostname=api22-normal-c-useast2a.tiktokv.com;webpage_download_timeout=20"
        private const val YOUTUBE_FALLBACK_EXTRACTOR_ARGS =
            "youtube:player_client=android_vr,web"
    }
}
