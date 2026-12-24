// SPDX-License-Identifier: GPL-3.0-only
// Ersetzt die MainActivity aus `tauri android init` (android-init.ps1 übernimmt die package-Zeile der Vorlage).
//
// Edge-to-Edge: Die Webview liegt zwischen Status- und Navigationsleiste (Abstände aus den WindowInsets, auch
// für die Tastatur). Die Flächen hinter den Leisten malt LeistenFarben in den Farben, die die Seite meldet:
// oben die Farbe ihres Kopfs (Steuerseite: Navy), sonst den Seitengrund; unten immer den Seitengrund. Die Symbole
// der Leisten werden dunkel auf hellem und hell auf dunklem Grund. Gemeldet wird über MbpcLeiste.farben(oben,
// unten); das Skript dazu schickt der Rust-Teil nach jedem Seitenaufruf (LEISTEN_SKRIPT in src/lib.rs).
package at.foryou.solutions.mbpc

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.content.ContextCompat
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
    private val leisten = LeistenFarben()

    override fun onCreate(savedInstanceState: Bundle?) {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION")
        window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION")
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) window.isNavigationBarContrastEnforced = false

        val grund = ContextCompat.getColor(this, R.color.bg)
        leisten.oben = grund
        leisten.unten = grund
        val inhalt = findViewById<View>(android.R.id.content)
        inhalt.background = leisten
        ViewCompat.setOnApplyWindowInsetsListener(inhalt) { v, insets ->
            val r = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val tastatur = insets.getInsets(WindowInsetsCompat.Type.ime())
            v.setPadding(r.left, r.top, r.right, maxOf(r.bottom, tastatur.bottom))
            leisten.hoehe = r.top
            leisten.invalidateSelf()
            WindowInsetsCompat.CONSUMED
        }
        symbole()
    }

    override fun onWebViewCreate(webView: WebView) {
        webView.addJavascriptInterface(Bruecke(), "MbpcLeiste")
    }

    /** Für jede Seite erreichbar; nimmt nur zwei CSS-Farben an und ändert nichts außer den Leisten. */
    private inner class Bruecke {
        @JavascriptInterface
        fun farben(oben: String, unten: String) {
            val o = cssFarbe(oben) ?: return
            val u = cssFarbe(unten) ?: o
            runOnUiThread {
                leisten.oben = o
                leisten.unten = u
                leisten.invalidateSelf()
                symbole()
            }
        }
    }

    /** isAppearanceLight… = dunkle Symbole für hellen Grund */
    private fun symbole() {
        val c = WindowCompat.getInsetsController(window, window.decorView)
        c.isAppearanceLightStatusBars = hell(leisten.oben)
        c.isAppearanceLightNavigationBars = hell(leisten.unten)
    }

    private fun hell(farbe: Int) = ColorUtils.calculateLuminance(farbe) > 0.5

    /** „rgb(r, g, b)“ bzw. „rgba(r, g, b, a)“ aus getComputedStyle; durchsichtig oder unlesbar = null */
    private fun cssFarbe(css: String): Int? {
        val m = Regex("""rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:\s*[,/]\s*([\d.]+))?\s*\)""").find(css) ?: return null
        val (r, g, b) = m.destructured
        val a = m.groups[4]?.value?.toFloatOrNull() ?: 1f
        if (a < 0.5f) return null
        return Color.rgb(r.toInt().coerceIn(0, 255), g.toInt().coerceIn(0, 255), b.toInt().coerceIn(0, 255))
    }
}

/** Hintergrund des Inhaltsbereichs: oben ein Streifen in Höhe der Statusleiste, darunter der Seitengrund */
private class LeistenFarben : Drawable() {
    var oben = 0
    var unten = 0
    var hoehe = 0
    private val stift = Paint()

    override fun draw(canvas: Canvas) {
        canvas.drawColor(unten)
        stift.color = oben
        canvas.drawRect(0f, 0f, bounds.width().toFloat(), hoehe.toFloat(), stift)
    }

    override fun setAlpha(alpha: Int) {}

    override fun setColorFilter(colorFilter: ColorFilter?) {}

    @Deprecated("Pflicht-Überschreibung von Drawable")
    override fun getOpacity() = PixelFormat.OPAQUE
}
