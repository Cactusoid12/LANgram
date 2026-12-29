package com.langram.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.FileNotFoundException;

public class LangramUpdateProvider extends ContentProvider {
    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (getContext() == null) {
            throw new FileNotFoundException("No context");
        }
        String path = uri.getPath();
        File file;
        if (path != null && path.startsWith("/media/")) {
            String rel = path.substring("/media/".length()).replace("..", "");
            file = new File(new File(getContext().getFilesDir(), "media"), rel);
        } else {
            file = new File(getContext().getFilesDir(), "update.apk");
        }
        if (!file.exists()) {
            throw new FileNotFoundException("File not found: " + file.getName());
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        String path = uri.getPath();
        if (path != null && path.startsWith("/media/")) {
            String low = path.toLowerCase();
            if (low.endsWith(".mp4")) return "video/mp4";
            if (low.endsWith(".webm")) return "video/webm";
            if (low.endsWith(".mov")) return "video/quicktime";
            if (low.endsWith(".mkv")) return "video/x-matroska";
            if (low.endsWith(".gif")) return "image/gif";
            if (low.endsWith(".png")) return "image/png";
            if (low.endsWith(".jpg") || low.endsWith(".jpeg")) return "image/jpeg";
            if (low.endsWith(".apk")) return "application/vnd.android.package-archive";
            if (low.endsWith(".pdf")) return "application/pdf";
            if (low.endsWith(".zip")) return "application/zip";
            if (low.endsWith(".txt") || low.endsWith(".log") || low.endsWith(".md")) return "text/plain";
            return "*/*";
        }
        return "application/vnd.android.package-archive";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
