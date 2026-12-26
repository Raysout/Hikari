package com.hikari.player

import android.app.Activity
import android.app.PictureInPictureParams
import android.app.UiModeManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.speech.RecognizerIntent
import android.util.Rational
import android.view.Gravity
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.activity.result.ActivityResult
import androidx.annotation.OptIn
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class InitPlayerArgs {
    var cacheMb: Int = 64
}

@InvokeArg
class LoadArgs {
    var url: String = ""
    var headers: Map<String, String> = emptyMap()
    var startSec: Double = 0.0
}

@InvokeArg
class PausedArgs {
    var paused: Boolean = false
}

@InvokeArg
class SeekArgs {
    var positionSec: Double = 0.0
    var relative: Boolean = false
}

@InvokeArg
class SpeedArgs {
    var speed: Double = 1.0
}

@InvokeArg
class VolumeArgs {
    var volume: Int = 100
}

@InvokeArg
class FlagArgs {
    var enabled: Boolean = false
}

@InvokeArg
class BrightnessArgs {
    var value: Float = -1f
}

@InvokeArg
class VoiceSearchArgs {
    var lang: String = "ru-RU"
    var prompt: String = ""
}

@OptIn(UnstableApi::class)
@TauriPlugin
class HikariPlayerPlugin(private val activity: Activity) : Plugin(activity) {
    private var player: ExoPlayer? = null
    private var mediaSession: MediaSession? = null
    private var textureView: TextureView? = null
    private var backdropView: View? = null
    private var webViewRef: WebView? = null
    private var parentLayoutListener: View.OnLayoutChangeListener? = null
    private var currentVideoWidth = 0
    private var currentVideoHeight = 0
    private var currentPixelRatio = 1f
    private var audioManager: AudioManager? = null
    private var focusRequest: AudioFocusRequest? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    private var progressRunnable: Runnable? = null

    companion object {
        @Volatile
        private var activeInstance: HikariPlayerPlugin? = null

        fun notifyPipChanged(inPip: Boolean) {
            activeInstance?.handlePipStateChanged(inPip)
        }

        fun isPlayerActive(): Boolean {
            return activeInstance?.player != null
        }

        fun dispatchMediaKey(action: String): Boolean {
            val instance = activeInstance ?: return false
            if (instance.player == null) return false
            instance.emitMediaKey(action)
            return true
        }

        fun dispatchVoiceSearchShortcut(): Boolean {
            val instance = activeInstance ?: return false
            if (instance.player != null) return false
            instance.mainHandler.post {
                instance.trigger("voiceSearchShortcut", JSObject())
            }
            return true
        }
    }

    private fun isTvDevice(): Boolean {
        val uiModeManager = activity.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        val isTvUiMode = uiModeManager?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
        val pm = activity.packageManager
        val hasLeanback = pm.hasSystemFeature(PackageManager.FEATURE_LEANBACK) ||
            pm.hasSystemFeature("android.hardware.type.television")
        return isTvUiMode || hasLeanback
    }

    private fun setKeepScreenOn(keep: Boolean) {
        if (keep) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        textureView?.keepScreenOn = keep
    }

    private fun emitMediaKey(action: String) {
        mainHandler.post {
            val ev = JSObject()
            ev.put("action", action)
            trigger("mediaKey", ev)
        }
    }

    override fun load(webView: WebView) {
        super.load(webView)
        webViewRef = webView
        activeInstance = this
        audioManager = activity.getSystemService(Activity.AUDIO_SERVICE) as? AudioManager
        if (isTvDevice()) {
            mainHandler.post {
                webView.isFocusable = true
                webView.isFocusableInTouchMode = true
                webView.requestFocus()
            }
        }
    }

    @Command
    fun getDeviceInfo(invoke: Invoke) {
        val res = JSObject()
        res.put("isTv", isTvDevice())
        res.put("sdkInt", Build.VERSION.SDK_INT)
        invoke.resolve(res)
    }

    @Command
    fun startVoiceSearch(invoke: Invoke) {
        val args = invoke.parseArgs(VoiceSearchArgs::class.java)
        val localeTag = when {
            args.lang.isBlank() -> "ru-RU"
            args.lang.equals("ru", ignoreCase = true) -> "ru-RU"
            args.lang.equals("en", ignoreCase = true) -> "en-US"
            else -> args.lang
        }
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, localeTag)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_PREFERENCE, localeTag)
            putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            if (args.prompt.isNotBlank()) {
                putExtra(RecognizerIntent.EXTRA_PROMPT, args.prompt)
            }
        }
        try {
            startActivityForResult(invoke, intent, "onVoiceSearchResult")
        } catch (_: ActivityNotFoundException) {
            invoke.reject("Voice search is not available on this device")
        } catch (e: Exception) {
            invoke.reject(e.message ?: "Failed to launch voice search")
        }
    }

    @ActivityCallback
    fun onVoiceSearchResult(invoke: Invoke, result: ActivityResult) {
        val res = JSObject()
        if (result.resultCode == Activity.RESULT_OK) {
            val matches = result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)
            res.put("text", matches?.firstOrNull()?.trim() ?: "")
            res.put("cancelled", false)
        } else {
            res.put("text", "")
            res.put("cancelled", true)
        }
        invoke.resolve(res)
    }

    @Command
    fun initPlayer(invoke: Invoke) {
        val args = invoke.parseArgs(InitPlayerArgs::class.java)
        mainHandler.post {
            try {
                ensurePlayer(args.cacheMb)
                invoke.resolve()
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Failed to init ExoPlayer")
            }
        }
    }

    @Command
    fun load(invoke: Invoke) {
        val args = invoke.parseArgs(LoadArgs::class.java)
        mainHandler.post {
            try {
                val p = player ?: ensurePlayer(64)
                val headers = args.headers.toMutableMap()
                val ua = headers.remove("User-Agent")
                    ?: "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36"

                val httpFactory = DefaultHttpDataSource.Factory()
                    .setUserAgent(ua)
                    .setAllowCrossProtocolRedirects(true)
                    .setConnectTimeoutMs(12_000)
                    .setReadTimeoutMs(20_000)

                if (headers.isNotEmpty()) {
                    httpFactory.setDefaultRequestProperties(headers)
                }

                val dataSourceFactory = DefaultDataSource.Factory(activity, httpFactory)
                val mediaSourceFactory = DefaultMediaSourceFactory(dataSourceFactory)

                val rawUrl = args.url.trim()
                val normalizedUrl = if (rawUrl.startsWith("//")) "https:$rawUrl" else rawUrl
                val uri = if (normalizedUrl.startsWith("/")) {
                    Uri.fromFile(File(normalizedUrl))
                } else {
                    Uri.parse(normalizedUrl)
                }

                val mediaSource = mediaSourceFactory.createMediaSource(MediaItem.fromUri(uri))
                p.setMediaSource(mediaSource)
                if (args.startSec > 2.0) {
                    p.seekTo((args.startSec * 1000.0).toLong())
                }
                setKeepScreenOn(true)
                p.prepare()
                requestAudioFocus()
                p.playWhenReady = true
                updateAutoPip(true)
                invoke.resolve()
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Failed to load stream")
            }
        }
    }

    @Command
    fun setPaused(invoke: Invoke) {
        val args = invoke.parseArgs(PausedArgs::class.java)
        mainHandler.post {
            player?.let { p ->
                p.playWhenReady = !args.paused
                updateAutoPip(!args.paused)
                emitState(paused = args.paused)
            }
            invoke.resolve()
        }
    }

    @Command
    fun seek(invoke: Invoke) {
        val args = invoke.parseArgs(SeekArgs::class.java)
        mainHandler.post {
            player?.let { p ->
                val targetMs = if (args.relative) {
                    (p.currentPosition + (args.positionSec * 1000.0).toLong()).coerceAtLeast(0L)
                } else {
                    (args.positionSec * 1000.0).toLong().coerceAtLeast(0L)
                }
                p.seekTo(targetMs)
            }
            invoke.resolve()
        }
    }

    @Command
    fun setSpeed(invoke: Invoke) {
        val args = invoke.parseArgs(SpeedArgs::class.java)
        mainHandler.post {
            player?.playbackParameters = PlaybackParameters(args.speed.toFloat().coerceIn(0.25f, 3.0f))
            invoke.resolve()
        }
    }

    @Command
    fun setVolume(invoke: Invoke) {
        val args = invoke.parseArgs(VolumeArgs::class.java)
        mainHandler.post {
            player?.volume = (args.volume.toFloat() / 100f).coerceIn(0f, 1.0f)
            invoke.resolve()
        }
    }

    @Command
    fun enterPip(invoke: Invoke) {
        val args = invoke.parseArgs(FlagArgs::class.java)
        mainHandler.post {
            if (!isTvDevice() && args.enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val params = buildPipParams(true)
                if (params != null && activity.enterPictureInPictureMode(params)) {
                    handlePipStateChanged(true)
                }
            }
            invoke.resolve()
        }
    }

    @Command
    fun setLandscape(invoke: Invoke) {
        val args = invoke.parseArgs(FlagArgs::class.java)
        mainHandler.post {
            val controller = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            val tvMode = isTvDevice()
            if (args.enabled) {
                if (!tvMode) {
                    activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                }
                controller.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                if (!tvMode) {
                    activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                }
                controller.show(WindowInsetsCompat.Type.systemBars())
            }
            invoke.resolve()
        }
    }

    @Command
    fun setBrightness(invoke: Invoke) {
        val args = invoke.parseArgs(BrightnessArgs::class.java)
        mainHandler.post {
            if (!isTvDevice()) {
                val lp = activity.window.attributes
                lp.screenBrightness = if (args.value < 0f) -1f else args.value.coerceIn(0.05f, 1.0f)
                activity.window.attributes = lp
            }
            invoke.resolve()
        }
    }

    @Command
    fun destroyPlayer(invoke: Invoke) {
        mainHandler.post {
            teardownPlayer()
            invoke.resolve()
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            handlePipStateChanged(activity.isInPictureInPictureMode)
        }
    }

    override fun onResume(activity: AppCompatActivity) {
        super.onResume(activity)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            handlePipStateChanged(activity.isInPictureInPictureMode)
        }
    }

    override fun onStop(activity: AppCompatActivity) {
        super.onStop(activity)
        val isPip = Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && activity.isInPictureInPictureMode
        if (!isPip) {
            player?.let { p ->
                if (p.isPlaying) {
                    p.playWhenReady = false
                }
            }
        }
    }

    private fun handlePipStateChanged(inPip: Boolean) {
        mainHandler.post {
            webViewRef?.visibility = if (inPip && player != null) View.INVISIBLE else View.VISIBLE
            updateVideoLayout()
            val ev = JSObject()
            ev.put("isPip", inPip)
            trigger("pip", ev)
        }
    }

    private fun ensurePlayer(cacheMb: Int): ExoPlayer {
        player?.let { return it }

        val webView = webViewRef ?: throw IllegalStateException("WebView not ready")
        val parent = webView.parent as? ViewGroup ?: throw IllegalStateException("WebView has no parent")

        webView.setBackgroundColor(Color.TRANSPARENT)

        val blackBg = View(activity).apply {
            setBackgroundColor(Color.BLACK)
            isFocusable = false
            isFocusableInTouchMode = false
        }
        val tv = TextureView(activity).apply {
            isFocusable = false
            isFocusableInTouchMode = false
        }

        val bgLp = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )
        val surfLp = FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
            Gravity.CENTER,
        )

        val webIndex = parent.indexOfChild(webView).coerceAtLeast(0)
        parent.addView(blackBg, webIndex, bgLp)
        parent.addView(tv, webIndex + 1, surfLp)
        webView.bringToFront()
        if (isTvDevice()) {
            webView.isFocusable = true
            webView.isFocusableInTouchMode = true
            webView.requestFocus()
        }

        backdropView = blackBg
        textureView = tv
        currentVideoWidth = 0
        currentVideoHeight = 0
        currentPixelRatio = 1f

        val layoutListener = View.OnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            updateVideoLayout()
        }
        parent.addOnLayoutChangeListener(layoutListener)
        parentLayoutListener = layoutListener

        val maxCacheMb = if (isTvDevice()) 40 else 64
        val targetBytes = cacheMb.coerceIn(16, maxCacheMb) * 1024 * 1024
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(12_000, 40_000, 1_500, 3_000)
            .setTargetBufferBytes(targetBytes)
            .setPrioritizeTimeOverSizeThresholds(false)
            .build()

        val exo = ExoPlayer.Builder(activity)
            .setLoadControl(loadControl)
            .build()

        exo.setVideoTextureView(tv)
        exo.addListener(object : Player.Listener {
            override fun onVideoSizeChanged(videoSize: VideoSize) {
                currentVideoWidth = videoSize.width
                currentVideoHeight = videoSize.height
                currentPixelRatio = if (videoSize.pixelWidthHeightRatio > 0f) videoSize.pixelWidthHeightRatio else 1f
                updateVideoLayout()
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED) {
                    setKeepScreenOn(false)
                    emitState(eof = true)
                } else if (playbackState == Player.STATE_READY) {
                    val dur = if (exo.duration > 0) exo.duration / 1000.0 else null
                    emitState(durationSec = dur)
                }
            }

            override fun onIsPlayingChanged(isPlaying: Boolean) {
                setKeepScreenOn(isPlaying)
                emitState(paused = !isPlaying)
                updateAutoPip(isPlaying)
            }

            override fun onPlayerError(error: PlaybackException) {
                setKeepScreenOn(false)
                emitState(error = error.localizedMessage ?: error.errorCodeName)
            }
        })

        mediaSession?.release()
        mediaSession = try {
            MediaSession.Builder(activity, exo)
                .setId("hikari_player_${System.currentTimeMillis()}")
                .build()
        } catch (_: Exception) {
            null
        }

        player = exo
        startProgressLoop()
        return exo
    }

    private fun updateVideoLayout() {
        val tv = textureView ?: return
        val parent = tv.parent as? View ?: return
        val pw = parent.width
        val ph = parent.height
        val vw = currentVideoWidth
        val vh = currentVideoHeight
        if (pw <= 0 || ph <= 0 || vw <= 0 || vh <= 0) return

        val videoAspect = (vw.toFloat() * currentPixelRatio) / vh.toFloat()
        val viewAspect = pw.toFloat() / ph.toFloat()

        val targetW: Int
        val targetH: Int
        if (viewAspect > videoAspect) {
            targetH = ph
            targetW = (ph * videoAspect).toInt().coerceAtLeast(1)
        } else {
            targetW = pw
            targetH = (pw / videoAspect).toInt().coerceAtLeast(1)
        }

        val lp = tv.layoutParams as? FrameLayout.LayoutParams ?: return
        if (lp.width != targetW || lp.height != targetH) {
            lp.width = targetW
            lp.height = targetH
            lp.gravity = Gravity.CENTER
            tv.layoutParams = lp
        }
    }

    private fun startProgressLoop() {
        stopProgressLoop()
        val runnable = object : Runnable {
            override fun run() {
                player?.let { p ->
                    val posSec = p.currentPosition / 1000.0
                    val durSec = if (p.duration > 0) p.duration / 1000.0 else null
                    emitState(timePos = posSec, durationSec = durSec)
                    mainHandler.postDelayed(this, 500)
                }
            }
        }
        progressRunnable = runnable
        mainHandler.postDelayed(runnable, 500)
    }

    private fun stopProgressLoop() {
        progressRunnable?.let { mainHandler.removeCallbacks(it) }
        progressRunnable = null
    }

    private fun emitState(
        paused: Boolean? = null,
        timePos: Double? = null,
        durationSec: Double? = null,
        eof: Boolean? = null,
        error: String? = null,
    ) {
        val obj = JSObject()
        paused?.let { obj.put("paused", it) }
        timePos?.let { obj.put("timePos", it) }
        durationSec?.let { obj.put("duration", it) }
        eof?.let { obj.put("eof", it) }
        error?.let { obj.put("error", it) }
        trigger("state", obj)
    }

    private fun buildPipParams(autoEnter: Boolean): PictureInPictureParams? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return null
        val builder = PictureInPictureParams.Builder()
            .setAspectRatio(Rational(16, 9))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setAutoEnterEnabled(autoEnter)
        }
        return builder.build()
    }

    private fun updateAutoPip(playing: Boolean) {
        if (isTvDevice()) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            buildPipParams(playing)?.let { params ->
                try {
                    activity.setPictureInPictureParams(params)
                } catch (_: Exception) {
                }
            }
        }
    }

    private fun requestAudioFocus() {
        val am = audioManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val req = focusRequest ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                        .build()
                )
                .setOnAudioFocusChangeListener { change ->
                    if (change == AudioManager.AUDIOFOCUS_LOSS ||
                        change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT
                    ) {
                        mainHandler.post { player?.playWhenReady = false }
                    }
                }
                .build()
                .also { focusRequest = it }
            am.requestAudioFocus(req)
        }
    }

    private fun teardownPlayer() {
        stopProgressLoop()
        setKeepScreenOn(false)
        updateAutoPip(false)
        mediaSession?.release()
        mediaSession = null
        player?.setVideoTextureView(null)
        player?.release()
        player = null
        (textureView?.parent as? ViewGroup)?.let { parent ->
            parentLayoutListener?.let { parent.removeOnLayoutChangeListener(it) }
            parent.removeView(textureView)
        }
        parentLayoutListener = null
        backdropView?.let { bv -> (bv.parent as? ViewGroup)?.removeView(bv) }
        textureView = null
        backdropView = null
        webViewRef?.let { wv ->
            wv.visibility = View.VISIBLE
            wv.setBackgroundColor(Color.parseColor("#0c0e16"))
            if (isTvDevice()) {
                wv.requestFocus()
            }
        }
        val controller = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
        if (!isTvDevice()) {
            activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        controller.show(WindowInsetsCompat.Type.systemBars())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            focusRequest?.let { audioManager?.abandonAudioFocusRequest(it) }
        }
    }
}
