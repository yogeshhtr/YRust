use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::{Path, PathBuf}};

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=payload.txt");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();

    // payload.txt -> `const PAYLOAD: [Packed; N]`: where every listed exe from payload\ lies in the unpacked data, with its
    // SHA-256, so that comparing versions unpacks nothing. They are packed as one LZMA stream (`PACKED`): the programs share
    // much of their code and icons, so together they take a third less than one by one.
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let list = fs::read_to_string(Path::new(&root).join("payload.txt")).expect("payload.txt");
    let names: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('=').next().unwrap().trim()).collect();
    let mut code = format!("pub(crate) const PAYLOAD: [Packed; {}] = [\n", names.len());
    let mut all = Vec::new();
    for n in &names {
        let p = Path::new(&root).join("payload").join(n);
        assert!(p.is_file(), r"payload\{n} is missing: run scripts\build-all.ps1 (or scripts\build-plugins.ps1) first");
        println!("cargo:rerun-if-changed={}", p.display());
        let raw = fs::read(&p).unwrap();
        let sha: String = Sha256::digest(&raw).iter().map(|b| format!("{b:02x}")).collect();
        code += &format!("    ({n:?}, {sha:?}, {}, {}),\n", all.len(), raw.len());
        all.extend(raw);
    }
    let mut options = lzma_rust2::LzmaOptions::with_preset(9);
    options.dict_size = (all.len() as u32).next_multiple_of(1 << 20); // sees all of them; unpacking takes as much memory
    options.nice_len = lzma_rust2::LzmaOptions::NICE_LEN_MAX;
    let mut lzma = lzma_rust2::LzmaWriter::new_use_header(Vec::new(), &options, Some(all.len() as u64)).unwrap();
    lzma.write_all(&all).unwrap();
    let packed = out.join("payload.lzma");
    fs::write(&packed, lzma.finish().unwrap()).unwrap();
    code += &format!("];\npub(crate) static PACKED: &[u8] = include_bytes!({:?});\n", packed.display().to_string());
    fs::write(out.join("payload.rs"), code).unwrap();
}
