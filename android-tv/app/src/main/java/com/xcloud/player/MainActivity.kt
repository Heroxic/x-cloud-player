package com.xcloud.player

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.KeyEvent
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.TextView
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultBandwidthMeter
import androidx.media3.ui.PlayerView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.Locale

/**
 * 小米电视壳：WebView 承载与 Windows 端一致的前端 UI，
 * ExoPlayer 负责原生解码，Rust 核心负责网盘与媒体库。
 * 遥控器按键统一转为 JS KeyboardEvent，由前端焦点导航系统处理。
 */
class MainActivity : Activity() {

    private lateinit var webView: WebView
    private lateinit var root: FrameLayout
    private var playerView: PlayerView? = null
    private var player: ExoPlayer? = null

    // 缓冲速度浮层与画质标签：原生浮层（PlayerView 子视图），盖在视频画面之上
    private var bufferOverlay: TextView? = null
    private var qualityChip: TextView? = null
    // 带宽计：测量（挂接数据源工厂）与读取（ticker）共用同一实例，避免重复创建
    private var bandwidthMeter: DefaultBandwidthMeter? = null

    // 画质切换状态：fid 与原画偏好在 JS 桥转发 play_source 请求时截获记录
    @Volatile private var currentFid: String = ""
    @Volatile private var currentPreferOriginal: Boolean = true
    private var qualitySources: List<QualitySource> = emptyList()
    private var currentQualityIndex: Int = -1
    private var currentResolutionLabel: String = ""
    // 每次打开/切换播放源自增，用于丢弃过期的画质列表结果
    private var qualityGeneration: Int = 0

    // OK 键长按标记：出现重复事件即判定长按，本次手势只切换一次画质且不再派发 Enter
    private var okLongPressConsumed: Boolean = false

    private val uiHandler = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val progressTicker = object : Runnable {
        override fun run() {
            // 缓冲中同步刷新加载速度浮层（500ms 一次）
            updateBufferOverlay()
            emitProgress()
            uiHandler.postDelayed(this, 500)
        }
    }
    private var lastDuration: Double = -1.0
    private var lastPaused: Boolean = false

    // 保存最近一次视频区域矩形，画质切换重开播放器时复用
    private var lastRect: JSONObject? = null

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        RustBridge.init(filesDir.absolutePath)

        root = FrameLayout(this)
        webView = WebView(this)
        root.addView(
            webView,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )
        setContentView(root)

        webView.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = true
            allowContentAccess = true
            mediaPlaybackRequiresUserGesture = false
        }
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        webView.addJavascriptInterface(XcpJsBridge(), "XcpAndroid")
        webView.loadUrl("file:///android_asset/www/index.html")
    }

    // ---------------- 遥控器按键转 JS ----------------

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val qualityReady = player != null && qualitySources.size > 1
        // OK 键（画质列表就绪时）：短按在抬起瞬间派发 Enter，保持 JS 暂停/焦点确认语义；
        // 按住出现重复事件（约 400ms 后）判定为长按，循环切换一次画质
        if (qualityReady && isOkKey(event.keyCode)) {
            when (event.action) {
                KeyEvent.ACTION_DOWN ->
                    if (event.repeatCount == 0) {
                        okLongPressConsumed = false
                    } else if (!okLongPressConsumed) {
                        okLongPressConsumed = true
                        cycleQuality()
                    }
                KeyEvent.ACTION_UP -> {
                    if (!okLongPressConsumed) dispatchJsKey("Enter")
                    okLongPressConsumed = false
                }
            }
            return true
        }
        if (event.action == KeyEvent.ACTION_DOWN) {
            val keyCode = event.keyCode
            // 播放器打开且画质列表就绪时：菜单键/媒体快进键/色彩键直接循环切换画质
            if (qualityReady &&
                (
                    keyCode == KeyEvent.KEYCODE_MENU ||
                        keyCode == KeyEvent.KEYCODE_MEDIA_FAST_FORWARD ||
                        keyCode == KeyEvent.KEYCODE_PROG_YELLOW ||
                        keyCode == KeyEvent.KEYCODE_PROG_BLUE
                    )
            ) {
                cycleQuality()
                return true
            }
            val key = when (keyCode) {
                KeyEvent.KEYCODE_DPAD_UP -> "ArrowUp"
                KeyEvent.KEYCODE_DPAD_DOWN -> "ArrowDown"
                KeyEvent.KEYCODE_DPAD_LEFT -> "ArrowLeft"
                KeyEvent.KEYCODE_DPAD_RIGHT -> "ArrowRight"
                KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> "Enter"
                KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> " "
                else -> null
            }
            if (key != null) {
                dispatchJsKey(key)
                return true
            }
            if (keyCode == KeyEvent.KEYCODE_BACK) {
                webView.evaluateJavascript("window.__xcpBack && window.__xcpBack()", null)
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    private fun isOkKey(keyCode: Int): Boolean {
        return keyCode == KeyEvent.KEYCODE_DPAD_CENTER ||
            keyCode == KeyEvent.KEYCODE_ENTER ||
            keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER
    }

    private fun dispatchJsKey(key: String) {
        val js = """
            window.dispatchEvent(new KeyboardEvent('keydown', { key: '$key', bubbles: true, cancelable: true }));
        """.trimIndent()
        webView.evaluateJavascript(js, null)
    }

    // ---------------- JS 桥 ----------------

    inner class XcpJsBridge {
        @JavascriptInterface
        fun invoke(request: String): String {
            capturePlaySourceRequest(request)
            val result = RustBridge.invokeRaw(request)
            if (request.contains("\"library.refresh\"")) {
                scheduleCoverGeneration()
            }
            return result
        }

        @JavascriptInterface
        fun videoOpen(options: String) {
            runOnUiThread { openPlayer(JSONObject(options)) }
        }

        @JavascriptInterface
        fun videoSetRect(rect: String) {
            runOnUiThread { applyRect(JSONObject(rect)) }
        }

        @JavascriptInterface
        fun videoControl(action: String, value: Double) {
            runOnUiThread { controlPlayer(action, value) }
        }

        @JavascriptInterface
        fun videoClose() {
            runOnUiThread { closePlayer() }
        }

        @JavascriptInterface
        fun readLog(lines: Int): String {
            val today = java.text.SimpleDateFormat("yyyy-MM-dd", java.util.Locale.US).format(java.util.Date())
            val file = File(filesDir, "logs/xcp_$today.log")
            if (!file.exists()) return "今日暂无日志"
            val all = file.readLines()
            return all.takeLast(lines).joinToString("\n")
        }
    }

    /** 截获 JS 侧 player.play_source 请求，记录当前 fid 与原画偏好，供画质列表拉取使用 */
    private fun capturePlaySourceRequest(request: String) {
        try {
            val obj = JSONObject(request)
            if (obj.optString("command") != "player.play_source") return
            val payload = obj.optJSONObject("payload") ?: return
            val fid = payload.optString("fid")
            if (fid.isNotEmpty()) {
                currentFid = fid
                currentPreferOriginal = payload.optBoolean("prefer_original", true)
            }
        } catch (e: Exception) {
            // 请求解析失败不影响原有转发
        }
    }

    // ---------------- ExoPlayer ----------------

    /** JS 发起的标准打开流程：透传 url/cookie/进度，并异步拉取画质列表 */
    private fun openPlayer(options: JSONObject) {
        val url = options.getString("url")
        val cookie = options.optString("cookie", "")
        val start = options.optDouble("startPosition", 0.0)
        lastRect = options.getJSONObject("rect")
        // 新一轮打开：丢弃上一集画质状态（画质切换走 openPlayerInternal，不清列表）
        qualitySources = emptyList()
        currentQualityIndex = -1
        currentResolutionLabel = ""
        qualityGeneration++
        openPlayerInternal(url, cookie, start)
        if (currentFid.isNotEmpty()) {
            fetchQualitySources(currentFid, currentPreferOriginal)
        }
    }

    /**
     * 构建并启动播放器。
     * @param restoreSpeed 切换画质时恢复倍速（JS 首次打开由前端自行下发 speed）
     * @param restorePlaying 切换画质时恢复播放/暂停状态
     */
    private fun openPlayerInternal(
        url: String,
        cookie: String,
        startPosition: Double,
        restoreSpeed: Float = 1f,
        restorePlaying: Boolean = true,
    ) {
        closePlayer()
        // 带宽计只创建一次：既挂到数据源工厂做测量，又在 ticker 里读取估计值
        val meter = DefaultBandwidthMeter.Builder(this).build()
        bandwidthMeter = meter
        val dataSource = DefaultHttpDataSource.Factory()
            .setUserAgent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) quark-cloud-drive/3.14.0")
            .setDefaultRequestProperties(
                mapOf("Cookie" to cookie, "Referer" to "https://pan.quark.cn/"),
            )
            .setAllowCrossProtocolRedirects(true)
        // 数据源工厂不直接暴露 addTransferListener，
        // 通过 SAM 工厂把带宽计挂到每个新建的 HTTP 数据源上（须在 open 前挂接）
        val mediaSourceFactory = DefaultMediaSourceFactory(
            DataSource.Factory { dataSource.createDataSource().also { it.addTransferListener(meter) } },
        )

        val view = LayoutInflater.from(this).inflate(R.layout.player_view, root, false) as PlayerView
        bufferOverlay = view.findViewById(R.id.buffer_overlay)
        qualityChip = view.findViewById(R.id.quality_chip)
        val exo = ExoPlayer.Builder(this)
            .setMediaSourceFactory(mediaSourceFactory)
            .build()
            .apply {
                playWhenReady = restorePlaying
                if (restoreSpeed != 1f) setPlaybackSpeed(restoreSpeed)
                addListener(object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        when (playbackState) {
                            Player.STATE_BUFFERING -> showBufferOverlay()
                            else -> hideBufferOverlay()
                        }
                        if (playbackState == Player.STATE_ENDED) {
                            emitVideoEvent("""{"type":"end","reason":0}""")
                        }
                    }

                    override fun onPlayerError(error: PlaybackException) {
                        Log.e("XCP", "播放错误: ${error.message}")
                        hideBufferOverlay()
                        emitVideoEvent("""{"type":"end","reason":4}""")
                    }
                })
            }
        view.player = exo
        player = exo
        playerView = view
        root.addView(view)
        lastRect?.let { applyRect(it) }

        exo.setMediaItem(MediaItem.fromUri(url))
        if (startPosition > 1.0) exo.seekTo((startPosition * 1000).toLong())
        exo.prepare()

        lastDuration = -1.0
        uiHandler.removeCallbacks(progressTicker)
        uiHandler.post(progressTicker)
    }

    private fun applyRect(rect: JSONObject) {
        lastRect = rect
        val view = playerView ?: return
        val density = resources.displayMetrics.density
        val params = FrameLayout.LayoutParams(
            (rect.getDouble("width") * density).toInt().coerceAtLeast(1),
            (rect.getDouble("height") * density).toInt().coerceAtLeast(1),
        )
        params.leftMargin = (rect.getDouble("x") * density).toInt()
        params.topMargin = (rect.getDouble("y") * density).toInt()
        view.layoutParams = params
    }

    private fun controlPlayer(action: String, value: Double) {
        val exo = player ?: return
        when (action) {
            "toggle" -> if (exo.isPlaying) exo.pause() else exo.play()
            "pause" -> exo.pause()
            "resume" -> exo.play()
            "seek" -> exo.seekTo((value * 1000).toLong().coerceAtLeast(0))
            "seek_rel" -> exo.seekTo((exo.currentPosition + (value * 1000).toLong()).coerceAtLeast(0))
            "speed" -> exo.setPlaybackSpeed(value.toFloat().coerceIn(0.25f, 4f))
            "volume" -> exo.volume = (value / 100.0).toFloat().coerceIn(0f, 1f)
        }
    }

    private fun closePlayer() {
        uiHandler.removeCallbacks(progressTicker)
        player?.release()
        player = null
        playerView?.let { root.removeView(it) }
        playerView = null
        bufferOverlay = null
        qualityChip = null
        bandwidthMeter = null
    }

    private fun emitVideoEvent(json: String) {
        webView.evaluateJavascript("window.__xcpVideoEvent && window.__xcpVideoEvent($json)", null)
    }

    private fun emitProgress() {
        val exo = player ?: return
        val position = exo.currentPosition / 1000.0
        val duration = if (exo.duration > 0) exo.duration / 1000.0 else 0.0
        val paused = !exo.isPlaying
        emitVideoEvent("""{"type":"property","name":"time-pos","value":$position}""")
        if (duration != lastDuration) {
            lastDuration = duration
            emitVideoEvent("""{"type":"property","name":"duration","value":$duration}""")
        }
        if (paused != lastPaused) {
            lastPaused = paused
            emitVideoEvent("""{"type":"property","name":"pause","value":$paused}""")
        }
    }

    // ---------------- 缓冲速度浮层 ----------------

    private fun showBufferOverlay() {
        bufferOverlay?.let {
            it.text = "加载中…"
            it.visibility = View.VISIBLE
        }
    }

    private fun hideBufferOverlay() {
        bufferOverlay?.visibility = View.GONE
    }

    /** 缓冲中：读取带宽计估计值刷新浮层文本（bit/s 除以 8 转 B/s） */
    private fun updateBufferOverlay() {
        val overlay = bufferOverlay ?: return
        if (overlay.visibility != View.VISIBLE) return
        val meter = bandwidthMeter ?: return
        val bitsPerSecond = meter.bitrateEstimate
        overlay.text = if (bitsPerSecond > 0) formatSpeed(bitsPerSecond) else "加载中…"
    }

    /** 网速格式化：≥1MB/s 显示 MB/s（一位小数），否则显示 KB/s */
    private fun formatSpeed(bitsPerSecond: Long): String {
        val bytesPerSecond = bitsPerSecond / 8.0
        return if (bytesPerSecond >= 1_000_000) {
            String.format(Locale.US, "加载中 %.1f MB/s", bytesPerSecond / 1_000_000)
        } else {
            String.format(Locale.US, "加载中 %.0f KB/s", bytesPerSecond / 1_000)
        }
    }

    // ---------------- 画质切换 ----------------

    /** 异步调用 player.play_catalog 拉取当前视频的可切换画质列表 */
    private fun fetchQualitySources(fid: String, preferOriginal: Boolean) {
        val gen = qualityGeneration
        scope.launch {
            try {
                val request = JSONObject()
                    .put("command", "player.play_catalog")
                    .put("payload", JSONObject().put("fid", fid).put("prefer_original", preferOriginal))
                val resp = JSONObject(RustBridge.invokeRaw(request.toString()))
                if (!resp.optBoolean("ok")) {
                    Log.w("XCP", "获取画质列表失败: ${resp.optString("error")}")
                    return@launch
                }
                val data = resp.optJSONObject("data") ?: return@launch
                val sources = mutableListOf<QualitySource>()
                val arr = data.optJSONArray("sources")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        val s = arr.optJSONObject(i) ?: continue
                        val sUrl = s.optString("url")
                        if (sUrl.isNotEmpty()) {
                            sources.add(
                                QualitySource(
                                    url = sUrl,
                                    resolution = s.optString("resolution"),
                                    cookie = s.optString("cookie"),
                                    isOriginal = s.optBoolean("is_original"),
                                ),
                            )
                        }
                    }
                }
                if (sources.isEmpty()) return@launch
                // 按清晰度从高到低排序，并按分辨率去重
                val sorted = sources.distinctBy { it.signature }.sortedBy { qualityRank(it.resolution) }
                // 与当前正在播放的源对齐（play_catalog 的 current 即当前画质）
                var index = -1
                var label = ""
                data.optJSONObject("current")?.let { cur ->
                    val sig = cur.optString("resolution") + "|" + cur.optBoolean("is_original")
                    index = sorted.indexOfFirst { it.signature == sig }
                    label = resolutionLabel(cur.optString("resolution"), cur.optBoolean("is_original"))
                }
                runOnUiThread {
                    // 播放器已关闭、已换集或已手动切换画质时丢弃过期结果
                    if (player == null || currentFid != fid || gen != qualityGeneration) return@runOnUiThread
                    qualitySources = sorted
                    currentQualityIndex = index
                    if (label.isNotEmpty()) currentResolutionLabel = label
                    updateQualityChip()
                }
            } catch (e: Exception) {
                Log.w("XCP", "获取画质列表异常: ${e.message}")
            }
        }
    }

    /** 遥控器触发：循环切换到下一个画质源，记录进度/倍速/暂停状态后重开播放器 */
    private fun cycleQuality() {
        val exo = player ?: return
        val sources = qualitySources
        if (sources.size < 2) return
        val nextIndex = if (currentQualityIndex < 0) 0 else (currentQualityIndex + 1) % sources.size
        val target = sources[nextIndex]
        val fromLabel = if (currentQualityIndex in sources.indices) qualityLabel(sources[currentQualityIndex]) else currentResolutionLabel
        val positionSec = exo.currentPosition / 1000.0
        val speed = exo.playbackParameters.speed
        val wasPlaying = exo.playWhenReady
        qualityGeneration++
        currentQualityIndex = nextIndex
        currentResolutionLabel = qualityLabel(target)
        Log.i("XCP", "切换画质 $fromLabel -> ${currentResolutionLabel}，进度 ${positionSec}s")
        openPlayerInternal(target.url, target.cookie, positionSec, speed, wasPlaying)
        updateQualityChip()
    }

    private fun updateQualityChip() {
        val chip = qualityChip ?: return
        val sources = qualitySources
        if (player == null || sources.isEmpty()) {
            chip.visibility = View.GONE
            return
        }
        val label = if (currentQualityIndex in sources.indices) qualityLabel(sources[currentQualityIndex]) else currentResolutionLabel
        val hint = if (sources.size > 1) "（长按OK切换）" else ""
        chip.text = "画质 · $label$hint"
        chip.visibility = View.VISIBLE
    }

    /** 清晰度排序权重：原画 > 4K > 2K > 超清 > 高清 > 标清 > 流畅 */
    private fun qualityRank(resolution: String): Int = when (resolution.lowercase(Locale.US)) {
        "original" -> 0
        "4k" -> 1
        "2k" -> 2
        "super" -> 3
        "high" -> 4
        "normal" -> 5
        "low" -> 6
        else -> 90
    }

    private fun qualityLabel(source: QualitySource): String {
        return resolutionLabel(source.resolution, source.isOriginal)
    }

    /** 分辨率英文值转中文标签 */
    private fun resolutionLabel(resolution: String, isOriginal: Boolean): String {
        if (isOriginal) return "原画"
        return when (resolution.lowercase(Locale.US)) {
            "original" -> "原画"
            "4k" -> "4K"
            "2k" -> "2K"
            "super" -> "超清"
            "high" -> "高清"
            "normal" -> "标清"
            "low" -> "流畅"
            else -> resolution.uppercase(Locale.US)
        }
    }

    /** play_catalog 返回的单个可切换源（同 PlaySource 结构） */
    private data class QualitySource(
        val url: String,
        val resolution: String,
        val cookie: String,
        val isOriginal: Boolean,
    ) {
        /** 分辨率 + 是否原画 唯一标识一种画质 */
        val signature: String get() = "$resolution|$isOriginal"
    }

    // ---------------- 原生截帧封面 ----------------

    /** 扫描完成后由 JS 侧间接触发：invoke(library.refresh) 后启动协程 */
    private fun scheduleCoverGeneration() {
        scope.launch {
            // 等待扫描结束（最长约 30 分钟）
            var attempts = 0
            var phase = ""
            while (attempts < 600) {
                val status = JSONObject(RustBridge.invoke("library.scan_status"))
                val data = status.optJSONObject("data") ?: break
                phase = data.optString("phase")
                val running = data.optBoolean("running")
                if (!running && phase == "done") break
                if (!running && phase == "error") break
                // 扫描进行中或尚未真正开始（idle，扫描可能刚被触发）时继续等待
                delay(3000)
                attempts++
            }
            // 仅扫描真正完成（phase == done）才发起封面任务；idle/error 状态直接跳过
            if (phase == "done") {
                generateCovers()
            }
        }
    }

    private fun generateCovers() {
        try {
            val coverDir = File(filesDir, "covers").apply { mkdirs() }
            while (true) {
                val pending = JSONObject(RustBridge.invoke("library.pending_covers", "{\"limit\":30}"))
                if (!pending.getBoolean("ok")) return
                val episodes = pending.getJSONArray("data")
                if (episodes.length() == 0) break

                for (i in 0 until episodes.length()) {
                    val ep = episodes.getJSONObject(i)
                    val fid = ep.getString("fid")
                    val output = File(coverDir, "$fid.jpg")
                    val ok = captureFrame(fid, ep.optDouble("duration", 0.0), output)
                    RustBridge.invoke(
                        "library.set_cover",
                        JSONObject().put("fid", fid).put("path", if (ok) output.absolutePath else "").toString(),
                    )
                }
            }
        } catch (e: Exception) {
            Log.w("XCP", "封面生成异常: ${e.message}")
        }
    }

    private fun captureFrame(fid: String, duration: Double, output: File): Boolean {
        return try {
            val sourceResp = JSONObject(RustBridge.invoke("player.play_source", "{\"fid\":\"$fid\",\"prefer_original\":true}"))
            if (!sourceResp.getBoolean("ok")) return false
            val source = sourceResp.getJSONObject("data")
            val retriever = MediaMetadataRetriever()
            retriever.setDataSource(
                source.getString("url"),
                mapOf("Cookie" to source.getString("cookie"), "Referer" to "https://pan.quark.cn/"),
            )
            val timeUs = if (duration > 30) (duration * 0.2 * 1_000_000).toLong() else 5_000_000L
            val frame: Bitmap? = retriever.getFrameAtTime(timeUs, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
            if (frame == null) {
                retriever.release()
                return false
            }
            FileOutputStream(output).use { out ->
                frame.compress(Bitmap.CompressFormat.JPEG, 85, out)
            }
            frame.recycle()
            retriever.release()
            true
        } catch (e: Exception) {
            Log.w("XCP", "截帧失败 fid=$fid: ${e.message}")
            false
        }
    }

    override fun onDestroy() {
        closePlayer()
        webView.destroy()
        super.onDestroy()
    }
}
