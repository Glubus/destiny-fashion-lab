//! Feasibility probes: a hidden GPUI window and a GLSL → WGSL translation.

use std::error::Error;

/// A GPUI window that never shows and never takes focus: the probe proves
/// the crate builds and its platform starts on this machine.
pub fn gpui_window() -> Result<(), Box<dyn Error>> {
    struct Root;
    impl gpui::Render for Root {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }
    use gpui::AppContext as _;
    let started = std::time::Instant::now();
    let probe = move |cx: &mut gpui::App| {
        let options = gpui::WindowOptions {
            show: false,
            focus: false,
            ..Default::default()
        };
        // Never activated: `cx.activate(false)` is not called, and the
        // window itself asks for no focus.
        let opened = cx.open_window(options, |_window, cx| cx.new(|_| Root));
        eprintln!("gpui: platform up in {:?}", started.elapsed());
        let _ = &opened;
        cx.quit();
    };
    gpui_platform::application().run(probe);
    eprintln!("gpui: probe done in {:?}", started.elapsed());
    Ok(())
}

/// Parses the fragment shader at `input` and writes its WGSL to `output`.
pub fn glsl(input: &str, output: &str) -> Result<(), Box<dyn Error>> {
    let source = std::fs::read_to_string(input)?;
    let mut frontend = naga::front::glsl::Frontend::default();
    let options = naga::front::glsl::Options {
        stage: naga::ShaderStage::Fragment,
        defines: Default::default(),
    };
    let module = frontend
        .parse(&options, &source)
        .map_err(|error| format!("glsl: {error:?}"))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|error| format!("validate: {error:?}"))?;
    let wgsl =
        naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())?;
    std::fs::write(output, &wgsl)?;
    eprintln!("wgsl written to {output} ({} bytes)", wgsl.len());
    Ok(())
}
