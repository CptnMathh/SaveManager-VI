// Intègre l'icône et les informations de version dans SaveManager.exe
// (Windows uniquement). Un échec n'arrête jamais le build : l'exe est
// alors simplement produit sans icône.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "SaveManager VI");
            res.set(
                "FileDescription",
                "SaveManager - gestionnaire de saves pour GTA 6",
            );
            res.set("OriginalFilename", "SaveManager.exe");
            if let Err(e) = res.compile() {
                println!("cargo:warning=icone non integree : {e}");
            }
        }
    }
}
