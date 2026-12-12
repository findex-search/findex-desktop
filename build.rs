//! Compiles the Slint UI (`ui/app.slint`) with the Fluent style (Windows 11 look; follows the
//! system's dark or light mode), and on Windows embeds the app icon in the .exe.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config)?;
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon/findex.ico")
            .compile()?;
    }
    Ok(())
}
