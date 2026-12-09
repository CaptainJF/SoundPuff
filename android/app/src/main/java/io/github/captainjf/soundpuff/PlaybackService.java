package io.github.captainjf.soundpuff;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Keeps the app playing with the screen off: a foreground service with the media
 * notification (previous, play/pause, next) and a media session (lock screen, headset
 * buttons, Bluetooth). It also asks for the sound (audio focus) and pauses for calls and
 * when headphones are pulled out. The music itself is Rust's; this only relays.
 */
public class PlaybackService extends Service {
    private static final String CHANNEL = "playback";
    private static final int ID = 1;
    private static final String ACT = "io.github.captainjf.soundpuff.MEDIA";

    /** The running service, so updates don't need startService (refused from the background). */
    static volatile PlaybackService running;

    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private PowerManager.WakeLock wake;
    private boolean noisyRegistered;
    private String artUrl = "";
    private Bitmap art;
    private String title = "", artist = "";
    private long duration, position;
    private boolean playing;

    private final BroadcastReceiver noisy = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent i) {
            if (AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(i.getAction())) Bridge.onMedia(1, 0);
        }
    };

    private final AudioManager.OnAudioFocusChangeListener focusListener = change -> {
        switch (change) {
            case AudioManager.AUDIOFOCUS_LOSS:
                Bridge.onMedia(1, 0);
                break;
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK:
                Bridge.onMedia(6, 0);
                break;
            case AudioManager.AUDIOFOCUS_GAIN:
                Bridge.onMedia(7, 0);
                break;
        }
    };

    @Override
    public void onCreate() {
        super.onCreate();
        audio = (AudioManager) getSystemService(AUDIO_SERVICE);
        NotificationManager nm = getSystemService(NotificationManager.class);
        NotificationChannel ch = new NotificationChannel(CHANNEL, "Playback", NotificationManager.IMPORTANCE_LOW);
        ch.setShowBadge(false);
        nm.createNotificationChannel(ch);
        session = new MediaSession(this, "SoundPuff");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { Bridge.onMedia(0, 0); }
            @Override public void onPause() { Bridge.onMedia(1, 0); }
            @Override public void onSkipToNext() { Bridge.onMedia(3, 0); }
            @Override public void onSkipToPrevious() { Bridge.onMedia(4, 0); }
            @Override public void onSeekTo(long ms) { Bridge.onMedia(5, ms); }
            @Override public void onStop() { Bridge.onMedia(1, 0); }
        });
        session.setSessionActivity(PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE));
        session.setActive(true);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                .setOnAudioFocusChangeListener(focusListener)
                .setWillPauseWhenDucked(true)
                .build();
        PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
        wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SoundPuff:playback");
        wake.setReferenceCounted(false);
        running = this;
    }

    @Override
    public int onStartCommand(Intent i, int flags, int startId) {
        if (i != null && ACT.equals(i.getAction())) {
            Bridge.onMedia(i.getIntExtra("code", 2), 0);
        } else if (i != null && i.hasExtra("title")) {
            set(i.getStringExtra("title"), i.getStringExtra("artist"), i.getStringExtra("art"),
                    i.getLongExtra("duration", 0), i.getLongExtra("position", 0), i.getBooleanExtra("playing", false));
            return START_NOT_STICKY;
        }
        // Started as foreground: it must show its notification at once.
        show();
        return START_NOT_STICKY;
    }

    /** The song shown, and whether it plays (on the main thread). */
    void set(String title, String artist, String url, long duration, long position, boolean playing) {
        this.title = title;
        this.artist = artist;
        this.duration = duration;
        this.position = position;
        this.playing = playing;
        if (url != null && !url.equals(artUrl)) {
            artUrl = url;
            art = null;
            if (!url.isEmpty()) loadArt(url);
        }
        update();
        show();
    }

    private void update() {
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, duration)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art)
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                        | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO)
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, position, playing ? 1f : 0f)
                .build());
        if (playing) {
            audio.requestAudioFocus(focus);
            if (!noisyRegistered) {
                registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
                noisyRegistered = true;
            }
            wake.acquire(6 * 60 * 60 * 1000L);
        } else if (wake.isHeld()) {
            wake.release();
        }
    }

    private Notification.Action button(int icon, String label, int code) {
        return new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), label, action(code)).build();
    }

    private PendingIntent action(int code) {
        Intent i = new Intent(this, PlaybackService.class).setAction(ACT).putExtra("code", code);
        return PendingIntent.getService(this, code, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private void show() {
        Notification.Builder b = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle(title)
                .setContentText(artist)
                .setLargeIcon(art)
                .setOngoing(playing)
                .setShowWhen(false)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setContentIntent(session.getController().getSessionActivity())
                .addAction(button(android.R.drawable.ic_media_previous, "Previous", 4))
                .addAction(button(playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play, playing ? "Pause" : "Play", 2))
                .addAction(button(android.R.drawable.ic_media_next, "Next", 3))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        Notification n = b.build();
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(ID, n);
            }
        } catch (RuntimeException e) {
            // Android 12+ refuses it from the background (playing again after a call ends, say):
            // the notification is still shown and updated, just not as a foreground service.
            android.util.Log.w("SoundPuff", "startForeground refused: " + e);
            getSystemService(android.app.NotificationManager.class).notify(ID, n);
        }
        if (!playing) {
            // Paused: the notification may be swiped away, and the service may end.
            stopForeground(STOP_FOREGROUND_DETACH);
        }
    }

    private void loadArt(String url) {
        new Thread(() -> {
            try {
                HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                c.setConnectTimeout(10000);
                c.setReadTimeout(15000);
                try (InputStream in = c.getInputStream()) {
                    Bitmap b = BitmapFactory.decodeStream(in);
                    if (b != null && url.equals(artUrl)) {
                        new android.os.Handler(getMainLooper()).post(() -> {
                            if (!url.equals(artUrl)) return;
                            art = b;
                            update();
                            show();
                        });
                    }
                }
            } catch (Exception ignored) {
            }
        }).start();
    }

    @Override
    public void onDestroy() {
        running = null;
        if (noisyRegistered) unregisterReceiver(noisy);
        audio.abandonAudioFocusRequest(focus);
        if (wake.isHeld()) wake.release();
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }
}
