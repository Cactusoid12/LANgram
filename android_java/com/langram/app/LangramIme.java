package com.langram.app;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.DialogInterface;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

public class LangramIme {
    private static volatile Dialog activeDialog = null;
    private static volatile String currentText = "";
    private static volatile String submittedText = "";
    private static volatile boolean submitted = false;
    private static volatile boolean closed = false;
    private static volatile boolean isOpen = false;
    private static volatile int activeTarget = 0; // 0 = chat, 1 = name, 2 = addr, 3 = edit, 4 = msg_search, 5 = chat_search
    private static final Object LOCK = new Object();

    private static int dp(Context ctx, float dp) {
        return Math.round(TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, dp, ctx.getResources().getDisplayMetrics()));
    }

    public static String getStr(Context ctx, String name, String fallback) {
        if (ctx == null) return fallback;
        try {
            int id = ctx.getResources().getIdentifier(name, "string", ctx.getPackageName());
            if (id != 0) {
                return ctx.getString(id);
            }
        } catch (Throwable ignored) {}
        return fallback;
    }

    public static String getSystemLocale(Activity activity) {
        try {
            if (activity != null && Build.VERSION.SDK_INT >= 24) {
                android.os.LocaleList list = activity.getResources().getConfiguration().getLocales();
                if (list != null && !list.isEmpty()) {
                    return list.get(0).toLanguageTag();
                }
            }
            return java.util.Locale.getDefault().getLanguage();
        } catch (Throwable ignored) {
            return "en";
        }
    }

    public static float getBottomInsetDp(Activity activity) {
        if (activity == null) return 48.0f;
        try {
            float density = activity.getResources().getDisplayMetrics().density;
            if (density <= 0.0f) density = 1.0f;
            int insetPx = 0;
            View decor = activity.getWindow() != null ? activity.getWindow().getDecorView() : null;
            if (decor != null && Build.VERSION.SDK_INT >= 23) {
                android.view.WindowInsets wi = decor.getRootWindowInsets();
                if (wi != null) {
                    if (Build.VERSION.SDK_INT >= 30) {
                        insetPx = wi.getInsets(android.view.WindowInsets.Type.navigationBars()).bottom;
                    } else {
                        insetPx = wi.getSystemWindowInsetBottom();
                    }
                }
            }
            if (insetPx <= 0) {
                int resId = activity.getResources().getIdentifier(
                        "navigation_bar_height", "dimen", "android");
                if (resId > 0) {
                    insetPx = activity.getResources().getDimensionPixelSize(resId);
                }
            }
            float dpVal = insetPx / density;
            return Math.max(dpVal, 16.0f);
        } catch (Throwable ignored) {
            return 48.0f;
        }
    }

    public static void show(
            final Activity activity,
            final String initialText,
            final String hint,
            final String submitLabel,
            final int target,
            final int bgColor,
            final int inputBgColor,
            final int textColor,
            final int hintColor,
            final int accentColor
    ) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                dismissInternal(false);

                synchronized (LOCK) {
                    currentText = initialText != null ? initialText : "";
                    submittedText = "";
                    submitted = false;
                    closed = false;
                    isOpen = true;
                    activeTarget = target;
                }

                final Dialog dialog = new Dialog(activity);
                dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);

                LinearLayout bar = new LinearLayout(activity);
                bar.setOrientation(LinearLayout.HORIZONTAL);
                bar.setGravity(Gravity.CENTER_VERTICAL);
                bar.setBackgroundColor(bgColor);
                int padH = dp(activity, 10);
                int padV = dp(activity, 8);
                bar.setPadding(padH, padV, padH, padV);

                final EditText edit = new EditText(activity);
                edit.setText(currentText);
                edit.setSelection(currentText.length());
                edit.setHint(hint != null ? hint : "");
                edit.setTextColor(textColor);
                edit.setHintTextColor(hintColor);
                edit.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
                edit.setCursorVisible(true);
                if (Build.VERSION.SDK_INT >= 29) {
                    try {
                        GradientDrawable cursor = new GradientDrawable();
                        cursor.setSize(dp(activity, 2), dp(activity, 20));
                        cursor.setColor(accentColor);
                        edit.setTextCursorDrawable(cursor);
                    } catch (Throwable ignored) {}
                }
                edit.setSingleLine(true);
                edit.setInputType(InputType.TYPE_CLASS_TEXT
                        | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                        | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT);
                edit.setImeOptions(target == 0
                        ? EditorInfo.IME_ACTION_SEND
                        : ((target == 4 || target == 5)
                                ? EditorInfo.IME_ACTION_SEARCH
                                : EditorInfo.IME_ACTION_DONE));

                GradientDrawable inputBg = new GradientDrawable();
                inputBg.setColor(inputBgColor);
                inputBg.setCornerRadius(dp(activity, 20));
                edit.setBackground(inputBg);
                edit.setPadding(dp(activity, 14), dp(activity, 9), dp(activity, 14), dp(activity, 9));

                LinearLayout.LayoutParams editLp = new LinearLayout.LayoutParams(
                        0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.0f);
                editLp.setMargins(0, 0, dp(activity, 8), 0);
                bar.addView(edit, editLp);

                Button btn = new Button(activity);
                btn.setAllCaps(false);
                btn.setText(submitLabel != null && !submitLabel.isEmpty() ? submitLabel : "OK");
                btn.setTextColor(Color.WHITE);
                btn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
                GradientDrawable btnBg = new GradientDrawable();
                btnBg.setColor(accentColor);
                btnBg.setCornerRadius(dp(activity, 18));
                btn.setBackground(btnBg);
                btn.setPadding(dp(activity, 14), 0, dp(activity, 14), 0);
                btn.setMinHeight(dp(activity, 40));
                btn.setMinimumHeight(dp(activity, 40));
                btn.setMinWidth(dp(activity, 56));
                btn.setMinimumWidth(dp(activity, 56));

                LinearLayout.LayoutParams btnLp = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.WRAP_CONTENT, dp(activity, 40));
                bar.addView(btn, btnLp);

                edit.addTextChangedListener(new TextWatcher() {
                    @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
                    @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
                    @Override public void afterTextChanged(Editable s) {
                        currentText = s != null ? s.toString() : "";
                    }
                });

                edit.setOnEditorActionListener(new TextView.OnEditorActionListener() {
                    @Override
                    public boolean onEditorAction(TextView v, int actionId, KeyEvent event) {
                        boolean isEnter = event != null
                                && event.getKeyCode() == KeyEvent.KEYCODE_ENTER
                                && event.getAction() == KeyEvent.ACTION_DOWN;
                        if (actionId == EditorInfo.IME_ACTION_SEND
                                || actionId == EditorInfo.IME_ACTION_DONE
                                || actionId == EditorInfo.IME_ACTION_SEARCH
                                || isEnter) {
                            submitAndClose(edit);
                            return true;
                        }
                        return false;
                    }
                });

                btn.setOnClickListener(new View.OnClickListener() {
                    @Override
                    public void onClick(View v) {
                        submitAndClose(edit);
                    }
                });

                dialog.setOnDismissListener(new DialogInterface.OnDismissListener() {
                    @Override
                    public void onDismiss(DialogInterface d) {
                        if (activeDialog == dialog) {
                            activeDialog = null;
                        }
                        synchronized (LOCK) {
                            isOpen = false;
                            closed = true;
                        }
                    }
                });

                dialog.setContentView(bar);
                dialog.setCanceledOnTouchOutside(true);

                Window w = dialog.getWindow();
                if (w != null) {
                    w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
                    w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
                    w.setGravity(Gravity.BOTTOM);
                    w.setLayout(
                            WindowManager.LayoutParams.MATCH_PARENT,
                            WindowManager.LayoutParams.WRAP_CONTENT);
                    w.setSoftInputMode(
                            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE
                            | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
                }

                activeDialog = dialog;
                dialog.show();

                edit.requestFocus();
                edit.post(new Runnable() {
                    @Override
                    public void run() {
                        InputMethodManager imm = (InputMethodManager)
                                activity.getSystemService(Context.INPUT_METHOD_SERVICE);
                        if (imm != null) {
                            imm.showSoftInput(edit, InputMethodManager.SHOW_IMPLICIT);
                        }
                    }
                });
            }
        });
    }

    public static void hide(final Activity activity) {
        if (activity == null) return;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                dismissInternal(true);
            }
        });
    }

    private static void submitAndClose(EditText edit) {
        String text = edit.getText() != null ? edit.getText().toString() : "";
        synchronized (LOCK) {
            if (submitted) {
                return;
            }
            submittedText = text;
            currentText = "";
            submitted = true;
        }
        edit.setText("");
        dismissInternal(true);
    }

    private static void dismissInternal(boolean markClosed) {
        Dialog d = activeDialog;
        activeDialog = null;
        if (d != null) {
            try {
                d.dismiss();
            } catch (Throwable ignored) {}
        }
        synchronized (LOCK) {
            isOpen = false;
            if (markClosed) {
                closed = true;
            }
        }
    }

    // Returns status bits:
    //   bit 0 (1): isOpen
    //   bit 1 (2): submitted (cleared after read)
    //   bit 2 (4): closed (cleared after read)
    public static int pollFlags() {
        synchronized (LOCK) {
            int flags = isOpen ? 1 : 0;
            if (submitted) {
                flags |= 2;
                submitted = false;
            }
            if (closed) {
                flags |= 4;
                closed = false;
            }
            return flags;
        }
    }

    public static String getText() {
        synchronized (LOCK) {
            return currentText != null ? currentText : "";
        }
    }

    public static String consumeSubmittedText() {
        synchronized (LOCK) {
            String t = submittedText != null ? submittedText : "";
            submittedText = "";
            currentText = "";
            return t;
        }
    }

    public static int getTarget() {
        return activeTarget;
    }
}
