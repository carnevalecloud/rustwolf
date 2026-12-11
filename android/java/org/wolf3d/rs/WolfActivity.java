package org.wolf3d.rs;

import android.os.Build;
import android.view.DisplayCutout;
import android.view.View;
import android.view.ViewTreeObserver;
import android.view.WindowInsets;
import org.libsdl.app.SDLActivity;

/** SDL activity that reports the safe-area insets (status bar, notch, gesture bar) to the native code. */
public class WolfActivity extends SDLActivity {
    private static native void nativeInsets(int left, int top, int right, int bottom);

    private void report() {
        try {
            View v = getWindow().getDecorView();
            WindowInsets in = v.getRootWindowInsets();
            if (in == null) return;
            int l = in.getSystemWindowInsetLeft(), t = in.getSystemWindowInsetTop();
            int r = in.getSystemWindowInsetRight(), b = in.getSystemWindowInsetBottom();
            if (Build.VERSION.SDK_INT >= 28) {
                DisplayCutout c = in.getDisplayCutout();
                if (c != null) {
                    l = Math.max(l, c.getSafeInsetLeft()); t = Math.max(t, c.getSafeInsetTop());
                    r = Math.max(r, c.getSafeInsetRight()); b = Math.max(b, c.getSafeInsetBottom());
                }
            }
            nativeInsets(l, t, r, b);
        } catch (Throwable e) { /* native library not ready yet */ }
    }

    @Override
    protected void onStart() {
        super.onStart();
        final View v = getWindow().getDecorView();
        v.getViewTreeObserver().addOnGlobalLayoutListener(new ViewTreeObserver.OnGlobalLayoutListener() {
            @Override public void onGlobalLayout() { report(); }
        });
        v.post(new Runnable() { @Override public void run() { report(); } });
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        report();
    }
}
