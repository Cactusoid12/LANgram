package com.langram.app;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Bundle;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;

public class LangramPickerActivity extends Activity {
    private static final int REQ_PICK_AVATAR = 2001;
    private static final Object LOCK = new Object();
    private static volatile String pendingPath = null;

    public static void launch(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent i = new Intent(activity, LangramPickerActivity.class);
                    activity.startActivity(i);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static String pollPickedPath() {
        synchronized (LOCK) {
            String p = pendingPath;
            pendingPath = null;
            return p;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("image/*");
            startActivityForResult(intent, REQ_PICK_AVATAR);
        } catch (Throwable e) {
            finish();
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQ_PICK_AVATAR && resultCode == RESULT_OK && data != null) {
            Uri uri = data.getData();
            if (uri != null) {
                saveCroppedAvatar(uri);
            }
        }
        finish();
    }

    private void saveCroppedAvatar(Uri uri) {
        InputStream in = null;
        FileOutputStream out = null;
        try {
            // Decode bounds first to avoid OOM on large camera photos
            BitmapFactory.Options bounds = new BitmapFactory.Options();
            bounds.inJustDecodeBounds = true;
            in = getContentResolver().openInputStream(uri);
            if (in == null) return;
            BitmapFactory.decodeStream(in, null, bounds);
            in.close();
            in = null;

            int minSide = Math.min(bounds.outWidth, bounds.outHeight);
            int sample = 1;
            while (minSide / (sample * 2) >= 256) {
                sample *= 2;
            }

            BitmapFactory.Options opts = new BitmapFactory.Options();
            opts.inSampleSize = sample;
            in = getContentResolver().openInputStream(uri);
            if (in == null) return;
            Bitmap src = BitmapFactory.decodeStream(in, null, opts);
            if (src == null) return;

            int w = src.getWidth();
            int h = src.getHeight();
            int side = Math.min(w, h);
            int x = (w - side) / 2;
            int y = (h - side) / 2;
            Bitmap cropped = Bitmap.createBitmap(src, x, y, side, side);
            if (cropped != src) {
                src.recycle();
            }
            Bitmap scaled = Bitmap.createScaledBitmap(cropped, 128, 128, true);
            if (scaled != cropped) {
                cropped.recycle();
            }

            File dst = new File(getFilesDir(), "picked_avatar.png");
            out = new FileOutputStream(dst);
            scaled.compress(Bitmap.CompressFormat.PNG, 95, out);
            out.flush();
            scaled.recycle();

            synchronized (LOCK) {
                pendingPath = dst.getAbsolutePath();
            }
        } catch (Throwable ignored) {
        } finally {
            try { if (in != null) in.close(); } catch (Throwable ignored) {}
            try { if (out != null) out.close(); } catch (Throwable ignored) {}
        }
    }
}
