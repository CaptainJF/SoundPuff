package io.github.captainjf.soundpuff;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.text.InputType;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.widget.EditText;
import android.widget.FrameLayout;

import java.util.Locale;

/** What Rust asks of Android (static calls from libsoundpuff), and what Android tells Rust. */
public final class Bridge {
    private Bridge() {}

    static {
        System.loadLibrary("soundpuff");
    }

    // ---- Told to Rust ----
    /** 0 play, 1 pause, 2 toggle, 3 next, 4 previous, 5 seek (ms), 6 focus lost, 7 focus back. */
    static native void onMedia(int code, long ms);
    static native void onLogin(String token);
    static native void onText(String text);

    // ---- Asked by Rust ----
    public static void nowPlaying(Activity a, String title, String artist, String art, long durationMs, long positionMs, boolean playing) {
        PlaybackService s = PlaybackService.running;
        if (s != null) {
            // Handler, not getMainExecutor (that is API 28+; minSdk is 26).
            new android.os.Handler(android.os.Looper.getMainLooper()).post(() -> s.set(title, artist, art, durationMs, positionMs, playing));
            return;
        }
        if (!playing) return;
        Intent i = new Intent(a, PlaybackService.class)
                .putExtra("title", title).putExtra("artist", artist).putExtra("art", art)
                .putExtra("duration", durationMs).putExtra("position", positionMs).putExtra("playing", playing);
        try {
            a.startForegroundService(i);
        } catch (RuntimeException e) {
            android.util.Log.w("SoundPuff", "playback service: " + e);
        }
    }

    public static void stopPlayback(Activity a) {
        a.stopService(new Intent(a, PlaybackService.class));
    }

    public static void startLogin(Activity a) {
        a.runOnUiThread(() -> a.startActivity(new Intent(a, LoginActivity.class)));
    }

    public static void clearLogin(Activity a) {
        a.runOnUiThread(() -> {
            CookieManager.getInstance().removeAllCookies(null);
            CookieManager.getInstance().flush();
        });
    }

    /**
     * A fresh sign-in token after `old` was refused (they last a few hours). The site's own
     * page, opened unseen with the sign-in's cookies, renews it as it does in a browser; this
     * waits (on Rust's thread, never the UI's) until the cookie holds a new one, or gives up
     * after 25 s. Null if there's none (signed out on the site too).
     */
    public static String refreshToken(Activity a, String old) {
        String now = LoginActivity.token();
        if (now != null && !now.equals(old)) return now;
        final String[] got = {null};
        final java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        final android.os.Handler ui = new android.os.Handler(android.os.Looper.getMainLooper());
        ui.post(() -> {
            final android.webkit.WebView web = new android.webkit.WebView(a);
            web.getSettings().setJavaScriptEnabled(true);
            web.getSettings().setDomStorageEnabled(true);
            CookieManager.getInstance().setAcceptThirdPartyCookies(web, true);
            web.setWebViewClient(new android.webkit.WebViewClient());
            web.loadUrl("https://soundcloud.com/");
            final long until = android.os.SystemClock.uptimeMillis() + 25_000;
            ui.postDelayed(new Runnable() {
                @Override public void run() {
                    String t = LoginActivity.token();
                    boolean fresh = t != null && !t.equals(old);
                    if (fresh || android.os.SystemClock.uptimeMillis() > until) {
                        if (fresh) {
                            got[0] = t;
                            CookieManager.getInstance().flush();
                        }
                        web.destroy();
                        done.countDown();
                        return;
                    }
                    ui.postDelayed(this, 700);
                }
            }, 1500);
        });
        try {
            done.await(30, java.util.concurrent.TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        return got[0];
    }

    /** The system's own text field (every keyboard and IME works there); its text goes to onText. */
    public static void askText(Activity a, String title, String current) {
        a.runOnUiThread(() -> {
            EditText edit = new EditText(a);
            edit.setSingleLine(true);
            edit.setInputType(InputType.TYPE_CLASS_TEXT);
            edit.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
            edit.setText(current);
            edit.setSelection(current.length());
            FrameLayout box = new FrameLayout(a);
            int pad = (int) (20 * a.getResources().getDisplayMetrics().density);
            box.setPadding(pad, pad / 2, pad, 0);
            box.addView(edit);
            AlertDialog d = new AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                    .setTitle(title)
                    .setView(box)
                    .setPositiveButton(android.R.string.ok, (dlg, w) -> onText(edit.getText().toString()))
                    .setNegativeButton(android.R.string.cancel, null)
                    .create();
            edit.setOnEditorActionListener((v, action, ev) -> {
                onText(edit.getText().toString());
                d.dismiss();
                return true;
            });
            d.setOnShowListener(x -> {
                edit.requestFocus();
                InputMethodManager imm = (InputMethodManager) a.getSystemService(Activity.INPUT_METHOD_SERVICE);
                edit.postDelayed(() -> imm.showSoftInput(edit, InputMethodManager.SHOW_IMPLICIT), 100);
            });
            d.show();
        });
    }

    // ---- The search box: a real text field laid over the search bar ----
    // The app draws everything itself (NativeActivity), so an ordinary view can't show over
    // it; a transparent popup window holds the field, sized and placed on the bar. Every
    // keyboard and IME works there, as in the official app, with no dialog.
    private static android.widget.PopupWindow searchPopup;
    private static EditText searchEdit;

    public static void searchField(Activity a, int x, int y, int w, int h, String text, String hint, float sizePx, int color, int hintColor) {
        a.runOnUiThread(() -> {
            if (searchPopup == null) {
                EditText edit = new EditText(a);
                edit.setSingleLine(true);
                edit.setInputType(InputType.TYPE_CLASS_TEXT);
                edit.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
                edit.setBackground(null);
                edit.setPadding(0, 0, 0, 0);
                edit.setGravity(android.view.Gravity.CENTER_VERTICAL);
                android.widget.PopupWindow p = new android.widget.PopupWindow(edit, w, h, false);
                p.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(0));
                p.setInputMethodMode(android.widget.PopupWindow.INPUT_METHOD_NEEDED);
                p.setClippingEnabled(false);
                if (Build.VERSION.SDK_INT >= 29) p.setTouchModal(false);
                // A tap: take the keyboard.
                edit.setOnTouchListener((v, ev) -> {
                    if (ev.getAction() == android.view.MotionEvent.ACTION_DOWN && !p.isFocusable()) {
                        p.setFocusable(true);
                        p.update();
                        edit.requestFocus();
                        edit.post(() -> ((InputMethodManager) a.getSystemService(Activity.INPUT_METHOD_SERVICE)).showSoftInput(edit, InputMethodManager.SHOW_IMPLICIT));
                    }
                    return false;
                });
                // Search key: run it, drop the keyboard.
                edit.setOnEditorActionListener((v, action, ev) -> {
                    onText(edit.getText().toString());
                    blur(a, p, edit);
                    return true;
                });
                searchPopup = p;
                searchEdit = edit;
            }
            EditText edit = searchEdit;
            edit.setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, sizePx);
            edit.setTextColor(color);
            edit.setHintTextColor(hintColor);
            edit.setHint(hint);
            if (!edit.hasFocus() && !edit.getText().toString().equals(text)) {
                edit.setText(text);
            }
            View root = a.getWindow().getDecorView();
            if (searchPopup.isShowing()) {
                searchPopup.update(x, y, w, h);
            } else if (root.getWindowToken() != null) {
                searchPopup.showAtLocation(root, android.view.Gravity.NO_GRAVITY, x, y);
            }
        });
    }

    public static void hideSearchField(Activity a) {
        a.runOnUiThread(() -> {
            if (searchPopup == null) return;
            blur(a, searchPopup, searchEdit);
            searchPopup.dismiss();
        });
    }

    private static void blur(Activity a, android.widget.PopupWindow p, EditText edit) {
        ((InputMethodManager) a.getSystemService(Activity.INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(edit.getWindowToken(), 0);
        edit.clearFocus();
        if (p.isFocusable()) {
            p.setFocusable(false);
            p.update();
        }
    }

    public static void openUrl(Activity a, String url) {
        a.runOnUiThread(() -> a.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url))));
    }

    public static void moveToBack(Activity a) {
        a.runOnUiThread(() -> a.moveTaskToBack(true));
    }

    /** Status bar, navigation bar and cut-out sizes in pixels: left, top, right, bottom. */
    public static int[] insets(Activity a) {
        View v = a.getWindow().getDecorView();
        WindowInsets w = v.getRootWindowInsets();
        if (w == null) return new int[] {0, 0, 0, 0};
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets i = w.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            return new int[] {i.left, i.top, i.right, i.bottom};
        }
        return new int[] {w.getSystemWindowInsetLeft(), w.getSystemWindowInsetTop(), w.getSystemWindowInsetRight(), w.getSystemWindowInsetBottom()};
    }

    public static String locale() {
        return Locale.getDefault().toLanguageTag();
    }
}
