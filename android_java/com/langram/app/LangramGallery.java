package com.langram.app;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Build;
import android.provider.MediaStore;
import android.provider.Settings;
import android.util.Size;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.util.concurrent.ConcurrentLinkedQueue;

public class LangramGallery {
    private static final int REQ_GALLERY_PERM = 3001;
    private static final long MAX_MEDIA_BYTES = 25L * 1024L * 1024L;
    private static final int MAX_ITEMS = 48;

    private static final Object LOCK = new Object();
    private static volatile boolean loading = false;
    private static volatile String galleryResult = null;
    private static final ConcurrentLinkedQueue<String> preparedQueue = new ConcurrentLinkedQueue<String>();

    public static boolean hasPermission(Activity activity) {
        if (activity == null) return false;
        if (Build.VERSION.SDK_INT >= 34) {
            boolean img = activity.checkSelfPermission("android.permission.READ_MEDIA_IMAGES")
                    == PackageManager.PERMISSION_GRANTED;
            boolean vid = activity.checkSelfPermission("android.permission.READ_MEDIA_VIDEO")
                    == PackageManager.PERMISSION_GRANTED;
            boolean partial = activity.checkSelfPermission("android.permission.READ_MEDIA_VISUAL_USER_SELECTED")
                    == PackageManager.PERMISSION_GRANTED;
            return img || vid || partial;
        } else if (Build.VERSION.SDK_INT == 33) {
            boolean img = activity.checkSelfPermission("android.permission.READ_MEDIA_IMAGES")
                    == PackageManager.PERMISSION_GRANTED;
            boolean vid = activity.checkSelfPermission("android.permission.READ_MEDIA_VIDEO")
                    == PackageManager.PERMISSION_GRANTED;
            return img || vid;
        } else if (Build.VERSION.SDK_INT >= 23) {
            return activity.checkSelfPermission("android.permission.READ_EXTERNAL_STORAGE")
                    == PackageManager.PERMISSION_GRANTED;
        }
        return true;
    }

    public static void requestPermission(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    if (Build.VERSION.SDK_INT >= 34) {
                        activity.requestPermissions(
                                new String[]{
                                        "android.permission.READ_MEDIA_IMAGES",
                                        "android.permission.READ_MEDIA_VIDEO",
                                        "android.permission.READ_MEDIA_VISUAL_USER_SELECTED"
                                },
                                REQ_GALLERY_PERM);
                    } else if (Build.VERSION.SDK_INT == 33) {
                        activity.requestPermissions(
                                new String[]{
                                        "android.permission.READ_MEDIA_IMAGES",
                                        "android.permission.READ_MEDIA_VIDEO"
                                },
                                REQ_GALLERY_PERM);
                    } else if (Build.VERSION.SDK_INT >= 23) {
                        activity.requestPermissions(
                                new String[]{"android.permission.READ_EXTERNAL_STORAGE"},
                                REQ_GALLERY_PERM);
                    }
                } catch (Throwable ignored) {}
            }
        });
    }

    public static void openAppSettings(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS);
                    intent.setData(Uri.fromParts("package", activity.getPackageName(), null));
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    activity.startActivity(intent);
                } catch (Throwable ignored) {}
            }
        });
    }

    public static void loadRecentMedia(final Activity activity) {
        if (activity == null) return;
        synchronized (LOCK) {
            if (loading) return;
            loading = true;
            galleryResult = null;
        }
        new Thread(new Runnable() {
            @Override
            public void run() {
                StringBuilder sb = new StringBuilder();
                Cursor c = null;
                try {
                    ContentResolver cr = activity.getContentResolver();
                    File thumbDir = new File(activity.getCacheDir(), "gallery_thumbs");
                    if (!thumbDir.exists()) thumbDir.mkdirs();

                    Uri collection = MediaStore.Files.getContentUri("external");
                    String[] projection = new String[]{
                            MediaStore.Files.FileColumns._ID,
                            MediaStore.Files.FileColumns.DISPLAY_NAME,
                            MediaStore.Files.FileColumns.MEDIA_TYPE,
                            MediaStore.Files.FileColumns.SIZE,
                            MediaStore.Files.FileColumns.MIME_TYPE,
                            "duration"
                    };
                    String selection = MediaStore.Files.FileColumns.MEDIA_TYPE + "="
                            + MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE
                            + " OR "
                            + MediaStore.Files.FileColumns.MEDIA_TYPE + "="
                            + MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO;
                    String sortOrder = MediaStore.Files.FileColumns.DATE_MODIFIED + " DESC";

                    c = cr.query(collection, projection, selection, null, sortOrder);
                    int count = 0;
                    if (c != null) {
                        int idxId = c.getColumnIndex(MediaStore.Files.FileColumns._ID);
                        int idxName = c.getColumnIndex(MediaStore.Files.FileColumns.DISPLAY_NAME);
                        int idxType = c.getColumnIndex(MediaStore.Files.FileColumns.MEDIA_TYPE);
                        int idxSize = c.getColumnIndex(MediaStore.Files.FileColumns.SIZE);
                        int idxMime = c.getColumnIndex(MediaStore.Files.FileColumns.MIME_TYPE);
                        int idxDur = c.getColumnIndex("duration");

                        while (c.moveToNext() && count < MAX_ITEMS) {
                            long id = idxId >= 0 ? c.getLong(idxId) : -1;
                            if (id < 0) continue;
                            long size = idxSize >= 0 ? c.getLong(idxSize) : 0;
                            if (size <= 0 || size > MAX_MEDIA_BYTES) continue;
                            int mtype = idxType >= 0 ? c.getInt(idxType) : 0;
                            String name = idxName >= 0 && c.getString(idxName) != null
                                    ? c.getString(idxName).replace("\t", " ").replace("\n", " ")
                                    : ("media_" + id);
                            String mime = idxMime >= 0 && c.getString(idxMime) != null
                                    ? c.getString(idxMime)
                                    : "";
                            long durMs = idxDur >= 0 ? c.getLong(idxDur) : 0;

                            boolean isVideo = (mtype == MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO);
                            Uri itemUri = ContentUris.withAppendedId(
                                    isVideo
                                            ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI
                                            : MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                                    id);
                            String kind;
                            if (isVideo) {
                                kind = "video";
                            } else if ("image/gif".equalsIgnoreCase(mime)
                                    || name.toLowerCase().endsWith(".gif")) {
                                kind = "gif";
                            } else {
                                kind = "image";
                            }

                            File thumbFile = new File(thumbDir, "t_" + id + ".jpg");
                            if (!thumbFile.exists() || thumbFile.length() == 0) {
                                generateThumb(cr, itemUri, id, isVideo, thumbFile);
                            }
                            String thumbPath = thumbFile.exists() ? thumbFile.getAbsolutePath() : "";
                            String durStr = isVideo ? formatDuration(durMs) : "";

                            sb.append(itemUri.toString())
                                    .append('\t').append(kind)
                                    .append('\t').append(name)
                                    .append('\t').append(size)
                                    .append('\t').append(durStr)
                                    .append('\t').append(thumbPath)
                                    .append('\n');
                            count++;
                        }
                    }
                } catch (Throwable ignored) {
                } finally {
                    if (c != null) c.close();
                    synchronized (LOCK) {
                        galleryResult = sb.toString();
                        loading = false;
                    }
                }
            }
        }).start();
    }

    private static void generateThumb(ContentResolver cr, Uri itemUri, long id, boolean isVideo, File dst) {
        Bitmap bmp = null;
        FileOutputStream out = null;
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                bmp = cr.loadThumbnail(itemUri, new Size(180, 180), null);
            } else if (isVideo) {
                bmp = MediaStore.Video.Thumbnails.getThumbnail(
                        cr, id, MediaStore.Video.Thumbnails.MINI_KIND, null);
            } else {
                bmp = MediaStore.Images.Thumbnails.getThumbnail(
                        cr, id, MediaStore.Images.Thumbnails.MINI_KIND, null);
            }
            if (bmp == null) return;

            int w = bmp.getWidth();
            int h = bmp.getHeight();
            int side = Math.min(w, h);
            Bitmap cropped = Bitmap.createBitmap(bmp, (w - side) / 2, (h - side) / 2, side, side);
            if (cropped != bmp) bmp.recycle();
            Bitmap scaled = Bitmap.createScaledBitmap(cropped, 160, 160, true);
            if (scaled != cropped) cropped.recycle();

            out = new FileOutputStream(dst);
            scaled.compress(Bitmap.CompressFormat.JPEG, 78, out);
            out.flush();
            scaled.recycle();
        } catch (Throwable ignored) {
        } finally {
            try { if (out != null) out.close(); } catch (Throwable ignored) {}
        }
    }

    private static String formatDuration(long ms) {
        if (ms <= 0) return "0:00";
        long secs = ms / 1000L;
        long m = secs / 60L;
        long s = secs % 60L;
        return m + ":" + (s < 10 ? "0" + s : String.valueOf(s));
    }

    public static String pollGalleryList() {
        synchronized (LOCK) {
            String r = galleryResult;
            galleryResult = null;
            return r;
        }
    }

    public static void prepareSelected(final Activity activity, final String specList) {
        if (activity == null || specList == null || specList.isEmpty()) return;
        new Thread(new Runnable() {
            @Override
            public void run() {
                String[] lines = specList.split("\n");
                for (String line : lines) {
                    if (line == null || line.trim().isEmpty()) continue;
                    String[] parts = line.split("\t");
                    if (parts.length < 3) continue;
                    String uriStr = parts[0];
                    String kind = parts[1];
                    String name = parts[2];
                    prepareOne(activity, Uri.parse(uriStr), kind, name);
                }
            }
        }).start();
    }

    private static void prepareOne(Activity activity, Uri uri, String kind, String name) {
        InputStream in = null;
        FileOutputStream out = null;
        try {
            ContentResolver cr = activity.getContentResolver();
            File outDir = new File(activity.getFilesDir(), "picked_media");
            if (!outDir.exists()) outDir.mkdirs();

            if ("image".equals(kind)) {
                BitmapFactory.Options bounds = new BitmapFactory.Options();
                bounds.inJustDecodeBounds = true;
                in = cr.openInputStream(uri);
                if (in == null) return;
                BitmapFactory.decodeStream(in, null, bounds);
                in.close();
                in = null;

                int maxSide = Math.max(bounds.outWidth, bounds.outHeight);
                int sample = 1;
                while (maxSide / (sample * 2) >= 1280) sample *= 2;

                BitmapFactory.Options opts = new BitmapFactory.Options();
                opts.inSampleSize = sample;
                in = cr.openInputStream(uri);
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
                File dst = new File(outDir, "gal_" + System.currentTimeMillis() + "_" + safeName);
                out = new FileOutputStream(dst);
                finalBmp.compress(Bitmap.CompressFormat.JPEG, 85, out);
                out.flush();
                finalBmp.recycle();

                preparedQueue.add(kind + "\n" + safeName + "\n" + dst.getAbsolutePath());
            } else {
                String ext = "gif".equals(kind) ? ".gif" : ".mp4";
                String safeName = name.replaceAll("[^a-zA-Z0-9._-]", "_");
                if (!safeName.contains(".")) safeName = safeName + ext;
                File dst = new File(outDir, "gal_" + System.currentTimeMillis() + "_" + safeName);
                in = cr.openInputStream(uri);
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
                        preparedQueue.add("ERR:" + LangramIme.getStr(
                                activity, "err_file_too_large", "File is too large (max 25 MB)"));
                        return;
                    }
                    out.write(buf, 0, n);
                }
                out.flush();
                preparedQueue.add(kind + "\n" + safeName + "\n" + dst.getAbsolutePath());
            }
        } catch (Throwable e) {
            preparedQueue.add("ERR:" + LangramIme.getStr(
                    activity, "err_prepare_media", "Failed to prepare media file"));
        } finally {
            try { if (in != null) in.close(); } catch (Throwable ignored) {}
            try { if (out != null) out.close(); } catch (Throwable ignored) {}
        }
    }

    public static String pollPreparedMedia() {
        return preparedQueue.poll();
    }
}
