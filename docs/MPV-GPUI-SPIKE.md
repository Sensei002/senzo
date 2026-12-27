# SENZO GPUI — Native MPV Rendering Feasibility (M3 Spike Findings)

> **Status:** Investigation complete; prototype not yet built or validated on Windows
> **Scope:** determine how `playback-mpv` / `app/src/mpv_integration.rs` can render video inside a GPUI window on Windows without a floating external player.

This document records the technical findings and the recommended path for M3. It does not claim that in-window playback works yet; the prototype and device tests in `docs/WINDOWS-GPUI-MIGRATION.md` remain open.

## 1. Existing Slint playback pipeline

- `playback-mpv/build.rs` downloads and pins the optimized libmpv runtime from `mpv.lock.json` (`mpv 0.42.0.38-git`, libmpv client API 2.5, dynamic linkage, `libmpv-2.dll` next to the executable). This already works on Windows CI/runners and can be reused by GPUI without new native tooling.
- `PlaybackRuntime::start` (`playback-mpv/src/actor.rs`) creates an MPV client with `vo=libmpv`, `idle=yes`, `input-vo-keyboard=no`, copy-safe `hwdec`, actor-thread command serialization, property observation, HDR mode selection, spatial-audio detection, and emits `PlaybackEvent`s through a callback. It exposes `PlaybackController`, `RenderSource`, `PreviewRuntime`, `ThumbnailRuntime`.
- `RenderSource::create_context` (`playback-mpv/src/render.rs`) creates an `MPV_RENDER_API_TYPE_OPENGL` render context using an application-provided OpenGL proc-address loader. `RenderContext::render()` renders into an OpenGL FBO supplied via `MPV_RENDER_PARAM_OPENGL_FBO`; textures are managed by `glow`; double-buffered `VideoTexture` handles are exposed.
- `app/src/mpv_integration.rs` is tightly coupled to Slint: it requires `slint::GraphicsAPI::NativeOpenGL { get_proc_address }`, creates the render context on Slint's WGL/OpenGL context, calls `ensure_video_textures` on resize, renders each frame into Slint's borrowed texture, and forwards MPV events through Slint callbacks/event loop. `actor.rs` explicitly notes that `vo=libmpv` plus copy-safe decoding exists because Slint supplies an OpenGL context and D3D11 surfaces would need ANGLE.

## 2. GPUI Windows rendering reality (pinned revision `66c3bc7`)

- `gpui_platform::application()` on Windows builds `gpui_platform_windows::WindowsPlatform`, whose renderer is **Direct3D 11** (`gpui_renderer_d3d11` in `crates/gpui_platform_windows/src/graphics.rs`, enabled by the `d3d11` feature) and uses DirectComposition where available.
- GPUI does **not** create or expose an OpenGL context, and its public `Window`/`PlatformWindow` API has no hook for borrowing a texture/FBO or registering an external GPU surface.
- The native `HWND` is stored privately in `WindowsWindowInner` (`gpui_platform_windows/src/window.rs`); `gpui::Window::window_handle()` returns GPUI's own `AnyWindowHandle`, not the Win32 handle. The platform crate currently exposes no public HWND accessor.
- GPUI's public image path accepts `ImageSource::Render(Arc<RenderImage>)` / `Image(Arc<Image>)` (BGRA frames uploaded through the renderer), plus `Resource::Uri` remote images through the configured `HttpClient`.

## 3. Options evaluated

### A. Reuse the existing OpenGL FBO render context directly — **not viable as-is**

`RenderContext` requires a current desktop OpenGL context with WGL proc resolution. GPUI's Windows renderer is D3D11 and exposes no OpenGL context. Adding an OpenGL renderer to GPUI or hooking its D3D11 scene with an external texture is a large upstream change, not a migration task.

### B. Native child HWND with MPV's own video output — **recommended primary path**

Create a Win32 child window (`WS_CHILD`, clipped, positioned inside the GPUI client area) and let a dedicated MPV instance render into it with `vo=gpu` (D3D11/ANGLE) and `wid=<child hwnd>`:

- Keeps hardware decoding, HDR, shaders, subtitle rendering, and GPU scaling inside MPV; no per-frame CPU copy.
- Works with the already-pinned libmpv runtime; `playback-mpv` needs an embedding mode (`PlayerConfig` / runtime variant that accepts an HWND, skips `vo=libmpv`/`RenderSource`, and keeps the existing actor/command/event/state layer).
- Requires solving:
  1. **HWND access**: either a small upstream/patched accessor in `gpui_platform_windows` (or a wrapper `Platform` that records the HWND when GPUI creates the window) or, as a spike-only fallback, locating the process's top-level window via Win32 (`EnumWindows` + `GetWindowThreadProcessId`) and creating the child beneath it.
  2. **Bounds sync**: translate GPUI player-region bounds (logical pixels × scale factor, accounting for client-area offset) to child-window coordinates on layout/resize/DPI change and on fullscreen enter/exit. Hide/destroy the child when leaving the player.
  3. **Z-order and controls**: child HWNDs paint above the parent's GPUI-painted content, so GPUI-drawn controls overlays over the video area are obscured. Options to validate in the spike: (a) keep controls in a docked GPUI region outside the child rect (functional but changes overlay UX), (b) a second layered/owned overlay surface for controls, (c) extend GPUI's platform layer to support a native-child hole/composition region. The spike must pick and document one before M10.
  4. **Input**: forward keyboard/pointer events to GPUI (MPV `input-vo-keyboard=no`, `input-default-bindings=no`, focus handling) so the existing GPUI shortcuts/controls stay authoritative.
  5. **Lifecycle**: destroy the child window and MPV runtime together; verify no leaked HWND/GPU resources across repeated open/close and device-loss recovery.

### C. libmpv software render API + GPUI texture upload — **fallback / prototype shortcut**

libmpv supports `MPV_RENDER_API_TYPE_SW` (BGRA/RGBA output into a caller buffer). A GPUI adapter could copy each frame into a `RenderImage`/texture and draw it as a normal element:

- Advantages: no native handles, works inside GPUI's scene graph, overlays/controls compose normally, fast to prototype on any Windows runner.
- Costs: CPU decode/scale/copy + full-frame upload each frame; no hardware decoding/HDR/shaders; high CPU/GPU bandwidth at 1080p+; unlikely acceptable for the final player on modest hardware.
- Useful only as a short-lived spike/fallback to validate core playback state and GPUI overlays while option B's native surface work lands.

### D. D3D11 shared texture interop — **not available in the pinned runtime**

The pinned libmpv build/headers expose only the OpenGL and software render APIs (`render.h`, `render_gl.h` in `mpv.lock.json`; no D3D11 render API). Exposing a shared D3D11 texture would require a custom libmpv build and GPUI renderer support for external textures. Not pursued.

## 4. Recommended architecture

1. **Keep the existing core/playback state layer**: `PlaybackRuntime` actor, commands, events, track/chapter/HDR/spatial-audio handling, watch-progress integration, and stream resolution stay host-neutral.
2. **Add a GPUI playback host** in `app-gpui` that owns:
   - the player lifecycle and event pump (Tokio task → GPUI entity snapshots),
   - a Windows-native video surface manager (option B) behind a small trait so a software fallback (option C) can be tested independently,
   - bounds/fullscreen synchronization and cleanup.
3. **Extend `playback-mpv` minimally** with an embedded-window mode (`vo=gpu` + `wid`) that shares the actor loop, option setup, event parsing, and shutdown path instead of forking a second MPV wrapper.
4. **Spike order (M3 gate):**
   - Add HWND discovery/creation and a child window in a minimal GPUI window; verify positioning/resize/fullscreen/clipping.
   - Play a local H.264/AAC MP4 via embedded MPV (`vo=gpu`, `wid`); confirm audio starts/stops and video is inside the GPUI window.
   - Verify repeated open/close (20+ cycles), window resize during playback, fullscreen enter/exit, and clean process exit.
   - Decide the controls-over-video approach (dock vs overlay surface vs GPUI platform patch) and record constraints.
   - Only then implement M10 player UX on top.

## 5. Validation checklist (to complete before marking M3 done)

- [ ] Local video renders inside the GPUI window (not a separate floating window).
- [ ] Correct aspect ratio and clipping on resize; DPI 100/125/150%.
- [ ] Fullscreen entry/exit restores bounds and z-order.
- [ ] Audio initializes and stops cleanly; no background playback after closing.
- [ ] Repeated player create/destroy does not leak HWNDs, threads, or GPU resources.
- [ ] Device-loss/render-failure path is handled or explicitly reported.
- [ ] Chosen approach and constraints documented in this file and the migration roadmap.

## 6. Current status

- Findings and option analysis: **done** (this document).
- Prototype code, HWND surface, embedded MPV mode, and runtime validation: **not done** — requires a Windows GUI test environment with MSVC and the pinned libmpv runtime. CI remains headless/compile-only and cannot prove video rendering.
