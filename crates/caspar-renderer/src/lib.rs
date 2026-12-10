//! Opens the client's eframe windows on whatever graphics the machine has.
//!
//! The C++ client draws with Qt Widgets, which paint in software and need no
//! OpenGL. egui draws with a GPU API, and eframe's default, glow, needs
//! OpenGL 2 or newer. Machines where the C++ client runs fine do not always
//! have that:
//!
//! | Where | OpenGL there | What draws the window here |
//! |---|---|---|
//! | Windows over Remote Desktop, Windows Basic Display Adapter, VMs without a 3D driver | Microsoft's GDI OpenGL 1.1 | wgpu on Direct3D 12, the GPU if one is reachable, else WARP (Windows' own software rasteriser) |
//! | Linux without a GPU driver (VMs, servers, Xvfb) | Mesa llvmpipe (software) | glow on llvmpipe; where even that is missing, wgpu on Vulkan (lavapipe, the GPU) |
//! | Old GPUs with only OpenGL 1.x | none usable | wgpu on Vulkan or Direct3D 12 if the driver has it, else the software adapter |
//!
//! [`run`] tries glow first, so a machine that opened the window before
//! draws it exactly as before (and the pictures the visual parity tests
//! compare stay the same). When glow fails before the application is
//! created with an OpenGL error (no OpenGL 2 context, no matching pixel
//! format, no usable driver: [`is_opengl_error`]), it writes one warning and opens the window again with wgpu, which picks the
//! best adapter it finds and takes a software one only when nothing else
//! can present to the window ([`adapter_rank`]). The adapter it picks is
//! logged.
//!
//! `CASPARCG_RENDERER=opengl|wgpu|auto` ([`ENV`]) forces one renderer, for
//! support and for the CI job that proves the fallback works
//! (`.github/workflows/software-rendering.yml`). wgpu's own `WGPU_BACKEND`
//! still narrows the APIs wgpu looks at, and `WGPU_POWER_PREF=low` puts an
//! integrated GPU before a discrete one.
//!
//! A panic while OpenGL is set up is not caught: winit's event loop is left
//! half-run by it (X11 keeps `loop_running` set), so a retry on it would
//! never open a window. Every OpenGL failure seen so far (Windows' GDI
//! OpenGL 1.1, no GL driver on X11) comes back as an error, not a panic.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
use eframe::wgpu;

/// The environment variable that forces a renderer: `opengl`, `wgpu` or
/// `auto` (the default), case ignored.
pub const ENV: &str = "CASPARCG_RENDERER";

/// Which renderers [`run`] may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// OpenGL (glow) first, wgpu if OpenGL cannot be used.
    #[default]
    Auto,
    /// OpenGL only, as every build before the fallback.
    OpenGl,
    /// wgpu only, down to a software adapter.
    Wgpu,
}

impl Choice {
    /// Reads a value of [`ENV`]; `None` for anything else.
    pub fn parse(value: &str) -> Option<Choice> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Choice::Auto),
            "opengl" | "gl" | "glow" => Some(Choice::OpenGl),
            "wgpu" | "software" => Some(Choice::Wgpu),
            _ => None,
        }
    }

    /// The choice [`ENV`] makes; [`Choice::Auto`] (with a warning) for a
    /// value [`Choice::parse`] does not know.
    pub fn from_env() -> Choice {
        match std::env::var(ENV) {
            Ok(value) => Choice::parse(&value).unwrap_or_else(|| {
                log::warn!("{ENV}={value} is not opengl, wgpu or auto: using auto");
                Choice::Auto
            }),
            Err(_) => Choice::Auto,
        }
    }
}

/// Where the adapter stands in wgpu's pick: lower is better. Real GPUs
/// first, then virtual ones (a VM's paravirtual GPU), then anything
/// unknown, and software rasterisers (WARP, lavapipe, llvmpipe,
/// SwiftShader) last. Within one kind the native API comes before Vulkan,
/// and OpenGL last: OpenGL is what just failed. `WGPU_POWER_PREF=low`
/// ([`wgpu::PowerPreference::LowPower`]) puts integrated before discrete.
pub fn adapter_rank(info: &wgpu::AdapterInfo, preference: wgpu::PowerPreference) -> (u8, u8) {
    let low_power = preference == wgpu::PowerPreference::LowPower;
    let kind = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => u8::from(low_power),
        wgpu::DeviceType::IntegratedGpu => u8::from(!low_power),
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    let api = match info.backend {
        wgpu::Backend::Metal | wgpu::Backend::Dx12 => 0,
        wgpu::Backend::Vulkan => 1,
        wgpu::Backend::Gl => 3,
        _ => 2,
    };
    (kind, api)
}

/// The index of the adapter to use out of `infos` (the ones that can
/// present to the window), by [`adapter_rank`]; the first of equals.
pub fn pick(infos: &[wgpu::AdapterInfo], preference: wgpu::PowerPreference) -> Option<usize> {
    infos
        .iter()
        .enumerate()
        .min_by_key(|(index, info)| (adapter_rank(info, preference), *index))
        .map(|(index, _)| index)
}

/// One adapter as the log line names it.
pub fn describe(info: &wgpu::AdapterInfo) -> String {
    let mut text = format!("{} ({:?}, {:?}", info.name, info.backend, info.device_type);
    if !info.driver.is_empty() {
        text.push_str(", ");
        text.push_str(&info.driver);
        if !info.driver_info.is_empty() {
            text.push(' ');
            text.push_str(&info.driver_info);
        }
    }
    text.push(')');
    text
}

/// eframe's wgpu settings with the adapter picked by [`pick`] and logged.
pub fn wgpu_configuration() -> WgpuConfiguration {
    let mut configuration = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(create_new) = &mut configuration.wgpu_setup {
        // No debug layer or validation, in debug builds either: with them
        // the Vulkan loader's notes on a machine without a Vulkan driver
        // ("Possibly missing Vulkan driver?") reach the log as errors while
        // wgpu goes on to Direct3D 12. WGPU_DEBUG=1 / WGPU_VALIDATION=1
        // still turn them on.
        create_new.instance_descriptor.flags = wgpu::InstanceFlags::empty().with_env();
        create_new.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            let usable: Vec<&wgpu::Adapter> = adapters
                .iter()
                .filter(|adapter| surface.is_none_or(|s| adapter.is_surface_supported(s)))
                .collect();
            let infos: Vec<wgpu::AdapterInfo> = usable.iter().map(|a| a.get_info()).collect();
            let preference =
                wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance);
            let Some(index) = pick(&infos, preference) else {
                let all: Vec<String> = adapters.iter().map(|a| describe(&a.get_info())).collect();
                return Err(if all.is_empty() {
                    "no graphics adapter, not even a software one".to_owned()
                } else {
                    format!("no adapter can draw to the window: {}", all.join("; "))
                });
            };
            let info = &infos[index];
            if info.device_type == wgpu::DeviceType::Cpu {
                log::warn!(
                    "No graphics card can draw the window: drawing in software on {}, which uses more CPU",
                    describe(info)
                );
            } else {
                log::info!("Drawing with wgpu on {}", describe(info));
            }
            Ok(usable[index].clone())
        }));
    }
    configuration
}

/// Why [`run`] could not open the window.
#[derive(Debug)]
pub enum Error {
    /// The window failed: the one renderer tried, an error that was not
    /// OpenGL's, or the window's end after the application had started.
    Eframe(eframe::Error),
    /// OpenGL failed before the application was created, and wgpu after.
    Both {
        /// Why OpenGL could not be used.
        opengl: String,
        /// Why wgpu could not be used.
        wgpu: eframe::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Eframe(error) => write!(f, "{error}"),
            Error::Both { opengl, wgpu } => write!(
                f,
                "the window could not be opened: OpenGL: {opengl}; wgpu: {wgpu}"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<eframe::Error> for Error {
    fn from(error: eframe::Error) -> Self {
        Error::Eframe(error)
    }
}

/// Whether `error` says OpenGL cannot draw the window (no context, no
/// matching configuration, OpenGL older than 2), the failures wgpu can
/// stand in for. Anything else (no display, the event loop, the
/// application's own constructor) would fail on wgpu too, and is returned
/// as it is.
pub fn is_opengl_error(error: &eframe::Error) -> bool {
    matches!(
        error,
        eframe::Error::OpenGL(_) | eframe::Error::Glutin(_) | eframe::Error::NoGlutinConfigs(..)
    )
}

/// The application's constructor, kept until a renderer gets that far.
type Create<S> = Box<dyn FnOnce(&eframe::CreationContext<'_>, S) -> Box<dyn eframe::App>>;

/// Opens the window with `create` and runs it until it closes, like
/// [`eframe::run_native`], on the renderer [`Choice::from_env`] allows:
/// OpenGL first, wgpu when OpenGL fails before `create` was called.
///
/// `state` is handed to `create` once, on whichever renderer gets that far.
pub fn run<S: 'static>(
    app_name: &str,
    native: eframe::NativeOptions,
    state: S,
    create: impl FnOnce(&eframe::CreationContext<'_>, S) -> Box<dyn eframe::App> + 'static,
) -> Result<(), Error> {
    run_with(Choice::from_env(), app_name, native, state, create)
}

/// [`run`] with the choice given instead of read from [`ENV`].
pub fn run_with<S: 'static>(
    choice: Choice,
    app_name: &str,
    mut native: eframe::NativeOptions,
    state: S,
    create: impl FnOnce(&eframe::CreationContext<'_>, S) -> Box<dyn eframe::App> + 'static,
) -> Result<(), Error> {
    // The window must give control back when it closes for a second
    // attempt to reuse winit's event loop (eframe keeps it per thread).
    native.run_and_return = true;
    native.wgpu_options = wgpu_configuration();

    let create: Create<S> = Box::new(create);
    let pending = Rc::new(RefCell::new(Some((state, create))));
    let creator = |renderer: &'static str| -> eframe::AppCreator<'static> {
        let pending = Rc::clone(&pending);
        Box::new(move |cc| {
            let (state, create) = pending
                .borrow_mut()
                .take()
                .ok_or("the application was already created")?;
            log::info!("Drawing the window with {renderer}");
            Ok(create(cc, state))
        })
    };

    if choice != Choice::Wgpu {
        native.renderer = eframe::Renderer::Glow;
        let failure = match eframe::run_native(app_name, native.clone(), creator("OpenGL (glow)")) {
            Ok(()) => return Ok(()),
            Err(error)
                if choice == Choice::OpenGl
                    || pending.borrow().is_none()
                    || !is_opengl_error(&error) =>
            {
                return Err(error.into())
            }
            Err(error) => error.to_string(),
        };
        log::warn!("OpenGL cannot draw the window ({failure}): falling back to wgpu");
        native.renderer = eframe::Renderer::Wgpu;
        return eframe::run_native(app_name, native, creator("wgpu")).map_err(|wgpu| {
            if pending.borrow().is_none() {
                // wgpu opened the window; this is how it ended, not a
                // failure to open.
                Error::Eframe(wgpu)
            } else {
                Error::Both {
                    opengl: failure,
                    wgpu,
                }
            }
        });
    }

    native.renderer = eframe::Renderer::Wgpu;
    Ok(eframe::run_native(app_name, native, creator("wgpu"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIGH: wgpu::PowerPreference = wgpu::PowerPreference::HighPerformance;

    fn info(
        name: &str,
        device_type: wgpu::DeviceType,
        backend: wgpu::Backend,
    ) -> wgpu::AdapterInfo {
        wgpu::AdapterInfo {
            name: name.to_owned(),
            ..wgpu::AdapterInfo::new(device_type, backend)
        }
    }

    #[test]
    fn env_values() {
        assert_eq!(Choice::parse("auto"), Some(Choice::Auto));
        assert_eq!(Choice::parse(""), Some(Choice::Auto));
        assert_eq!(Choice::parse("OpenGL"), Some(Choice::OpenGl));
        assert_eq!(Choice::parse(" wgpu "), Some(Choice::Wgpu));
        assert_eq!(Choice::parse("software"), Some(Choice::Wgpu));
        assert_eq!(Choice::parse("vulkan"), None);
    }

    #[test]
    fn rdp_without_gpu_takes_warp() {
        // Remote Desktop on a machine without a GPU: DXGI lists only WARP.
        let infos = [info(
            "Microsoft Basic Render Driver",
            wgpu::DeviceType::Cpu,
            wgpu::Backend::Dx12,
        )];
        assert_eq!(pick(&infos, HIGH), Some(0));
    }

    #[test]
    fn a_gpu_wins_over_software() {
        let infos = [
            info(
                "Microsoft Basic Render Driver",
                wgpu::DeviceType::Cpu,
                wgpu::Backend::Dx12,
            ),
            info("llvmpipe", wgpu::DeviceType::Cpu, wgpu::Backend::Vulkan),
            info(
                "VMware SVGA 3D",
                wgpu::DeviceType::VirtualGpu,
                wgpu::Backend::Dx12,
            ),
        ];
        assert_eq!(pick(&infos, HIGH), Some(2));
        let infos = [
            info(
                "Intel UHD",
                wgpu::DeviceType::IntegratedGpu,
                wgpu::Backend::Vulkan,
            ),
            info(
                "NVIDIA RTX",
                wgpu::DeviceType::DiscreteGpu,
                wgpu::Backend::Gl,
            ),
        ];
        assert_eq!(pick(&infos, HIGH), Some(1));
    }

    #[test]
    fn native_api_before_vulkan_before_gl() {
        let infos = [
            info("GPU", wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Gl),
            info("GPU", wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Vulkan),
            info("GPU", wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Dx12),
        ];
        assert_eq!(pick(&infos, HIGH), Some(2));
        let infos = [
            info("llvmpipe", wgpu::DeviceType::Cpu, wgpu::Backend::Gl),
            info("lavapipe", wgpu::DeviceType::Cpu, wgpu::Backend::Vulkan),
        ];
        assert_eq!(pick(&infos, HIGH), Some(1));
    }

    #[test]
    fn nothing_to_pick() {
        assert_eq!(pick(&[], HIGH), None);
    }

    #[test]
    fn log_line_names_the_driver() {
        let mut lavapipe = info(
            "llvmpipe (LLVM 19.1.1, 256 bits)",
            wgpu::DeviceType::Cpu,
            wgpu::Backend::Vulkan,
        );
        lavapipe.driver = "llvmpipe".to_owned();
        lavapipe.driver_info = "Mesa 25.0.7".to_owned();
        assert_eq!(
            describe(&lavapipe),
            "llvmpipe (LLVM 19.1.1, 256 bits) (Vulkan, Cpu, llvmpipe Mesa 25.0.7)"
        );
    }

    #[test]
    fn low_power_puts_integrated_first() {
        let infos = [
            info(
                "NVIDIA RTX",
                wgpu::DeviceType::DiscreteGpu,
                wgpu::Backend::Dx12,
            ),
            info(
                "Intel UHD",
                wgpu::DeviceType::IntegratedGpu,
                wgpu::Backend::Dx12,
            ),
            info("WARP", wgpu::DeviceType::Cpu, wgpu::Backend::Dx12),
        ];
        assert_eq!(pick(&infos, HIGH), Some(0));
        assert_eq!(pick(&infos, wgpu::PowerPreference::LowPower), Some(1));
        assert_eq!(pick(&infos, wgpu::PowerPreference::None), Some(0));
    }

    #[test]
    fn only_opengl_errors_fall_back() {
        let painter = eframe::Error::OpenGL(eframe::egui_glow::PainterError::from(
            "egui_glow requires opengl 2.0+. ".to_owned(),
        ));
        assert!(is_opengl_error(&painter));
        let app = eframe::Error::AppCreation("the database is locked".into());
        assert!(!is_opengl_error(&app));
    }
}
