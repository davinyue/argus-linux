# Linux platform input changes

Based on the published `gpui_platform_linux` 0.3.0 crate.

The X11 backend creates an input context only after the input method is ready
and a real window has focus. It sets and unsets XIM focus explicitly, supplies
both preedit and status styles, and updates the preedit position without
changing the input style. The XIM connection is retried after protocol errors
with a short backoff.

The backend retains the latest caret position while an input context is being
created and applies it before focusing the context. When a connection becomes
available after the field was painted, it also queries the current caret bounds.

The X11 input method changes are in `src/linux/x11/client.rs`,
`src/linux/x11/xim_handler.rs` and `src/linux/x11/window.rs`.

## Worker thread pool cap

`src/linux/dispatcher.rs` caps the default background worker pool in
`LinuxDispatcher::new` to `MAX_DEFAULT_THREADS = 4` (clamped to `2..=4`)
instead of spawning one thread per logical CPU core. Setting
`GPUI_WORKER_THREADS=<n>` overrides the default cap and clamps `<n>` to
`2..=available_parallelism`.
