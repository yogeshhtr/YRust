//! Tools of the item menu in the manner of PowerToys: rename several files at once, make smaller copies of pictures, and see
//! which programs hold a file open.
use super::*;
use std::{cell::RefCell, rc::Rc};

static SIZES: [(u32, &str); 4] = [(3840, "3840 px  ·  4K"), (1920, "1920 px  ·  Full HD"), (1280, "1280 px"), (800, "800 px")];

/// "a.tar.gz" -> ("a.tar", ".gz"); folders and ".gitignore" have no extension.
fn split(name: &str, dir: bool) -> (&str, &str) {
    match name.rfind('.') { Some(i) if i > 0 && !dir => name.split_at(i), _ => (name, "") }
}

/// The new name of each of `names` (name, is a folder), None where nothing changes. With `find`: that text in the name becomes
/// `with`. Without: "with (1)", "with (2)"… The extension always stays.
fn new_names(names: &[(String, bool)], find: &str, with: &str) -> Result<Vec<Option<String>>, String> {
    let with = if find.is_empty() { with.trim() } else { with };
    if find.is_empty() && with.is_empty() {
        return Err(t!("Введите новое имя", "Type the new name").into());
    }
    if ui::has_invalid_name_chars(with) {
        return Err(t!("Имя не может содержать \\ / : * ? \" < > |", "A name cannot contain \\ / : * ? \" < > |").into());
    }
    let mut new = Vec::with_capacity(names.len());
    for (i, (name, dir)) in names.iter().enumerate() {
        let (stem, ext) = split(name, *dir);
        let stem = if find.is_empty() { format!("{with} ({})", i + 1) } else { stem.replace(find, with) };
        let full = format!("{stem}{ext}");
        // Windows drops a dot or space at the end of a name
        if stem.trim().is_empty() || full.ends_with(['.', ' ']) {
            return Err(t!("От имени ничего не останется", "A name would be left empty or end with a dot or space").into());
        }
        new.push(full);
    }
    let mut seen = std::collections::HashSet::new();
    if !new.iter().all(|n| seen.insert(n.to_lowercase())) {
        return Err(t!("Имена совпадут", "Two names would be the same").into());
    }
    let new: Vec<_> = new.into_iter().zip(names).map(|(n, (old, _))| (n != *old).then_some(n)).collect();
    if new.iter().all(Option::is_none) {
        return Err(t!("Такого текста в именах нет", "No name contains this text").into());
    }
    Ok(new)
}

/// F2 and "Rename" with several files selected.
pub(super) fn rename_many(h: HWND, paths: &[PathBuf]) {
    let names: Vec<(String, bool)> = paths.iter().map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p.is_dir())).collect();
    let plan: Rc<RefCell<Vec<(PathBuf, PathBuf)>>> = Rc::default();
    let (out, from) = (plan.clone(), paths.to_vec());
    let submit = move |find: &str, with: &str| {
        let moves: Vec<_> = new_names(&names, find, with)?.into_iter().zip(&from).filter_map(|(n, p)| Some((p.clone(), p.with_file_name(n?)))).collect();
        // a name that differs only in its letters' case is the file itself
        let taken = moves.iter().find(|(a, b)| a.to_string_lossy().to_lowercase() != b.to_string_lossy().to_lowercase() && fs::symlink_metadata(b).is_ok());
        if let Some((_, b)) = taken {
            return Err(tf!("Уже есть: {}", "Already exists: {}", b.file_name().unwrap_or_default().to_string_lossy()));
        }
        out.replace(moves);
        Ok(())
    };
    unsafe {
        newfile::ask_two(h, &tf!("Переименовать: {}", "Rename {} items", paths.len()),
            [t!("Найти в именах (пусто: новые имена с номерами)", "Find in the names (empty: new numbered names)"), t!("Заменить на", "Replace with")],
            ["", ""], t!("Готово", "Rename"), Rc::new(submit));
    }
    let (mut done, mut failed) = (vec![], vec![]);
    for (a, b) in plan.take() {
        match recycle::move_no_replace(&a, &b) {
            Ok(()) => done.push((a, b)),
            Err(e) => failed.push(format!("{}: {e}", a.display())),
        }
    }
    if !done.is_empty() { undo::record(undo::UndoAction::Move(done)); }
    if !failed.is_empty() { warn(h, &failed.join("\n")); }
    reload(h);
}

/// The size with the longest side `max`, None when the picture is not larger than that.
fn fit(w: u32, h: u32, max: u32) -> Option<(u32, u32)> {
    let long = w.max(h);
    let part = |v: u32| ((v as u64 * max as u64 + long as u64 / 2) / long as u64).max(1) as u32;
    (long > max).then(|| (part(w), part(h)))
}

/// An upright copy beside the picture: with the longest side `max` (false when it is small already), in the format `to`. Windows' codecs work line by line, so only the
/// small picture is in memory, whatever the size of the big one.
pub(super) fn copy_picture(p: &Path, max: Option<u32>, to: Option<&'static str>) -> windows::core::Result<bool> {
    use windows::{core::{HSTRING, Interface, w as wz}, Win32::{Foundation::{GENERIC_READ, GENERIC_WRITE}, Graphics::Imaging::*, System::Com::{StructuredStorage::PROPVARIANT, *}}};
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = f.CreateDecoderFromFilename(&HSTRING::from(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if let Some(max) = max {
            let Some(small) = fit(w, h, max) else { return Ok(false) };
            (w, h) = small;
        }
        // a phone stores the picture as the sensor saw it and how to turn it beside that
        let orientation = frame.GetMetadataQueryReader().and_then(|q| {
            let mut v = PROPVARIANT::default();
            q.GetMetadataByName(wz!("/app1/ifd/{ushort=274}"), &mut v)?;
            u16::try_from(&v)
        }).unwrap_or(1);
        let photo = p.extension().is_some_and(|e| ["jpg", "jpeg", "jfif", "heic", "avif"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        let to = to.unwrap_or(if photo { "jpg" } else { "png" });
        let mut format = if matches!(to, "jpg" | "bmp") { GUID_WICPixelFormat24bppBGR } else { GUID_WICPixelFormat32bppBGRA };
        // a format without transparency: what was see-through becomes white, not black
        let frame: IWICBitmapSource = if format == GUID_WICPixelFormat24bppBGR && !photo {
            let clear = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame)?;
            let (mut fw, mut fh) = (0, 0);
            clear.GetSize(&mut fw, &mut fh)?;
            let mut px = vec![0u8; fw as usize * fh as usize * 4];
            clear.CopyPixels(ptr::null(), fw * 4, &mut px)?;
            for c in px.chunks_exact_mut(4) {
                let white = 255 - c[3];
                for v in &mut c[..3] { *v = v.saturating_add(white); }
                c[3] = 255;
            }
            f.CreateBitmapFromMemory(fw, fh, &GUID_WICPixelFormat32bppBGRA, fw * 4, &px)?.cast()?
        } else {
            frame.cast()?
        };
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&WICConvertBitmapSource(&format, &frame)?, w, h, WICBitmapInterpolationModeFant)?;
        let small = f.CreateBitmapFromSource(&scaler, WICBitmapCacheOnLoad)?;
        let turn = match orientation { 2 => 8, 3 => 2, 4 => 16, 5 => 1 | 8, 6 => 1, 7 => 3 | 8, 8 => 3, _ => 0 };
        let rotator = f.CreateBitmapFlipRotator()?;
        rotator.Initialize(&small, WICBitmapTransformOptions(turn))?;
        let src: IWICBitmapSource = rotator.cast()?;
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;

        let stem = p.file_stem().unwrap_or_default().to_string_lossy();
        let name = max.map_or_else(|| format!("{stem}.{to}"), |max| format!("{stem} ({max} px).{to}"));
        let container = match to { "jpg" => &GUID_ContainerFormatJpeg, "bmp" => &GUID_ContainerFormatBmp, "tiff" => &GUID_ContainerFormatTiff, _ => &GUID_ContainerFormatPng };
        let to = jobs::free_name(p.parent().unwrap_or(Path::new("")), &name, false);
        let mut write = || -> windows::core::Result<()> {
            let stream = f.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(to.as_path()), GENERIC_WRITE.0)?;
            let enc = f.CreateEncoder(container, ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut out = None;
            enc.CreateNewFrame(&mut out, ptr::null_mut())?;
            let out: IWICBitmapFrameEncode = out.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_POINTER))?;
            out.Initialize(None)?;
            out.SetSize(w, h)?;
            out.SetPixelFormat(&mut format)?;
            out.WriteSource(&src, ptr::null())?;
            out.Commit()?;
            enc.Commit()
        };
        let r = write();
        if r.is_err() { let _ = fs::remove_file(&to); }
        r.map(|()| true)
    }
}

/// "Resize pictures…": asks for the size; the copies are made in the background, the originals stay as they are.
pub(super) fn resize_many(h: HWND, paths: &[PathBuf]) {
    let labels = SIZES.map(|s| s.1);
    let title = t!("Уменьшить картинки", "Resize pictures");
    let picked = task_dialog::choose(h, title, t!("Длинная сторона", "Longest side"), t!("Рядом появятся уменьшенные копии, оригиналы не меняются.", "Smaller copies are saved next to the pictures. The originals stay as they are."), &labels, None, None);
    let Some(&(max, _)) = picked.ok().and_then(|(id, _)| SIZES.get(usize::try_from(id - task_dialog::FIRST_ID).ok()?)) else { return };
    let (paths, to) = (paths.to_vec(), h as usize);
    std::thread::spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let (mut small, mut failed) = (0, vec![]);
        for p in &paths {
            match copy_picture(p, Some(max), None) {
                Ok(true) => {}
                Ok(false) => small += 1,
                Err(e) => failed.push(format!("{}: {}", p.display(), e.message())),
            }
        }
        if small > 0 { failed.push(tf!("Уже не больше этого размера: {}", "Already this size or smaller: {}", small)); }
        if !failed.is_empty() { warn(to as HWND, &failed.join("\n")); }
    });
}

/// "What is using this?": the programs that hold the file, or a file in the folder, with buttons to go to them or close them.
pub(super) fn show_owners(h: HWND, path: &Path) {
    let (path, to) = (path.to_path_buf(), h as usize);
    std::thread::spawn(move || {
        let lookup = in_use::Lookup::start(&path);
        let owners = loop {
            if let Some(o) = lookup.poll() { break o; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        };
        let title = t!("Кто использует файл", "What is using this");
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let heading = if owners.is_empty() { tf!("Ни одна программа не держит «{}»", "No program found using \"{}\"", name) } else { tf!("«{}» открыт в:", "\"{}\" is open in:", name) };
        let list = owners.iter().map(|o| format!("{} ({})", o.name, o.id.pid)).collect::<Vec<_>>().join("\n");
        let (mut labels, mut acts) = (vec![], vec![]);
        for o in &owners {
            if o.has_window() { labels.push(tf!("Перейти: {}", "Go to {}", o.name)); acts.push((o, false)); }
            if o.can_close { labels.push(tf!("Закрыть: {}", "Close {}", o.name)); acts.push((o, true)); }
        }
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let Ok((id, _)) = task_dialog::choose(to as HWND, title, &heading, &list, &refs, None, None) else { return };
        if let Some((o, close)) = usize::try_from(id - task_dialog::FIRST_ID).ok().and_then(|i| acts.get(i)) {
            if *close { o.request_close(); } else { o.switch_to(); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(l: &[&str]) -> Vec<(String, bool)> { l.iter().map(|s| (s.to_string(), false)).collect() }

    #[test]
    fn text_in_names_is_replaced_and_the_extension_stays() {
        let r = new_names(&names(&["IMG_1.jpg", "IMG_2.jpg", "notes.IMG_"]), "IMG_", "Trip ").unwrap();
        assert_eq!(r, [Some("Trip 1.jpg".into()), Some("Trip 2.jpg".into()), None]);
        assert!(new_names(&names(&["a.txt"]), "x", "y").is_err(), "nothing to change");
    }

    #[test]
    fn without_a_search_the_names_are_numbered() {
        let r = new_names(&names(&["a.jpg", "b.png"]), "", "Trip").unwrap();
        assert_eq!(r, [Some("Trip (1).jpg".into()), Some("Trip (2).png".into())]);
        assert!(new_names(&names(&["a"]), "", " ").is_err());
    }

    #[test]
    fn unusable_names_are_refused() {
        assert!(new_names(&names(&["a1.txt", "a2.txt"]), "", "a/b").is_err());
        assert!(new_names(&names(&["a1.txt", "a.txt"]), "1", "").is_err(), "both a.txt");
        assert!(new_names(&names(&["a.txt"]), "a", "").is_err(), "nothing left");
        assert_eq!(split("v1.2", true), ("v1.2", ""));
        assert_eq!(split(".gitignore", false), (".gitignore", ""));
    }

    #[test]
    fn pictures_only_get_smaller() {
        assert_eq!(fit(4000, 3000, 800), Some((800, 600)));
        assert_eq!(fit(3000, 4000, 800), Some((600, 800)));
        assert_eq!(fit(800, 600, 800), None);
        assert_eq!(fit(10000, 1, 800), Some((800, 1)));
    }
}
