package com.langram.app;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.BufferedInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

public class LangramUpdater {
    private static final String LATEST_URL =
            "https://api.github.com/repos/Cactusoid12/LANgram/releases/latest";

    private static final Object LOCK = new Object();
    private static volatile String checkResult = null;
    private static volatile int downloadProgress = -1; // -1 idle, 0..100 downloading, 101 done, -2 error
    private static volatile String downloadError = "";
    private static volatile boolean checkRunning = false;

    public static void checkLatest() {
        synchronized (LOCK) {
            if (checkRunning) return;
            checkRunning = true;
            checkResult = null;
        }
        new Thread(new Runnable() {
            @Override
            public void run() {
                HttpURLConnection conn = null;
                try {
                    URL url = new URL(LATEST_URL);
                    conn = (HttpURLConnection) url.openConnection();
                    conn.setConnectTimeout(8000);
                    conn.setReadTimeout(8000);
                    conn.setRequestProperty("User-Agent", "LANgram-Android");
                    conn.setRequestProperty("Accept", "application/vnd.github+json");
                    int code = conn.getResponseCode();
                    if (code != 200) {
                        synchronized (LOCK) {
                            checkResult = "ERR:HTTP " + code;
                        }
                        return;
                    }
                    InputStream in = new BufferedInputStream(conn.getInputStream());
                    ByteArrayOutputStream bos = new ByteArrayOutputStream();
                    byte[] buf = new byte[4096];
                    int n;
                    while ((n = in.read(buf)) != -1) {
                        bos.write(buf, 0, n);
                    }
                    in.close();
                    String body = bos.toString("UTF-8");
                    JSONObject obj = new JSONObject(body);
                    String tag = obj.optString("tag_name", "").trim();
                    String apkUrl = "";
                    JSONArray assets = obj.optJSONArray("assets");
                    if (assets != null) {
                        for (int i = 0; i < assets.length(); i++) {
                            JSONObject a = assets.getJSONObject(i);
                            String name = a.optString("name", "");
                            if (name.toLowerCase().endsWith(".apk")) {
                                apkUrl = a.optString("browser_download_url", "");
                                break;
                            }
                        }
                    }
                    synchronized (LOCK) {
                        checkResult = "OK:" + tag + "\n" + apkUrl;
                    }
                } catch (Throwable e) {
                    synchronized (LOCK) {
                        checkResult = "ERR:" + (e.getMessage() != null ? e.getMessage() : "network");
                    }
                } finally {
                    if (conn != null) conn.disconnect();
                    synchronized (LOCK) {
                        checkRunning = false;
                    }
                }
            }
        }).start();
    }

    public static String pollCheckResult() {
        synchronized (LOCK) {
            String r = checkResult;
            checkResult = null;
            return r;
        }
    }

    public static void downloadAndInstall(final Activity activity, final String apkUrl) {
        if (activity == null || apkUrl == null || apkUrl.isEmpty()) return;
        synchronized (LOCK) {
            if (downloadProgress >= 0 && downloadProgress <= 100) return;
            downloadProgress = 0;
            downloadError = "";
        }
        new Thread(new Runnable() {
            @Override
            public void run() {
                HttpURLConnection conn = null;
                FileOutputStream out = null;
                try {
                    String currentUrl = apkUrl;
                    for (int hops = 0; hops < 5; hops++) {
                        conn = (HttpURLConnection) new URL(currentUrl).openConnection();
                        conn.setInstanceFollowRedirects(true);
                        conn.setConnectTimeout(10000);
                        conn.setReadTimeout(20000);
                        conn.setRequestProperty("User-Agent", "LANgram-Android");
                        int code = conn.getResponseCode();
                        if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                            String loc = conn.getHeaderField("Location");
                            conn.disconnect();
                            if (loc == null || loc.isEmpty()) throw new Exception("Empty redirect");
                            currentUrl = loc;
                            continue;
                        }
                        if (code != 200) {
                            throw new Exception("HTTP " + code);
                        }
                        break;
                    }

                    long total = conn.getContentLengthLong();
                    File tmp = new File(activity.getFilesDir(), "update.apk.tmp");
                    File dst = new File(activity.getFilesDir(), "update.apk");
                    InputStream in = new BufferedInputStream(conn.getInputStream());
                    out = new FileOutputStream(tmp);
                    byte[] buf = new byte[16384];
                    long read = 0;
                    int n;
                    while ((n = in.read(buf)) != -1) {
                        out.write(buf, 0, n);
                        read += n;
                        if (total > 0) {
                            int pct = (int) Math.min(99, (read * 100L) / total);
                            downloadProgress = pct;
                        }
                    }
                    out.flush();
                    out.close();
                    out = null;
                    in.close();
                    if (dst.exists()) {
                        dst.delete();
                    }
                    if (!tmp.renameTo(dst)) {
                        throw new Exception("Failed to save APK");
                    }
                    downloadProgress = 101;

                    activity.runOnUiThread(new Runnable() {
                        @Override
                        public void run() {
                            try {
                                Uri apkUri = Uri.parse("content://com.langram.app.updater/update.apk");
                                Intent intent = new Intent(Intent.ACTION_VIEW);
                                intent.setDataAndType(apkUri, "application/vnd.android.package-archive");
                                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                                        | Intent.FLAG_ACTIVITY_NEW_TASK);
                                activity.startActivity(intent);
                            } catch (Throwable e) {
                                downloadError = e.getMessage() != null ? e.getMessage() : "install failed";
                                downloadProgress = -2;
                            }
                        }
                    });
                } catch (Throwable e) {
                    downloadError = e.getMessage() != null ? e.getMessage() : "download failed";
                    downloadProgress = -2;
                } finally {
                    try { if (out != null) out.close(); } catch (Throwable ignored) {}
                    if (conn != null) conn.disconnect();
                }
            }
        }).start();
    }

    public static int pollDownloadProgress() {
        int p = downloadProgress;
        if (p == 101 || p == -2) {
            downloadProgress = -1;
        }
        return p;
    }

    public static String getDownloadError() {
        return downloadError != null ? downloadError : "";
    }
}
