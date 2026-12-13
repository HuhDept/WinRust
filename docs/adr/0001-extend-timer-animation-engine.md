---
status: accepted
---

# Extend the timer-driven animation model for panel motion

Panel animations today live on a self-made loop: per-element progress values (hv), a BUSY flag, and a 16 ms timer that repaints the whole surface; the only easing is a local smoothstep. We will extend that model - shared easing math (cubic-bezier with Fluent duration tokens) and spring integrators, per-surface progress, and layered windows where fade is needed - instead of building a central animator or rewriting surfaces on DWM composition. The existing loop already gives interruptible, reversible transitions at near-zero marginal cost per animation, which is exactly the motion behaviour panel surfaces need.

## Considered Options

- **Extend hv + BUSY + 16 ms timer (chosen)**: fits the message-loop paint model; reversal mid-flight and spring velocity preservation come naturally; risk stays inside the topbar plugin.
- **Central animator with vsync / DWM composition**: rejected - it rewrites how every surface renders, adds synchronisation between a composition thread and the UI thread, and buys per-pixel alpha/GPU easing the panel does not need.
- **Windows Animation Manager (UIAnimation)**: rejected - legacy API, poor fit for hand-drawn GDI surfaces and spring behaviour.

## Consequences

- Full-surface repaint per animation frame remains the cost model; new animations must stay interruptible and cheap (one more progress value per element).
- Preview, tip, Alt+Tab and toast windows are not layered today; giving them fade means changing their window styles.
- Spring/easing integration runs on the UI thread with the existing dt cap, so under heavy load motion slows down rather than jumps.
- Panel animation enablement is independent of the Windows Animation effects setting by product decision; the panel own toggle is the only gate.
