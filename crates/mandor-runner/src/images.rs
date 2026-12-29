//! The pictures the user sends along with a message. A dropped or pasted one is kept in the
//! data folder until the message is sent; the task then gets a copy in its run folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use mandor_core::{ErrorKind, MandorError};

use crate::{Runner, Task, io_err, new_task_id, valid_task_id};

/// Most pictures in one message.
pub const MAX_IMAGES: usize = 8;
/// The largest picture: the makers' own limits per picture start at 5 MB.
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Folder in the data folder for pictures of messages that are not sent.
const KEPT_DIR: &str = "attachments";
/// Folder in a run folder for the pictures of the task.
const RUN_DIR: &str = "images";
/// A kept picture whose message was never sent goes away after this time.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The formats every supported CLI takes, by their first bytes and not by the file's name.
fn format_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}

/// True for a name that [`Runner::keep_image`] gives, so it cannot leave the folder.
fn valid_name(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(id, ext)| valid_task_id(id) && ["png", "jpg", "gif", "webp"].contains(&ext))
}

fn read_image(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES as u64 {
        return None;
    }
    fs::read(path).ok().filter(|b| format_of(b).is_some())
}

impl Runner {
    fn kept_dir(&self) -> Option<PathBuf> {
        Some(self.data_dir.as_ref()?.join(KEPT_DIR))
    }

    /// Keeps a picture for a message and returns its name.
    pub fn keep_image(&self, bytes: &[u8]) -> Result<String, MandorError> {
        let usage = |why: &str| MandorError::new(ErrorKind::Usage, why);
        let Some(ext) = format_of(bytes) else {
            return Err(usage("not a PNG, JPEG, GIF or WebP picture"));
        };
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(usage("the picture is larger than 5 MB"));
        }
        let dir = self
            .kept_dir()
            .ok_or_else(|| usage("cannot find a data folder"))?;
        fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
        sweep(&dir);
        let name = format!("{}.{ext}", new_task_id(SystemTime::now()));
        let path = dir.join(&name);
        fs::write(&path, bytes).map_err(|e| io_err("write", &path, &e))?;
        Ok(name)
    }

    /// Keeps a copy of a picture on the disk; `None` when the file is no picture that fits.
    pub(crate) fn keep_image_file(&self, path: &Path) -> Option<String> {
        self.keep_image(&read_image(path)?).ok()
    }

    /// The bytes of a kept picture.
    pub fn kept_image(&self, name: &str) -> Option<Vec<u8>> {
        valid_name(name).then_some(())?;
        read_image(&self.kept_dir()?.join(name))
    }

    /// Copies kept pictures into the run folder of a prepared task. As with the rest of the
    /// preparation, a problem is reported when the task runs.
    pub fn attach_images(&self, task: &mut Task, names: &[String]) {
        if names.is_empty() {
            return;
        }
        match self.copy_images(task, names) {
            Ok(images) => task.set_images(images),
            Err(e) => {
                task.prep_error.get_or_insert(e);
            }
        }
    }

    fn copy_images(&self, task: &Task, names: &[String]) -> Result<Vec<String>, MandorError> {
        let run_dir = task.run_dir.clone().ok_or_else(|| {
            MandorError::new(ErrorKind::Io, "the task has no folder for its pictures")
        })?;
        let dir = run_dir.join(RUN_DIR);
        fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
        let mut images = Vec::new();
        for (number, name) in (1..).zip(names.iter().take(MAX_IMAGES)) {
            let bytes = self.kept_image(name).ok_or_else(|| {
                MandorError::new(ErrorKind::Usage, "a picture of the message is gone")
            })?;
            let ext = format_of(&bytes).unwrap_or("png");
            let path = dir.join(format!("{number}.{ext}"));
            fs::write(&path, &bytes).map_err(|e| io_err("write", &path, &e))?;
            images.push(path.to_string_lossy().into_owned());
        }
        Ok(images)
    }

    /// The bytes of each picture of a task, in order.
    pub fn task_images(&self, task_id: &str) -> Vec<Vec<u8>> {
        let Some(dir) = self.run_dir_of(task_id).map(|d| d.join(RUN_DIR)) else {
            return vec![];
        };
        (1..=MAX_IMAGES)
            .filter_map(|n| {
                ["png", "jpg", "gif", "webp"]
                    .iter()
                    .find_map(|ext| read_image(&dir.join(format!("{n}.{ext}"))))
            })
            .collect()
    }

    /// Keeps the pictures of an earlier task again, for its message in the box.
    pub fn keep_images_of(&self, task_id: &str) -> Vec<String> {
        self.task_images(task_id)
            .iter()
            .filter_map(|bytes| self.keep_image(bytes).ok())
            .collect()
    }
}

/// Removes kept pictures whose message was never sent.
fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEEP));
        if old && entry.file_name().to_str().is_some_and(valid_name) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_say_what_a_picture_is() {
        assert_eq!(format_of(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(format_of(b"\xff\xd8\xff\xe0"), Some("jpg"));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(format_of(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(format_of(b"API_KEY=abc"), None);
        assert_eq!(format_of(b""), None);
    }

    #[test]
    fn a_name_cannot_leave_the_folder() {
        assert!(valid_name("01ARZ3NDEKTSV4RRFFQ69G5FAV.png"));
        for bad in ["../x.png", "01ARZ3NDEKTSV4RRFFQ69G5FAV.exe", "a.png", ""] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_task_gets_its_own_copy_and_gives_it_back() {
        let data = tempfile::tempdir().expect("tempdir");
        let mut host = mandor_adapters::HostEnv::from_process();
        host.set(
            crate::DATA_DIR_VAR,
            data.path().to_string_lossy().into_owned(),
        );
        let runner = Runner::new(host);
        let png = b"\x89PNG\r\n\x1a\none".to_vec();
        let name = runner.keep_image(&png).unwrap();
        let mut task = runner.prepare(crate::tests::request("look", data.path().into()));
        runner.attach_images(&mut task, std::slice::from_ref(&name));
        fs::remove_file(runner.kept_dir().unwrap().join(&name)).unwrap();
        assert_eq!(task.spec().images.len(), 1);
        assert_eq!(
            runner.task_images(task.task_id()),
            std::slice::from_ref(&png)
        );
        let again = runner.keep_images_of(task.task_id());
        assert_eq!(runner.kept_image(&again[0]).unwrap(), png);
        assert!(runner.keep_image(b"API_KEY=1").is_err());

        let mut late = runner.prepare(crate::tests::request("look", data.path().into()));
        runner.attach_images(&mut late, &[name]);
        assert!(late.prep_error.is_some());
    }
}
