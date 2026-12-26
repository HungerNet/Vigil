//! What the game's list of mods says about the Vigil mod. The mod loader has read it from the mod's file; the Vigil that runs can be a newer
//! one (`new_version.rs`), and in a version of Minecraft that Vigil does not know nothing else can tell the player so.
//!
//! All of it is the mod loaders' own business, which they change as they like: whatever is not as expected leaves the list as it was. Not on a
//! tape, so `env` must be Java's own.

use super::class_finder;
use std::ffi::CStr;
use vigil_jni::jni::{Arg, Jni, Obj, jni_failed, jstring_to_utf8};

/// What to change; None stays.
#[derive(Clone, Copy, Debug, Default)]
pub struct Say<'a> {
    pub version: Option<&'a str>,
    pub description: Option<&'a str>,
}

/// Err: what was not as expected.
pub fn say(env: &dyn Jni, what: Say<'_>) -> Result<(), &'static str> {
    if env.push_local_frame(32) != 0 {
        env.exception_clear();
        return Err("no room");
    }
    let done = Java(env).say(what);
    env.exception_clear();
    env.pop_local_frame(Obj::NULL);
    done
}

/// Where the mod's file is and which Java this is, for the program that replaces that file when the game is gone.
pub fn file_and_java(env: &dyn Jni) -> Option<(String, String)> {
    if env.push_local_frame(32) != 0 {
        env.exception_clear();
        return None;
    }
    let java = Java(env);
    let found = java.file().and_then(|file| Some((java.said(file)?, java.home()?)));
    env.exception_clear();
    env.pop_local_frame(Obj::NULL);
    found
}

/// Calls that answer None instead of null and of an exception, which does not stay.
struct Java<'a>(&'a dyn Jni);

const ID: &[u8] = b"vigil";
const FABRIC: &CStr = c"net/fabricmc/loader/api/FabricLoader";
/// Forge of 1.8.9, and what both newer ones have, with where they say what a mod is.
const FORGE_1_8_9: &CStr = c"net/minecraftforge/fml/common/Loader";
const NEWER: [(&CStr, &CStr, &CStr); 2] = [
    (
        c"net/neoforged/fml/ModList",
        c"()Lnet/neoforged/fml/ModList;",
        c"()Lnet/neoforged/neoforgespi/language/IModInfo;",
    ),
    (
        c"net/minecraftforge/fml/ModList",
        c"()Lnet/minecraftforge/fml/ModList;",
        c"()Lnet/minecraftforge/forgespi/language/IModInfo;",
    ),
];
const TEXT: &CStr = c"Ljava/lang/String;";
const ARTIFACT: &CStr = c"Lorg/apache/maven/artifact/versioning/ArtifactVersion;";

impl Java<'_> {
    fn ok(&self, answer: Obj) -> Option<Obj> {
        if jni_failed(self.0) { None } else { answer.some() }
    }
    fn class(&self, name: &CStr) -> Option<Obj> {
        self.ok(class_finder::find_in_the_known_loader(self.0, name))
    }
    fn text(&self, text: &str) -> Option<Obj> {
        self.ok(self.0.new_string_utf(text.as_bytes()))
    }
    fn call(&self, on: Obj, name: &CStr, kind: &CStr, given: &[Arg]) -> Option<Obj> {
        let method = self.0.get_method_id(self.0.get_object_class(on), name, kind);
        if jni_failed(self.0) || method.is_null() {
            return None;
        }
        self.ok(self.0.call_object_method(on, method, given))
    }
    fn call_static(&self, class: Obj, name: &CStr, kind: &CStr, given: &[Arg]) -> Option<Obj> {
        let method = self.0.get_static_method_id(class, name, kind);
        if jni_failed(self.0) || method.is_null() {
            return None;
        }
        self.ok(self.0.call_static_object_method(class, method, given))
    }
    /// Whether the field is there, and has the value now. (Java's `private` and `final` are not for the outside.)
    fn set(&self, on: Obj, name: &CStr, kind: &CStr, value: Obj) -> bool {
        let field = self.0.get_field_id(self.0.get_object_class(on), name, kind);
        if jni_failed(self.0) || field.is_null() {
            return false;
        }
        self.0.set_object_field(on, field, value);
        !jni_failed(self.0)
    }
    /// (What Forge knows of a mod is a Java record since 1.21.11, whose fields are called like its methods.)
    fn set_either(&self, on: Obj, names: [&CStr; 2], kind: &CStr, value: Obj) -> bool {
        names.into_iter().any(|name| self.set(on, name, kind, value))
    }

    fn say(&self, what: Say<'_>) -> Result<(), &'static str> {
        // What the loader knows of the mod, the kind of its version, and how a version is made.
        let (about, kind, version) = if let Some(fabric) = self.class(FABRIC) {
            let version = |v: &str| {
                let class = self.class(c"net/fabricmc/loader/api/Version")?;
                let given = [Arg::L(self.text(v)?)];
                self.call_static(class, c"parse", c"(Ljava/lang/String;)Lnet/fabricmc/loader/api/Version;", &given)
            };
            let about = self.of_fabric(fabric).ok_or("Fabric does not have the mod")?;
            (about, c"Lnet/fabricmc/loader/api/Version;", what.version.map(version))
        } else if let Some(about) = self.of_the_newer() {
            (about, ARTIFACT, what.version.map(|v| self.artifact(about, v)))
        } else if let Some(forge) = self.class(FORGE_1_8_9) {
            let about = self.of_1_8_9(forge).ok_or("Forge does not have the mod")?;
            (about, TEXT, what.version.map(|v| self.text(v)))
        } else {
            return Err("no list of mods");
        };
        if let Some(version) = version {
            let version = version.ok_or("the version is not one for the mod loader")?;
            if !self.set_either(about, [c"version", c"getVersion"], kind, version) {
                return Err("the version is not where it was");
            }
        }
        if let Some(text) = what.description {
            let text = self.text(text).ok_or("no text")?;
            if !self.set_either(about, [c"description", c"getDescription"], TEXT, text) {
                return Err("the description is not where it was");
            }
        }
        Ok(())
    }

    /// The path of the mod's file, as an object of Java's.
    fn file(&self) -> Option<Obj> {
        if let Some(fabric) = self.class(FABRIC) {
            let origin = self.call(
                self.in_fabric(fabric)?,
                c"getOrigin",
                c"()Lnet/fabricmc/loader/api/metadata/ModOrigin;",
                &[],
            )?;
            let paths = self.call(origin, c"getPaths", c"()Ljava/util/List;", &[])?;
            return self.call(paths, c"get", c"(I)Ljava/lang/Object;", &[Arg::I(0)]);
        }
        if let Some(about) = self.of_the_newer() {
            let spi =
                |neo: &'static CStr, forge: &'static CStr| if self.class(NEWER[0].0).is_some() { neo } else { forge };
            let owner = spi(
                c"()Lnet/neoforged/neoforgespi/language/IModFileInfo;",
                c"()Lnet/minecraftforge/forgespi/language/IModFileInfo;",
            );
            let file = spi(
                c"()Lnet/neoforged/neoforgespi/locating/IModFile;",
                c"()Lnet/minecraftforge/forgespi/locating/IModFile;",
            );
            let file = self.call(self.call(about, c"getOwningFile", owner, &[])?, c"getFile", file, &[])?;
            return self.call(file, c"getFilePath", c"()Ljava/nio/file/Path;", &[]);
        }
        self.call(self.in_1_8_9(self.class(FORGE_1_8_9)?)?, c"getSource", c"()Ljava/io/File;", &[])
    }

    fn home(&self) -> Option<String> {
        let system = self.ok(self.0.find_class(c"java/lang/System"))?;
        let name = [Arg::L(self.text("java.home")?)];
        self.said(self.call_static(system, c"getProperty", c"(Ljava/lang/String;)Ljava/lang/String;", &name)?)
    }

    fn said(&self, of: Obj) -> Option<String> {
        let text = self.call(of, c"toString", c"()Ljava/lang/String;", &[])?;
        String::from_utf8(jstring_to_utf8(self.0, text)).ok()
    }

    fn in_fabric(&self, loader: Obj) -> Option<Obj> {
        let this = self.call_static(loader, c"getInstance", c"()Lnet/fabricmc/loader/api/FabricLoader;", &[])?;
        let id = Arg::L(self.text_of_the_id()?);
        let maybe = self.call(this, c"getModContainer", c"(Ljava/lang/String;)Ljava/util/Optional;", &[id])?;
        self.of(maybe)
    }

    fn of_fabric(&self, loader: Obj) -> Option<Obj> {
        self.call(self.in_fabric(loader)?, c"getMetadata", c"()Lnet/fabricmc/loader/api/metadata/ModMetadata;", &[])
    }

    fn of_the_newer(&self) -> Option<Obj> {
        let (list, itself, info) =
            NEWER.into_iter().find_map(|(name, get, info)| Some((self.class(name)?, get, info)))?;
        let id = Arg::L(self.text_of_the_id()?);
        let (find, kind) = (c"getModContainerById", c"(Ljava/lang/String;)Ljava/util/Optional;");
        // (Forge's list was an object until 26.3, and is the class itself since.)
        let maybe = match self.call_static(list, c"get", itself, &[]) {
            Some(list) => self.call(list, find, kind, &[id]),
            None => self.call_static(list, find, kind, &[id]),
        };
        self.call(self.of(maybe?)?, c"getModInfo", info, &[])
    }

    fn in_1_8_9(&self, loader: Obj) -> Option<Obj> {
        let this = self.call_static(loader, c"instance", c"()Lnet/minecraftforge/fml/common/Loader;", &[])?;
        let all = self.call(this, c"getIndexedModList", c"()Ljava/util/Map;", &[])?;
        let id = Arg::L(self.text_of_the_id()?);
        self.call(all, c"get", c"(Ljava/lang/Object;)Ljava/lang/Object;", &[id])
    }

    fn of_1_8_9(&self, loader: Obj) -> Option<Obj> {
        self.call(self.in_1_8_9(loader)?, c"getMetadata", c"()Lnet/minecraftforge/fml/common/ModMetadata;", &[])
    }

    fn text_of_the_id(&self) -> Option<Obj> {
        self.ok(self.0.new_string_utf(ID))
    }

    /// What is in Java's `Optional`.
    fn of(&self, maybe: Obj) -> Option<Obj> {
        self.call(maybe, c"orElse", c"(Ljava/lang/Object;)Ljava/lang/Object;", &[Arg::L(Obj::NULL)])
    }

    /// A version of the same class as the one that is there.
    fn artifact(&self, about: Obj, version: &str) -> Option<Obj> {
        let there =
            self.call(about, c"getVersion", c"()Lorg/apache/maven/artifact/versioning/ArtifactVersion;", &[])?;
        let class = self.0.get_object_class(there);
        let make = self.0.get_method_id(class, c"<init>", c"(Ljava/lang/String;)V");
        if jni_failed(self.0) || make.is_null() {
            return None;
        }
        self.ok(self.0.new_object(class, make, &[Arg::L(self.text(version)?)]))
    }
}
