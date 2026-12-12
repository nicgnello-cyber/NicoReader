//! Su Windows l'eseguibile porta con se' l'icona, il nome che mostrano
//! Esplora file e Gestione attivita', e lo stesso manifest delle altre app
//! Nico (percorsi lunghi, DPI per monitor, controlli comuni moderni).
//!
//! L'icona si disegna in `risorse/icona.svg`; le sue misure si rifanno con
//! `cargo run -p fumetto-strumenti -- icona-video`.

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="NicoVideo" version="0.0.0.0"/>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=risorse/nicovideo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("risorse/nicovideo.ico")
        .set("FileDescription", "NicoVideo")
        .set("ProductName", "NicoVideo")
        .set_manifest(MANIFEST);
    if let Err(e) = res.compile() {
        panic!("risorse di Windows (icona, manifest): {e}");
    }
}
