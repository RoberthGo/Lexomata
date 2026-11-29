//! Incrusta el icono de Lexomata en el .exe de Windows.
//! Se usa el mismo icono que la app Tauri/Android (`src-tauri/icons`) para no duplicarlo.

fn main() {
    println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut resource = winresource::WindowsResource::new();
            resource
                .set_icon("../../src-tauri/icons/icon.ico")
                .set("ProductName", "Lexomata")
                .set(
                    "FileDescription",
                    "Lexomata — simulador de autómatas y máquinas de Turing",
                );
            if let Err(error) = resource.compile() {
                println!("cargo:warning=No se pudo incrustar el icono del .exe: {error}");
            }
        }
    }
}
