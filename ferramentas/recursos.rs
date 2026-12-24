// Põe ícone, nome, versão e ficha de compatibilidade no executável do Windows. Cada build.rs inclui
// este arquivo.
use std::{env, fs, path::Path, process::Command};

/// Sem dizer que conhece o Windows 8 em diante, o programa é tratado como antigo: não pode ter janela
/// filha em camadas, nem caminho com mais de 260 letras.
const FICHA: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{35138b9a-5d96-4fbd-8e2d-a2440225f93a}"/>
      <supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/>
      <supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="amd64" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

fn recursos(nome: &str, arquivo: &str) {
    let ico = format!("recursos/{arquivo}.ico");
    println!("cargo:rerun-if-changed={ico}");
    println!("cargo:rerun-if-changed=../ferramentas/recursos.rs");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let saida = env::var("OUT_DIR").unwrap();
    let (rc, destino) = (Path::new(&saida).join("app.rc"), Path::new(&saida).join("app-rc.o"));
    let ficha = Path::new(&saida).join("app.manifest");
    fs::write(&ficha, FICHA).unwrap();
    let versao = env::var("CARGO_PKG_VERSION").unwrap();
    let numeros = format!("{},0", versao.replace('.', ","));
    let ico = fs::canonicalize(&ico).expect("falta o ícone");
    let texto = format!(
        r#"#pragma code_page(65001)
1 ICON "{}"
1 24 "{}"
1 VERSIONINFO
FILEVERSION {numeros}
PRODUCTVERSION {numeros}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041604B0"
    BEGIN
      VALUE "FileDescription", "{nome}"
      VALUE "ProductName", "{nome}"
      VALUE "FileVersion", "{versao}"
      VALUE "ProductVersion", "{versao}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0416, 1200
  END
END
"#,
        ico.display().to_string().replace('\\', "\\\\"),
        ficha.display().to_string().replace('\\', "\\\\")
    );
    fs::write(&rc, texto).unwrap();
    let feito = ["x86_64-w64-mingw32-windres", "windres"].iter().any(|w| Command::new(w).arg("--input").arg(&rc).args(["--output-format=coff", "--output"]).arg(&destino).status().is_ok_and(|s| s.success()));
    if feito {
        println!("cargo:rustc-link-arg-bins={}", destino.display());
    } else {
        // Um arquivo que não existe faz o cargo tentar de novo na próxima vez.
        println!("cargo:rerun-if-changed=windres-ausente");
        println!("cargo:warning=Sem windres, o executável fica sem ícone.");
    }
}
