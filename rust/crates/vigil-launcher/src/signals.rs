//! What one running Vigil tells another: that there is one, that it is to end, that its question is to come to the front. On Windows these are
//! named events, elsewhere files in Vigil's folder that are held locked. Either way nothing stays behind when a program ends, however it ends.

pub use system::*;

#[cfg(windows)]
mod system {
    use vigil_handshake::sys::{OwnedHandle, SetEvent, create_event, create_mutex, is_set, open_event};

    /// A name that others can see and set as long as this lives.
    #[derive(Debug)]
    pub struct Signal(OwnedHandle);

    impl Signal {
        pub fn create(name: &str) -> Signal {
            Signal(create_event(name))
        }
        pub fn is_set(&self) -> bool {
            is_set(&self.0)
        }
    }

    /// Whether somebody has this signal.
    pub fn exists(name: &str) -> bool {
        open_event(name).is_valid()
    }

    /// Sets it. False: nobody has it.
    pub fn set(name: &str) -> bool {
        let event = open_event(name);
        event.is_valid() && SetEvent(event.get()) != 0
    }

    /// What only one program has at a time.
    #[derive(Debug)]
    pub struct Only(#[expect(dead_code, reason = "held, not used")] OwnedHandle);

    /// None: another one has it.
    pub fn only_one(name: &str) -> Option<Only> {
        let (mutex, existed) = create_mutex(name);
        (!existed).then_some(Only(mutex))
    }
}

#[cfg(unix)]
#[clippy::msrv = "1.89"] // The locks on files.
mod system {
    use std::fs::{File, OpenOptions, TryLockError, create_dir_all};
    use std::os::unix::fs::{FileExt, OpenOptionsExt};
    use std::path::PathBuf;

    fn folder() -> PathBuf {
        if cfg!(test) {
            return std::env::temp_dir().join("vigil-signals-test");
        }
        crate::paths::data_directory().join("run")
    }

    /// The file of this name (without the part that is Windows' own). None: the folder cannot be written to; then nothing is told.
    fn file(name: &str) -> Option<File> {
        let _ = create_dir_all(folder());
        let path = folder().join(name.rsplit('\\').next().unwrap_or(name));
        OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path).ok()
    }

    /// One at a time looks at the files: who only looks must not be taken for somebody who has a signal.
    fn door() -> Option<File> {
        file("door").filter(|f| f.lock().is_ok())
    }

    fn is_held(file: &File) -> bool {
        match file.try_lock() {
            Ok(()) => {
                let _ = file.unlock();
                false
            }
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(_)) => false,
        }
    }

    /// A name that others can see and set as long as this lives.
    #[derive(Debug)]
    pub struct Signal(Option<File>);

    impl Signal {
        pub fn create(name: &str) -> Signal {
            let _door = door();
            let file = file(name);
            if let Some(f) = &file {
                if !is_held(f) {
                    let _ = f.set_len(0); // What was told to the one before.
                }
                let _ = f.lock_shared();
            }
            Signal(file)
        }
        pub fn is_set(&self) -> bool {
            self.0.as_ref().and_then(|f| f.metadata().ok()).is_some_and(|m| m.len() > 0)
        }
    }

    /// (Not left to the closing of the file: a program that is being started at this moment has it open too until it runs, and with it the lock.)
    impl Drop for Signal {
        fn drop(&mut self) {
            let _ = self.0.as_ref().map(File::unlock);
        }
    }

    /// Whether somebody has this signal.
    pub fn exists(name: &str) -> bool {
        let _door = door();
        file(name).is_some_and(|f| is_held(&f))
    }

    /// Sets it. False: nobody has it.
    pub fn set(name: &str) -> bool {
        let _door = door();
        file(name).is_some_and(|f| is_held(&f) && f.write_all_at(b"!", 0).is_ok())
    }

    /// What only one program has at a time.
    #[derive(Debug)]
    pub struct Only(Option<File>);

    impl Drop for Only {
        fn drop(&mut self) {
            let _ = self.0.as_ref().map(File::unlock);
        }
    }

    /// None: another one has it.
    pub fn only_one(name: &str) -> Option<Only> {
        let Some(file) = file(&format!("{name}.one")) else { return Some(Only(None)) };
        (!matches!(file.try_lock(), Err(TryLockError::WouldBlock))).then_some(Only(Some(file)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_is_there_as_long_as_somebody_has_it() {
        let name = format!(r"Local\Vigil-signal-test-{}", std::process::id());
        assert!(!exists(&name) && !set(&name));
        let first = Signal::create(&name);
        let second = Signal::create(&name);
        assert!(exists(&name) && !first.is_set() && !second.is_set());
        assert!(set(&name) && first.is_set() && second.is_set());
        drop(first);
        assert!(exists(&name) && second.is_set());
        drop(second);
        assert!(!exists(&name) && !set(&name));
        assert!(!Signal::create(&name).is_set(), "what the one before was told is over");

        let one = only_one(&name).unwrap();
        assert!(only_one(&name).is_none());
        drop(one);
        assert!(only_one(&name).is_some());
    }

    /// A program that is started has every file open for a moment.
    #[cfg(unix)]
    #[test]
    fn it_is_gone_at_once_while_programs_are_started() {
        let name = format!(r"Local\Vigil-signal-start-{}", std::process::id());
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = std::process::Command::new("true").status();
                }
            });
            let left = (0..2000)
                .filter(|_| {
                    drop((Signal::create(&name), only_one(&name)));
                    exists(&name) || only_one(&name).is_none()
                })
                .count();
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            assert_eq!(left, 0);
        });
    }
}
