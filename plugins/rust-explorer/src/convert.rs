//! "Convert to…" in the item menu: pictures, sound and films in another format, beside the originals, which stay as they are.
//! Pictures go through Windows' picture codecs (filetools.rs), sound and films through its transcoder. After PixelPerch (MIT).
use super::*;
use std::sync::{Arc, atomic::AtomicU32};
use windows::{Media::{MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality}, Transcoding::MediaTranscoder}, Storage::StorageFile, core::{HSTRING, Result as WinResult}};
use windows_future::{AsyncActionProgressHandler, AsyncStatus};

const SOUND: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
const FILM: [&str; 10] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum To { Jpg, Png, Tiff, Bmp, Mp4, Mp4Small, Mp3, M4a, Flac, Wav }

impl To {
    fn ending(self) -> &'static str {
        match self {
            To::Jpg => "jpg", To::Png => "png", To::Tiff => "tiff", To::Bmp => "bmp", To::Mp4 | To::Mp4Small => "mp4",
            To::Mp3 => "mp3", To::M4a => "m4a", To::Flac => "flac", To::Wav => "wav",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            To::Jpg => "JPG", To::Png => "PNG", To::Tiff => "TIFF", To::Bmp => "BMP", To::Mp4 => "MP4",
            To::Mp4Small => t!("MP4 поменьше (720p)", "MP4, smaller (720p)"),
            To::Mp3 => "MP3", To::M4a => "M4A", To::Flac => t!("FLAC (без потерь)", "FLAC (nothing lost)"), To::Wav => "WAV",
        }
    }
}

fn ending(p: &Path) -> String { p.extension().unwrap_or_default().to_string_lossy().to_lowercase() }

/// What all of `paths` can be made into: nothing for a mixed selection or another kind of file.
pub(super) fn formats(paths: &[PathBuf]) -> Vec<To> {
    let all = |f: &dyn Fn(&PathBuf) -> bool| !paths.is_empty() && paths.iter().all(f);
    let offered: &[To] = if all(&|p| is_pic(p)) { &[To::Jpg, To::Png, To::Tiff, To::Bmp] }
        else if all(&|p| SOUND.contains(&ending(p).as_str())) { &[To::Mp3, To::M4a, To::Flac, To::Wav] }
        else if all(&|p| FILM.contains(&ending(p).as_str())) { &[To::Mp4, To::Mp4Small, To::Mp3, To::Wav] }
        else { &[] };
    // not into what they all are already
    offered.iter().copied().filter(|&to| to == To::Mp4Small || !all(&|p| ending(p) == to.ending())).collect()
}

/// Asks for the format, then works in the background with the progress in the status line.
pub(super) fn ask(h: HWND, paths: &[PathBuf]) {
    let formats = formats(paths);
    let labels: Vec<&str> = formats.iter().map(|f| f.label()).collect();
    let title = t!("Преобразовать", "Convert");
    let picked = task_dialog::choose(h, title, t!("В какой формат?", "Into which format?"), t!("Рядом появятся новые файлы, оригиналы не изменятся.", "The new files appear beside the originals, which stay as they are."), &labels, None, None);
    let Some(&to) = picked.ok().and_then(|(id, _)| formats.get(usize::try_from(id - task_dialog::FIRST_ID).ok()?)) else { return };
    jobs::convert(h as isize, paths.to_vec(), to);
}

/// One file. `step` hears how much is done (0 to 1) and answers whether to go on.
pub(super) fn one(p: &Path, to: To, step: &dyn Fn(f64) -> bool) -> Result<(), String> {
    if matches!(to, To::Jpg | To::Png | To::Tiff | To::Bmp) {
        return filetools::copy_picture(p, None, Some(to.ending())).map(|_| ()).map_err(|e| e.message());
    }
    let name = format!("{}.{}", p.file_stem().unwrap_or_default().to_string_lossy(), to.ending());
    let made = jobs::free_name(p.parent().unwrap_or(Path::new("")), &name, false);
    fs::File::create_new(&made).map_err(|e| e.to_string())?; // the transcoder fills a file that is there
    let r = transcode(p, &made, to, step);
    if !matches!(r, Ok(true)) { let _ = fs::remove_file(&made); }
    r.map(|_| ()).map_err(|e| e.message())
}

/// The size of a film with its short side at most 720, upright or not; a smaller one is not blown up. Encoders want even numbers.
fn small_size(w: u32, h: u32) -> (u32, u32) {
    let k = (720.0 / f64::from(w.min(h).max(1))).min(1.0);
    let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// Ok(false): stopped by the user.
fn transcode(from: &Path, made: &Path, to: To, step: &dyn Fn(f64) -> bool) -> WinResult<bool> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(made))?.join()?;
    let best = AudioEncodingQuality::High;
    let profile = match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(best)?,
        To::M4a => MediaEncodingProfile::CreateM4a(best)?,
        To::Flac => MediaEncodingProfile::CreateFlac(best)?,
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto)?,
        To::Mp4Small => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p)?,
        _ => MediaEncodingProfile::CreateWav(best)?,
    };
    if to == To::Mp4Small {
        // its own shape, and no more bits for each point than it had: it has to get smaller
        let (own, new) = (MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?.Video()?, profile.Video()?);
        let (w, h) = (own.Width()?, own.Height()?);
        if w > 0 && h > 0 {
            let (nw, nh) = small_size(w, h);
            new.SetWidth(nw)?;
            new.SetHeight(nh)?;
            let rate = (f64::from(own.Bitrate()?) * f64::from(nw) * f64::from(nh) / (f64::from(w) * f64::from(h))) as u32;
            if rate > 0 { new.SetBitrate(rate.min(new.Bitrate()?))?; }
        }
    }
    let ready = MediaTranscoder::new()?.PrepareFileTranscodeAsync(&source, &made, &profile)?.join()?;
    if !ready.CanTranscode()? { return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, t!("Windows не может преобразовать этот файл", "Windows cannot convert this file"))); }
    let job = ready.TranscodeAsync()?;
    let done = Arc::new(AtomicU32::new(0)); // in 1/1000 of a percent
    let heard = done.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, percent| {
        heard.store((*percent * 1000.0) as u32, Relaxed);
        Ok(())
    }))?;
    while job.Status()? == AsyncStatus::Started {
        if !step(f64::from(done.load(Relaxed)) / 100_000.0) {
            job.Cancel()?;
            let _ = job.join(); // the file is free only then
            return Ok(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    job.GetResults()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_of_one_kind_gets_the_formats_it_does_not_have() {
        let f = |l: &[&str]| formats(&l.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(f(&["a.HEIC", "b.webp"]), [To::Jpg, To::Png, To::Tiff, To::Bmp]);
        assert_eq!(f(&["a.png"]), [To::Jpg, To::Tiff, To::Bmp]);
        assert_eq!(f(&["a.wav", "b.mp3"]), [To::Mp3, To::M4a, To::Flac, To::Wav]);
        assert_eq!(f(&["a.mp4"]), [To::Mp4Small, To::Mp3, To::Wav]);
        for none in [&["a.png", "b.mp3"][..], &["a.txt"], &[]] { assert!(f(none).is_empty(), "{none:?}"); }
    }

    #[test]
    fn a_smaller_film_keeps_its_shape() {
        assert_eq!(small_size(1920, 1080), (1280, 720));
        assert_eq!(small_size(1080, 1920), (720, 1280));
        assert_eq!(small_size(640, 360), (640, 360));
        assert_eq!(small_size(641, 361).0 & 1, 0);
    }
}
