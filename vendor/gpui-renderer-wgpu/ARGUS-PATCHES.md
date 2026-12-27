# Argus local patches for `gpui_renderer_wgpu`

Based on the published `gpui_renderer_wgpu` 0.3.0 crate.

## Summary of changes

1. **Manifest cleanup (`Cargo.toml`)**
   - Removed the unused `"rayon"` feature from `dependencies.image` and
     `dev-dependencies.image`.
   - Removed the orphaned `[[bench]]` (`layout_line`) target since `benches/`
     is not included in the vendored crate.

2. **Vulkan-first, GL-fallback backend initialization (`src/wgpu_context.rs`, `src/wgpu_renderer.rs`)**
   - Added `WgpuContext::instance_for_backends` and made `WgpuContext::instance`
     honor `WGPU_BACKEND` (`wgpu::Backends::from_env()`).
   - On Linux/FreeBSD when `WGPU_BACKEND` is unset, `WgpuRenderer::new` and
     `WgpuRenderer::recover` try hardware Vulkan (`Backends::VULKAN`, rejecting
     software adapters) first. Only when a `/dev/dri/renderD*` node exists with
     no hardware Vulkan adapter (legacy OpenGL-only GPU) do they probe hardware
     GL (`Backends::GL`); if a hardware Vulkan adapter exists on the host but
     the display surface is software/remote (e.g. XRDP/Xvnc), they skip loading
     EGL/Gallium and reuse the Vulkan instance for software Vulkan (Lavapipe)
     before falling back to software GL.

3. **Right-sized per-window `WgpuAtlas` and initial GPU buffers (`src/wgpu_renderer.rs`, `src/wgpu_atlas.rs`)**
   - Kept per-window `WgpuAtlas::from_context(context)` ownership so
     single-window `PlatformAtlas` invariants and independent window teardown
     stay intact.
   - Reduced the initial `instance_buffer` / `instance_texture` capacity in
     `WgpuRendererCore::new` from `2 MiB` to `256 KiB` (existing growth logic
     scales on demand).
   - Reduced `DEFAULT_ATLAS_SIZE` from `1024x1024` to `512x512` and
     `DEDICATED_TEXTURE_THRESHOLD` from `512` to `256` in `src/wgpu_atlas.rs`.

4. **Lazy on-demand system font loading on Linux (`src/cosmic_text_system.rs`)**
   - Replaced eager `FontSystem::new()` full-`/usr/share/fonts` scanning on
     Linux with targeted `fc-match` initialization (up to 13 font files covering
     sans-serif, bold, monospace, monospace bold, and active locale), falling
     back to `FontSystem::new()` if `fc-match` is unavailable or yields no faces.
   - Resolved `system_font_fallback` to the active `fc-match` sans-serif family
     when the requested fallback (e.g. `"IBM Plex Sans"`) is not present.
   - Loaded additional requested families and bold/italic variants on demand in
     `load_family` via `fc-list` / `fc-match` (cached per family), resolved
     `all_font_names()` via `fc-list -- : family` without mmapping font files,
     and added per-codepoint `:charset=` fallback loading (capped at 512 unique
     characters) when shaping encounters missing non-ASCII glyphs.
