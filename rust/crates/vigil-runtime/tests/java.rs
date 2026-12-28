//! What Java does for Vigil where there is no Windows (`vigil_runtime::java`), with a real Java: the one that `JAVA_HOME` names. A program of its
//! own, because the unit tests are to find no Java. Without `JAVA_HOME` nothing is tested here, and that is said.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_void};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::OnceLock;
use vigil_jni::jni::Jni;
use vigil_jni::sys::vm_detach_current_thread;
use vigil_runtime::java::{clipboard, copy, get, play, silence};
use vigil_runtime::sys::http::Response;
use vigil_runtime::sys::java::in_the_java_of;
use vigil_ui::sound::{Pack, Sound, synthesize_sound};

const MAX_BODY: usize = 1024 * 1024;

/// `f` with Java: one machine for the whole program, visited by the test's thread as Vigil's own threads do.
fn with_a_java(f: impl FnOnce(&dyn Jni)) {
    static JAVA: OnceLock<Option<usize>> = OnceLock::new();
    match *JAVA.get_or_init(start_java) {
        Some(vm) => in_the_java_of(vm, f).expect("a thread of Java's"),
        None => eprintln!("skipped: no JAVA_HOME"),
    }
}

/// In Java's folder; Java 8, which Minecraft 1.8.9 runs on, has it at the second place.
#[cfg(windows)]
const LIBRARIES: [&str; 2] = ["bin/server/jvm.dll", "jre/bin/server/jvm.dll"];
#[cfg(target_os = "linux")]
const LIBRARIES: [&str; 2] = ["lib/server/libjvm.so", "jre/lib/amd64/server/libjvm.so"];
#[cfg(target_os = "macos")]
const LIBRARIES: [&str; 2] = ["lib/server/libjvm.dylib", "jre/lib/server/libjvm.dylib"];

#[cfg(windows)]
fn create_of(library: &Path) -> *const c_void {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> usize;
        fn GetProcAddress(module: usize, name: *const c_char) -> *const c_void;
    }
    let name: Vec<u16> = vigil_runtime::sys::wide(library).into_iter().chain([0]).collect();
    // SAFETY: both names end with a zero; a module that was not found has no functions.
    unsafe { GetProcAddress(LoadLibraryW(name.as_ptr()), c"JNI_CreateJavaVM".as_ptr()) }
}

#[cfg(not(windows))]
fn create_of(library: &Path) -> *const c_void {
    unsafe extern "C" {
        fn dlopen(name: *const c_char, how: i32) -> usize;
        fn dlsym(library: usize, name: *const c_char) -> *const c_void;
    }
    let name = std::ffi::CString::new(library.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: both names end with a zero; 2 is RTLD_NOW. Nothing is looked up in a library that is not there.
    unsafe {
        let library = dlopen(name.as_ptr(), 2);
        if library == 0 { std::ptr::null() } else { dlsym(library, c"JNI_CreateJavaVM".as_ptr()) }
    }
}

#[repr(C)]
struct JavaOption {
    text: *const c_char,
    extra: *const c_void,
}

#[repr(C)]
struct InitArgs {
    version: i32,
    count: i32,
    options: *const JavaOption,
    ignore_unknown: u8,
}

/// Java's machine, started by a thread that ends: every test then visits it, as Vigil's own threads do.
fn start_java() -> Option<usize> {
    let home = std::env::var_os("JAVA_HOME").filter(|h| !h.is_empty())?;
    let start = move || {
        let library = LIBRARIES.map(|l| Path::new(&home).join(l)).into_iter().find(|l| l.is_file());
        let create = library.map_or(std::ptr::null(), |l| create_of(&l));
        assert!(!create.is_null(), "no Java in {}", Path::new(&home).display());
        // SAFETY: `JNI_CreateJavaVM(JavaVM**, void**, void*)`, as `jni.h` has it.
        let create: unsafe extern "system" fn(*mut usize, *mut usize, *const InitArgs) -> i32 =
            unsafe { std::mem::transmute(create) };
        let texts = [c"-Xmx64m", c"-Djava.awt.headless=true", c"-Xcheck:jni"];
        let options = texts.map(|t| JavaOption { text: t.as_ptr(), extra: std::ptr::null() });
        let args = InitArgs { version: 0x0001_0008, count: 3, options: options.as_ptr(), ignore_unknown: 0 };
        let (mut vm, mut env) = (0, 0);
        // SAFETY: two places for the answers, and options that outlive the call.
        let answer = unsafe { create(&mut vm, &mut env, &args) };
        assert_eq!(answer, 0, "Java did not start");
        vm_detach_current_thread(vm);
        vm
    };
    Some(std::thread::spawn(start).join().expect("Java starts"))
}

#[test]
fn a_thread_visits_java_and_leaves() {
    assert!(in_the_java_of(0, |_| ()).is_none());
    with_a_java(|env| {
        assert!(!env.find_class(c"java/lang/String").is_null());
        assert!(env.find_class(c"no/such/Class").is_null() && env.exception_check());
    });
    with_a_java(|env| assert!(!env.exception_check(), "what one leaves behind, the next does not find"));
}

/// A web server for one question each; what it was asked.
fn server(answers: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/a?b=c", listener.local_addr().unwrap());
    let serve = move || {
        let answer = |bytes: Vec<u8>| {
            let (mut from, _) = listener.accept().unwrap();
            let (mut asked, mut part) = (Vec::new(), [0; 1024]);
            while !asked.ends_with(b"\r\n\r\n") {
                let n = from.read(&mut part).unwrap();
                assert!(n > 0, "the question ends early");
                asked.extend_from_slice(&part[..n]);
            }
            let _ = from.write_all(&bytes); // (who has read enough may be gone)
            String::from_utf8(asked).unwrap()
        };
        answers.into_iter().map(answer).collect()
    };
    (address, std::thread::spawn(serve))
}

fn answer(head: &str, body: &[u8]) -> Vec<u8> {
    let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len());
    [head.as_bytes(), body].concat()
}

#[test]
fn java_asks_a_web_server() {
    with_a_java(|env| {
        let all: Vec<u8> = (0..=255).collect();
        let long = vec![b'x'; MAX_BODY + 5];
        let answers = vec![
            answer("200 OK", &all),
            answer("404 Not Found", b"{}"),
            answer("429 No", b""),
            answer("200 OK", &long),
        ];
        let (address, server) = server(answers);
        let ask = || get(env, &address, "Vigil/1.0", 5000, None).unwrap();
        assert_eq!(ask(), Response { status: 200, body: all, error: String::new() });
        assert_eq!(ask(), Response { status: 404, body: b"{}".to_vec(), error: String::new() });
        assert_eq!((ask().status, ask().body.len()), (429, MAX_BODY));
        for asked in server.join().unwrap() {
            assert!(asked.starts_with("GET /a?b=c HTTP/1.1\r\n"), "{asked}");
            assert!(asked.contains("User-Agent: Vigil/1.0\r\n"), "{asked}");
            assert!(asked.contains("Accept: application/json\r\n") && !asked.contains("Cookie"), "{asked}");
        }
    });
}

#[test]
fn java_saves_a_file_up_to_its_size() {
    with_a_java(|env| {
        let file = std::env::temp_dir().join(format!("vigil-java-{}.part", std::process::id()));
        // (Longer than what an answer may be, and every kind of byte.)
        let long: Vec<u8> = (0..MAX_BODY + 70_000).map(|i| (i * 7 % 251 + i % 5) as u8).collect();
        let (address, server) = server(vec![answer("200 OK", &long), answer("200 OK", &long), answer("404 No", b"no")]);
        let save = |most| get(env, &address, "Vigil/1.0", 5000, Some((most, &file))).unwrap();
        assert_eq!(save(long.len() + 1), Response { status: 200, body: Vec::new(), error: String::new() });
        assert!(std::fs::read(&file).unwrap() == long, "it is the same file");
        save(1000);
        assert_eq!(std::fs::read(&file).unwrap(), &long[..1000]);
        assert_eq!(save(1000).status, 404);
        server.join().unwrap();
        let _ = std::fs::remove_file(&file);
    });
}

#[test]
fn a_server_that_is_not_there_is_a_failure_in_javas_words() {
    with_a_java(|env| {
        // A port that was free a moment ago, and a server that says nothing.
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let cases =
            [(gone, "java.net.ConnectException"), (silent.local_addr().unwrap(), "java.net.SocketTimeoutException")];
        // (Windows asks a closed port again for two seconds before it says so.)
        for ((address, words), limit) in cases.into_iter().zip([10_000, 300]) {
            let failed = get(env, &format!("http://{address}/"), "a", limit, None).unwrap_err();
            assert_eq!((failed.status, failed.body.len()), (0, 0));
            assert!(failed.error.starts_with(&format!("request failed ({words}")), "{}", failed.error);
        }
        assert!(get(env, "https://a b/", "a", 300, None).unwrap_err().error.contains("IllegalArgumentException"));
        assert!(!env.exception_check());
    });
}

/// Without sound: the tests may run where someone works. A computer without a sound card says so.
#[test]
fn java_takes_the_sounds() {
    with_a_java(|env| {
        let why = play(env, &[b'x'; 4096]).unwrap_err(); // (With less, Java 8 only says that the file ends.)
        assert!(why.contains("UnsupportedAudioFile"), "{why}");
        let wav = synthesize_sound(Sound::Saved, Pack::Soft, 0.0);
        match play(env, &wav) {
            Ok(clip) => silence(env, clip),
            Err(why) => assert!(why.contains("java.lang.") || why.contains("LineUnavailable"), "{why}"),
        }
        assert!(!env.exception_check());
    });
}

#[test]
fn without_a_game_there_is_no_clipboard() {
    with_a_java(|env| {
        assert!(clipboard(env).is_err() && copy(env, "a").is_err());
        assert!(!env.exception_check());
    });
}
