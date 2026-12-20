package org.shinkirou.shinkiemu

import android.app.Activity
import android.graphics.PixelFormat
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import org.json.JSONArray

/** Application-local, transparent hit targets. Only Rust interprets the contacts. */
internal class ControlWindows(
    private val activity: Activity,
    private val send: (Long, Int, Int, Int, Float, Float) -> Unit,
) {
    private val windows = mutableListOf<View>()
    private var generation = 0L
    private var bounds = "[]"
    private var focused = false

    fun update(next: Long, json: String) {
        if (next <= generation) return
        clear()
        generation = next
        bounds = json
        attach()
    }

    fun focus(value: Boolean) {
        if (focused == value) return
        focused = value
        if (value) attach() else clear()
    }

    private fun clear() {
        send(generation, -1, -1, 3, 0f, 0f)
        windows.forEach { activity.windowManager.removeViewImmediate(it) }
        windows.clear()
    }

    private fun attach() {
        if (!focused || activity.isFinishing || activity.isDestroyed) return
        val token = activity.window.decorView.windowToken ?: return
        val layout = JSONArray(bounds)
        val epoch = generation
        for (index in 0 until layout.length()) {
            val rect = layout.getJSONArray(index)
            val size = rect.getInt(2)
            val height = rect.getInt(3)
            val target = rect.getInt(4)
            if (size <= 0 || height <= 0) continue
            val params = WindowManager.LayoutParams(
                size, height, WindowManager.LayoutParams.TYPE_APPLICATION_PANEL,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                    WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
                    WindowManager.LayoutParams.FLAG_SPLIT_TOUCH or
                    WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                PixelFormat.TRANSLUCENT,
            ).apply {
                this.token = token
                gravity = Gravity.TOP or Gravity.LEFT
                x = rect.getInt(0)
                y = rect.getInt(1)
                setTitle("ShinkiEMU control $index")
            }
            val region = View(activity)
            region.setOnTouchListener { _, e ->
                fun sample(i: Int, phase: Int) {
                    if (target >= 0) {
                        send(epoch, target, e.getPointerId(i), phase, e.getX(i), e.getY(i))
                    } else {
                        val source = when (e.getToolType(i)) {
                            MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> -3
                            MotionEvent.TOOL_TYPE_MOUSE -> -4
                            else -> -2
                        }
                        send(epoch, source, e.getPointerId(i), phase, e.getX(i) + params.x, e.getY(i) + params.y)
                    }
                }
                when (e.actionMasked) {
                    MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> sample(e.actionIndex, 0)
                    MotionEvent.ACTION_MOVE -> for (i in 0 until e.pointerCount) sample(i, 1)
                    MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> sample(e.actionIndex, 2)
                    MotionEvent.ACTION_CANCEL -> for (i in 0 until e.pointerCount) sample(i, 3)
                }
                true
            }
            try {
                activity.windowManager.addView(region, params)
                windows.add(region)
            } catch (_: WindowManager.BadTokenException) {
                clear()
                return
            }
        }
    }
}
