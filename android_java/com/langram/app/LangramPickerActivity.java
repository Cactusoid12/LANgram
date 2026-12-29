package com.langram.app;

import android.app.Activity;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;

public class LangramPickerActivity extends Activity {
    private static final int REQ_PICK_AVATAR = 2001;
    private static final int REQ_PICK_MEDIA = 2002;
    private static final int REQ_PICK_FILE = 2003;
    private static final String EXTRA_MODE = "mode";
    private static final int MODE_AVATAR = 1;
    private static final int MODE_MEDIA = 2;
    private static final int MODE_FILE = 3;
    private static final long MAX_MEDIA_BYTES = 25L * 1024L * 1024L;

    private static final Object LOCK = new Object();
    private static volatile String pendingAvatarPath = null;
    private static volatile String pendingMediaInfo = null; // "kind\nfilename\npath" or "ERR:..."

    public static void launch(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent i = new Intent(activity, LangramPickerActivity.class);
                    i.putExtra(EXTRA_MODE, MODE_AVATAR);
                    activity.startActivity(i);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static void launchMedia(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent i = new Intent(activity, LangramPickerActivity.class);
                    i.putExtra(EXTRA_MODE, MODE_MEDIA);
                    activity.startActivity(i);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static void launchFile(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent i = new Intent(activity, LangramPickerActivity.class);
                    i.putExtra(EXTRA_MODE, MODE_FILE);
                    activity.startActivity(i);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static void openMedia(final Activity activity, final String filename, final String mime) {
        if (activity == null || filename == null || filename.isEmpty()) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Uri uri = Uri.parse("content://com.langram.app.updater/media/" + Uri.encode(filename));
                    Intent intent = new Intent(Intent.ACTION_VIEW);
                    intent.setDataAndType(uri, mime != null && !mime.isEmpty() ? mime : "*/*");
                    intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
                    activity.startActivity(intent);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static String pollPickedPath() {
        synchronized (LOCK) {
            String p = pendingAvatarPath;
            pendingAvatarPath = null;
            return p;
        }
    }

    public static String pollPickedMedia() {
        synchronized (LOCK) {
            String info = pendingMediaInfo;
            pendingMediaInfo = null;
            return info;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        int mode = getIntent().getIntExtra(EXTRA_MODE, MODE_AVATAR);
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            if (mode == MODE_MEDIA) {
                intent.setType("*/*");
                intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/*", "video/*"});
                startActivityForResult(intent, REQ_PICK_MEDIA);
            } else if (mode == MODE_FILE) {
                intent.setType("*/*");
                startActivityForResult(intent, REQ_PICK_FILE);
            } else {
                intent.setType("image/*");
                startActivityForResult(intent, REQ_PICK_AVATAR);
            }
        } catch (Throwable e) {
            finish();
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode == RESULT_OK && data != null && data.getData() != null) {
            Uri uri = data.getData();
            if (requestCode == REQ_PICK_AVATAR) {
                saveCroppedAvatar(uri);
            } else if (requestCode == REQ_PICK_MEDIA) {
                savePickedMedia(uri, false);
            } else if (requestCode == REQ_PICK_FILE) {
                savePickedMedia(uri, true);
            }
        }
        finish();
    }

    private String queryDisplayName(Uri uri) {
        Cursor c = null;
        try {
            c = getContentResolver().query(uri, null, null, null, null);
            if (c != null && c.moveToFirst()) {
                int idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) {
                    String name = c.getString(idx);
                    if (name != null && !name.trim().isEmpty()) return name.trim();
                }
            }
        } catch (Throwable ignored) {
        } finally {
            if (c != null) c.close();
        }
        return "media";
    }

    private void savePickedMedia(Uri uri, boolean forceGenericFile) {
        InputStream in = null;
        FileOutputStream out = null;
        try {
            String mime = getContentResolver().getType(uri);
            String name = queryDisplayName(uri);
            String lowName = name.toLowerCase();
            String kind;
            if (forceGenericFile) {
                kind = "file";
            } else if ((mime != null && mime.startsWith("video/"))
                    || lowName.endsWith(".mp4") || lowName.endsWith(".webm")
                    || lowName.endsWith(".mov") || lowName.endsWith(".mkv")) {
                kind = "video";
            } else if ((mime != null && mime.equals("image/gif")) || lowName.endsWith(".gif")) {
                kind = "gif";
            } else if ((mime != null && mime.startsWith("image/"))
                    || lowName.endsWith(".png") || lowName.endsWith(".jpg") || lowName.endsWith(".jpeg")) {
                kind = "image";
            } else {
                kind = "file";
            }

            File outDir = new File(getFilesDir(), "picked_media");
            if (!outDir.exists()) outDir.mkdirs();

            if ("image".equals(kind)) {
                // Downscale large camera photos to max 1280px JPEG for fast LAN transfer
                BitmapFactory.Options bounds = new BitmapFactory.Options();
                bounds.inJustDecodeBounds = true;
                in = getContentResolver().openInputStream(uri);
                if (in == null) return;
                BitmapFactory.decodeStream(in, null, bounds);
                in.close();
                in = null;

                int maxSide = Math.max(bounds.outWidth, bounds.outHeight);
                int sample = 1;
                while (maxSide / (sample * 2) >= 1280) {
                    sample *= 2;
                }
                BitmapFactory.Options opts = new BitmapFactory.Options();
                opts.inSampleSize = sample;
                in = getContentResolver().openInputStream(uri);
                if (in == null) return;
                Bitmap src = BitmapFactory.decodeStream(in, null, opts);
                in.close();
                in = null;
                if (src == null) return;

                Bitmap finalBmp = src;
                int w = src.getWidth();
                int h = src.getHeight();
                if (Math.max(w, h) > 1280) {
                    float scale = 1280.0f / Math.max(w, h);
                    finalBmp = Bitmap.createScaledBitmap(
                            src, Math.max(1, Math.round(w * scale)),
                            Math.max(1, Math.round(h * scale)), true);
                    if (finalBmp != src) src.recycle();
                }

                String safeName = name.replaceAll("[^a-zA-Z0-9._-]", "_");
                if (!safeName.toLowerCase().endsWith(".jpg") && !safeName.toLowerCase().endsWith(".jpeg")) {
                    safeName = safeName + ".jpg";
                }
                File dst = new File(outDir, "tmp_" + System.currentTimeMillis() + ".jpg");
                out = new FileOutputStream(dst);
                finalBmp.compress(Bitmap.CompressFormat.JPEG, 85, out);
                out.flush();
                finalBmp.recycle();

                synchronized (LOCK) {
                    pendingMediaInfo = kind + "\n" + safeName + "\n" + dst.getAbsolutePath();
                }
            } else {
                // Copy GIF, Video, or generic File directly with size limit
                String ext = "gif".equals(kind) ? ".gif" : ("video".equals(kind) ? ".mp4" : ".bin");
                String safeName = name.replaceAll("[^a-zA-Z0-9._-]", "_");
                if (!safeName.contains(".")) safeName = safeName + ext;
                File dst = new File(outDir, "tmp_" + System.currentTimeMillis() + "_" + safeName);
                in = getContentResolver().openInputStream(uri);
                if (in == null) return;
                out = new FileOutputStream(dst);
                byte[] buf = new byte[16384];
                long total = 0;
                int n;
                while ((n = in.read(buf)) != -1) {
                    total += n;
                    if (total > MAX_MEDIA_BYTES) {
                        out.close();
                        out = null;
                        dst.delete();
                        synchronized (LOCK) {
                            pendingMediaInfo = "ERR:" + LangramIme.getStr(
                                    this, "err_file_too_large", "File is too large (max 25 MB)");
                        }
                        return;
                    }
                    out.write(buf, 0, n);
                }
                out.flush();
                synchronized (LOCK) {
                    pendingMediaInfo = kind + "\n" + safeName + "\n" + dst.getAbsolutePath();
                }
            }
        } catch (Throwable e) {
            synchronized (LOCK) {
                pendingMediaInfo = "ERR:" + LangramIme.getStr(
                        this, "err_load_file", "Failed to load file");
            }
        } finally {
            try { if (in != null) in.close(); } catch (Throwable ignored) {}
            try { if (out != null) out.close(); } catch (Throwable ignored) {}
        }
    }

    private void saveCroppedAvatar(Uri uri) {
        InputStream in = null;
        FileOutputStream out = null;
        try {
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
                pendingAvatarPath = dst.getAbsolutePath();
            }
        } catch (Throwable ignored) {
        } finally {
            try { if (in != null) in.close(); } catch (Throwable ignored) {}
            try { if (out != null) out.close(); } catch (Throwable ignored) {}
        }
    }
}
