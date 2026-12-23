use sha2::{Digest, Sha256};
use std::{env, fs, path::{Path, PathBuf}};

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=payload.txt");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();

    // payload.txt -> `const PAYLOAD: [Packed; N]`: every listed exe from payload\, deflated (they shrink a lot), with the
    // SHA-256 and the length of the original, so that comparing versions unpacks nothing.
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let list = fs::read_to_string(Path::new(&root).join("payload.txt")).expect("payload.txt");
    let names: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('=').next().unwrap().trim()).collect();
    let mut code = format!("pub(crate) const PAYLOAD: [Packed; {}] = [\n", names.len());
    for n in &names {
        let p = Path::new(&root).join("payload").join(n);
        assert!(p.is_file(), r"payload\{n} is missing: run scripts\build-all.ps1 (or scripts\build-plugins.ps1) first");
        println!("cargo:rerun-if-changed={}", p.display());
        let raw = fs::read(&p).unwrap();
        let sha: String = Sha256::digest(&raw).iter().map(|b| format!("{b:02x}")).collect();
        let packed = out.join(format!("{n}.deflate"));
        fs::write(&packed, miniz_oxide::deflate::compress_to_vec(&raw, 9)).unwrap();
        code += &format!("    ({n:?}, {sha:?}, {}, include_bytes!({:?})),\n", raw.len(), packed.display().to_string());
    }
    fs::write(out.join("payload.rs"), code + "];\n").unwrap();
}
