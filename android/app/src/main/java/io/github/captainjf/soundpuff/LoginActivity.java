package io.github.captainjf.soundpuff;

import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

/**
 * Signing in: soundcloud.com's own sign-in page in a WebView (the app never sees the
 * password). Once the site has set its oauth_token cookie, the token goes to Rust and this
 * screen closes. The desktop app does the same in its own window.
 */
public class LoginActivity extends Activity {
    private static final String SITE = "https://soundcloud.com";
    private final Handler handler = new Handler(Looper.getMainLooper());
    private boolean done;
    private FrameLayout root;

    private final Runnable poll = new Runnable() {
        @Override public void run() {
            if (done) return;
            String token = token();
            if (token != null) {
                done = true;
                CookieManager.getInstance().flush();
                Bridge.onLogin(token);
                finish();
                return;
            }
            handler.postDelayed(this, 700);
        }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        root = new FrameLayout(this);
        root.setFitsSystemWindows(true);
        WebView web = newWeb();
        root.addView(web);
        setContentView(root);
        CookieManager.getInstance().setAcceptCookie(true);
        web.loadUrl(SITE + "/signin");
        handler.postDelayed(poll, 1000);
    }

    /**
     * A page view set up like a browser: Google and Apple sign in in a popup window, which
     * opens as another view on top and goes when it closes itself. The "; wv" mark is taken
     * out of the user agent, since Google refuses sign-in in views that carry it.
     */
    private WebView newWeb() {
        WebView web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setJavaScriptCanOpenWindowsAutomatically(true);
        s.setSupportMultipleWindows(true);
        s.setUserAgentString(s.getUserAgentString().replace("; wv)", ")").replaceAll("Version/\\S+ ", ""));
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, true);
        web.setWebViewClient(new WebViewClient());
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onCreateWindow(WebView view, boolean dialog, boolean user, Message result) {
                WebView popup = newWeb();
                root.addView(popup, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
                ((WebView.WebViewTransport) result.obj).setWebView(popup);
                result.sendToTarget();
                return true;
            }

            @Override
            public void onCloseWindow(WebView window) {
                root.removeView(window);
                window.destroy();
            }
        });
        return web;
    }

    @Override
    public void onBackPressed() {
        // Back closes a popup first, then goes back in the page, then leaves.
        if (root.getChildCount() > 1) {
            WebView top = (WebView) root.getChildAt(root.getChildCount() - 1);
            if (top.canGoBack()) top.goBack(); else { root.removeView(top); top.destroy(); }
            return;
        }
        WebView main = (WebView) root.getChildAt(0);
        if (main.canGoBack()) main.goBack(); else super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        done = true;
        handler.removeCallbacks(poll);
        super.onDestroy();
    }

    /** The oauth_token cookie's value, if signed in (the phone site may set it on m.soundcloud.com). */
    static String token() {
        for (String url : new String[] {SITE, "https://m.soundcloud.com", "https://secure.soundcloud.com", "https://api-auth.soundcloud.com"}) {
            String all = CookieManager.getInstance().getCookie(url);
            if (all == null) continue;
            for (String part : all.split(";")) {
                String p = part.trim();
                if (p.startsWith("oauth_token=")) {
                    String v = p.substring("oauth_token=".length());
                    if (!v.isEmpty()) return v;
                }
            }
        }
        return null;
    }
}
