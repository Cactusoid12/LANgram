package com.langram.app;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import java.util.concurrent.atomic.AtomicInteger;

public class LangramNotify {
    private static final String CHANNEL_ID = "langram_messages";
    private static final int REQ_POST_NOTIFICATIONS = 1001;
    private static final AtomicInteger NEXT_ID = new AtomicInteger(100);
    private static boolean channelCreated = false;

    public static void ensurePermission(final Activity activity) {
        if (activity == null) return;
        if (Build.VERSION.SDK_INT >= 33) {
            activity.runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    try {
                        if (activity.checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                                != PackageManager.PERMISSION_GRANTED) {
                            activity.requestPermissions(
                                    new String[]{"android.permission.POST_NOTIFICATIONS"},
                                    REQ_POST_NOTIFICATIONS);
                        }
                    } catch (Throwable ignored) {}
                }
            });
        }
        ensureChannel(activity);
    }

    private static void ensureChannel(Context ctx) {
        if (channelCreated) return;
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                NotificationManager nm = (NotificationManager)
                        ctx.getSystemService(Context.NOTIFICATION_SERVICE);
                if (nm != null) {
                    NotificationChannel ch = new NotificationChannel(
                            CHANNEL_ID,
                            LangramIme.getStr(ctx, "msg_channel_name", "LANgram Messages"),
                            NotificationManager.IMPORTANCE_HIGH);
                    ch.setDescription(LangramIme.getStr(
                            ctx,
                            "msg_channel_desc",
                            "Notifications for new messages on your local network"));
                    ch.enableVibration(true);
                    nm.createNotificationChannel(ch);
                    channelCreated = true;
                }
            } catch (Throwable ignored) {}
        } else {
            channelCreated = true;
        }
    }

    public static void show(final Activity activity, final String title, final String body) {
        if (activity == null) return;
        ensureChannel(activity);
        try {
            NotificationManager nm = (NotificationManager)
                    activity.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm == null) return;

            if (Build.VERSION.SDK_INT >= 33
                    && activity.checkSelfPermission("android.permission.POST_NOTIFICATIONS")
                    != PackageManager.PERMISSION_GRANTED) {
                return;
            }

            Intent launchIntent = activity.getPackageManager()
                    .getLaunchIntentForPackage(activity.getPackageName());
            PendingIntent pi = null;
            if (launchIntent != null) {
                launchIntent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
                int flags = PendingIntent.FLAG_UPDATE_CURRENT;
                if (Build.VERSION.SDK_INT >= 23) {
                    flags |= PendingIntent.FLAG_IMMUTABLE;
                }
                pi = PendingIntent.getActivity(activity, 0, launchIntent, flags);
            }

            Notification.Builder builder;
            if (Build.VERSION.SDK_INT >= 26) {
                builder = new Notification.Builder(activity, CHANNEL_ID);
            } else {
                builder = new Notification.Builder(activity);
                builder.setPriority(Notification.PRIORITY_HIGH);
                builder.setDefaults(Notification.DEFAULT_ALL);
            }

            builder.setSmallIcon(android.R.drawable.stat_notify_chat)
                    .setContentTitle(title != null ? title : "LANgram")
                    .setContentText(body != null ? body : "")
                    .setAutoCancel(true)
                    .setShowWhen(true);

            if (pi != null) {
                builder.setContentIntent(pi);
            }

            nm.notify(NEXT_ID.getAndIncrement(), builder.build());
        } catch (Throwable ignored) {}
    }
}
