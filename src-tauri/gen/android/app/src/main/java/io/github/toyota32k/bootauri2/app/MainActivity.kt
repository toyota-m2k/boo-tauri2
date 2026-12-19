package io.github.toyota32k.bootauri2.app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Bundle
import android.util.Log
import android.view.WindowManager

class MainActivity : TauriActivity() {
    private var multicastLock: WifiManager.MulticastLock? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // mDNS / マルチキャスト UDP 受信のために MulticastLock を取得する。
        // これを取らないと Android はバッテリー節約のためマルチキャストパケットをドロップする。
        try {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
            multicastLock = wifi.createMulticastLock("bootauri2-mdns").apply {
                setReferenceCounted(true)
                acquire()
            }
            Log.i("BooTauri", "MulticastLock acquired")
        } catch (e: Exception) {
            Log.w("BooTauri", "MulticastLock failed: ${e.message}")
        }
    }

    override fun onDestroy() {
        try {
            multicastLock?.let {
                if (it.isHeld) it.release()
            }
        } catch (_: Exception) {}
        multicastLock = null
        super.onDestroy()
    }

    /**
     * 画面キャプチャ保護（FLAG_SECURE）の ON/OFF を切り替える。
     * Rust の screen_guard::set_content_protection から JNI 経由で呼ばれる。
     * WindowManager の操作は UI スレッドで行う必要があるため runOnUiThread する。
     */
    @Suppress("unused")
    fun setContentSecure(enabled: Boolean) {
        runOnUiThread {
            try {
                if (enabled) {
                    window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
                } else {
                    window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
                }
                Log.i("BooTauri", "setContentSecure($enabled)")
            } catch (e: Exception) {
                Log.w("BooTauri", "setContentSecure failed: ${e.message}")
            }
        }
    }
}
