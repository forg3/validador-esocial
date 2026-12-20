use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=nativo");
    println!("cargo:rerun-if-changed=ativos");
    let mut c = cc::Build::new();
    c.include("nativo/libxml2").include("nativo/libxml2/include").define("LIBXML_STATIC", None).warnings(false);
    for e in fs::read_dir("nativo/libxml2").unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c") {
            c.file(p);
        }
    }
    c.file("nativo/ponte.c").compile("ponte_xml");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rustc-link-lib=bcrypt");
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "linux" {
        println!("cargo:rustc-link-lib=m");
    }
    // Versão do pacote na tela; o release não precisa de passo à parte.
    assert!(Path::new("ativos/xsd/tipos.xsd").exists(), "faltam os XSD em ativos/xsd");
}
