package io.github.captainjf.soundpuff;

import android.app.NativeActivity;

/** The app's one window: Rust draws it (android_main in libsoundpuff.so). */
public class MainActivity extends NativeActivity {
    static {
        System.loadLibrary("soundpuff");
    }
}
