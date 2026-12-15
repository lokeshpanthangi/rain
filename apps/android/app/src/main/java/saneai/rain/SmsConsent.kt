package saneai.rain

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import androidx.activity.result.ActivityResultLauncher
import androidx.core.content.ContextCompat
import com.google.android.gms.auth.api.phone.SmsRetriever
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Status
import uniffi.rain_core.signInCodeInText

/**
 * Android's one-message consent: when a sign-in started in RAIN's browser
 * asks for a code, the phone asks the person whether RAIN may read the one
 * text that just came. Needs no permission to read texts, so the site build
 * can fill codes too. The message is checked by the core's rules and the
 * code goes to the page; nothing is kept.
 */
object SmsConsent {
    /** Set by the app's screen, which shows Android's consent sheet. */
    var launcher: ActivityResultLauncher<Intent>? = null
    @Volatile private var site: String? = null
    private var receiver: BroadcastReceiver? = null

    fun start(context: Context, forSite: String) {
        site = forSite
        val app = context.applicationContext
        runCatching { SmsRetriever.getClient(app).startSmsUserConsent(null) }
        if (receiver != null) return
        val r = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context, intent: Intent) {
                if (intent.action != SmsRetriever.SMS_RETRIEVED_ACTION) return
                val extras = intent.extras ?: return
                @Suppress("DEPRECATION")
                val status = extras.get(SmsRetriever.EXTRA_STATUS) as? Status ?: return
                if (status.statusCode != CommonStatusCodes.SUCCESS) return
                val consent: Intent = (if (Build.VERSION.SDK_INT >= 33) {
                    extras.getParcelable(SmsRetriever.EXTRA_CONSENT_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION") extras.getParcelable(SmsRetriever.EXTRA_CONSENT_INTENT)
                }) ?: return
                // Only Google Play services' own consent sheet.
                val target = consent.resolveActivity(ctx.packageManager) ?: return
                if (target.packageName != "com.google.android.gms") return
                consent.flags = consent.flags and
                    (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION).inv()
                runCatching { launcher?.launch(consent) }
            }
        }
        receiver = r
        ContextCompat.registerReceiver(
            app, r, IntentFilter(SmsRetriever.SMS_RETRIEVED_ACTION),
            SmsRetriever.SEND_PERMISSION, null, ContextCompat.RECEIVER_EXPORTED,
        )
    }

    /** The person allowed the one message. */
    fun result(data: Intent?) {
        val body = data?.getStringExtra(SmsRetriever.EXTRA_SMS_MESSAGE) ?: return
        val s = site ?: return
        val found = runCatching { signInCodeInText(s, "", body) }.getOrNull() ?: return
        Browser.codeFound(found)
    }
}
