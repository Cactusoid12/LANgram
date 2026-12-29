package com.langram.app;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.IBinder;

public class LangramBgService extends Service {
    private static final String CHANNEL_ID = "langram_bg_service";
    private static final int NOTIFICATION_ID = 1;

    public static void start(Activity activity) {
        if (activity == null) return;
        try {
            Intent intent = new Intent(activity, LangramBgService.class);
            if (Build.VERSION.SDK_INT >= 26) {
                activity.startForegroundService(intent);
            } else {
                activity.startService(intent);
            }
        } catch (Throwable ignored) {}
    }

    public static void stop(Activity activity) {
        if (activity == null) return;
        try {
            Intent intent = new Intent(activity, LangramBgService.class);
            activity.stopService(intent);
        } catch (Throwable ignored) {}
    }

    @Override
    public void onCreate() {
        super.onCreate();
        startAsForeground();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startAsForeground();
        return START_NOT_STICKY;
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        stopForegroundCompat();
        stopSelf();
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onDestroy() {
        stopForegroundCompat();
        super.onDestroy();
    }

    private void stopForegroundCompat() {
        try {
            if (Build.VERSION.SDK_INT >= 24) {
                stopForeground(STOP_FOREGROUND_REMOVE);
            } else {
                stopForeground(true);
            }
        } catch (Throwable ignored) {}
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private void startAsForeground() {
        try {
            if (Build.VERSION.SDK_INT >= 26) {
                NotificationManager nm = (NotificationManager)
                        getSystemService(Context.NOTIFICATION_SERVICE);
                if (nm != null) {
                    NotificationChannel ch = new NotificationChannel(
                            CHANNEL_ID,
                            LangramIme.getStr(this, "bg_channel_name", "LANgram Background Service"),
                            NotificationManager.IMPORTANCE_LOW);
                    ch.setDescription(LangramIme.getStr(
                            this,
                            "bg_channel_desc",
                            "Keeps LANgram connected on Wi-Fi when minimized"));
                    ch.enableVibration(false);
                    ch.enableLights(false);
                    ch.setShowBadge(false);
                    ch.setSound(null, null);
                    nm.createNotificationChannel(ch);
                }
            }

            Intent launchIntent = getPackageManager().getLaunchIntentForPackage(getPackageName());
            PendingIntent pi = null;
            if (launchIntent != null) {
                launchIntent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
                int flags = PendingIntent.FLAG_UPDATE_CURRENT;
                if (Build.VERSION.SDK_INT >= 23) {
                    flags |= PendingIntent.FLAG_IMMUTABLE;
                }
                pi = PendingIntent.getActivity(this, 1, launchIntent, flags);
            }

            Notification.Builder builder;
            if (Build.VERSION.SDK_INT >= 26) {
                builder = new Notification.Builder(this, CHANNEL_ID);
            } else {
                builder = new Notification.Builder(this);
                builder.setPriority(Notification.PRIORITY_MIN);
            }

            builder.setSmallIcon(android.R.drawable.stat_notify_chat)
                    .setContentTitle(LangramIme.getStr(this, "app_name", "LANgram"))
                    .setContentText(LangramIme.getStr(
                            this, "bg_status_online", "Online — waiting for messages"))
                    .setOngoing(true)
                    .setShowWhen(false);

            if (pi != null) {
                builder.setContentIntent(pi);
            }

            startForeground(NOTIFICATION_ID, builder.build());
        } catch (Throwable ignored) {}
    }
}
