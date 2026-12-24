//! Locating the machine's Minecraft installation for the census and the
//! real-classpath tests. Shared so both use the same discovery.

use std::path::{Path, PathBuf};

pub const MINECRAFT_VERSION: &str = "26.3";
pub const JAVA_MAJOR: u32 = 25;

pub fn minecraft_dir() -> Option<PathBuf> {
    minecraft_dir_for(MINECRAFT_VERSION)
}

pub fn minecraft_dir_for(version: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("HORIZON_MINECRAFT_DIR").map(PathBuf::from) {
        return dir.is_dir().then_some(dir);
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [
        home.join(".local/share/horizon-launcher/minecraft"),
        home.join(".minecraft"),
    ]
    .into_iter()
    .find(|dir| version_jar_for(dir, version).is_some())
}

fn all_jars(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.join("libraries")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "jar") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

pub fn version_jar(root: &Path) -> Option<PathBuf> {
    version_jar_for(root, MINECRAFT_VERSION)
}

pub fn version_jar_for(root: &Path, version: &str) -> Option<PathBuf> {
    let path = root
        .join("versions")
        .join(version)
        .join(format!("{version}.jar"));
    path.is_file().then_some(path)
}

fn library_allowed(library: &serde_json::Value) -> bool {
    let Some(rules) = library.get("rules").and_then(serde_json::Value::as_array) else {
        return true;
    };
    let os = if cfg!(target_os = "macos") {
        "osx"
    } else {
        std::env::consts::OS
    };
    let mut allowed = false;
    for rule in rules {
        if rule
            .get("os")
            .and_then(|os| os.get("name"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|name| name != os)
        {
            continue;
        }
        allowed = rule.get("action").and_then(serde_json::Value::as_str) == Some("allow");
    }
    allowed
}

pub fn jars_for_version(root: &Path, version: &str) -> hfc_core::Result<Vec<PathBuf>> {
    let manifest = root
        .join("versions")
        .join(version)
        .join(format!("{version}.json"));
    let bytes = match std::fs::read(&manifest) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            log::warn!(
                "Minecraft {version} has no version manifest; using the installed library directory"
            );
            return Ok(all_jars(root));
        }
        Err(error) => return Err(hfc_core::Error::io(&manifest, error)),
    };
    let json: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| hfc_core::Error::new(manifest.display().to_string(), error.to_string()))?;
    let libraries = json
        .get("libraries")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            hfc_core::Error::new(manifest.display().to_string(), "missing libraries array")
        })?;
    let mut jars = Vec::new();
    for library in libraries.iter().filter(|library| library_allowed(library)) {
        let Some(path) = library
            .pointer("/downloads/artifact/path")
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let path = Path::new(path);
        if !path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
        {
            return Err(hfc_core::Error::new(
                manifest.display().to_string(),
                "invalid library artifact path",
            ));
        }
        let jar = root.join("libraries").join(path);
        if jar.is_file() {
            jars.push(jar);
        } else {
            log::debug!(
                "Minecraft {version} library not installed: {}",
                jar.display()
            );
        }
    }
    Ok(jars)
}

pub fn jars(root: &Path) -> Vec<PathBuf> {
    match jars_for_version(root, MINECRAFT_VERSION) {
        Ok(jars) => jars,
        Err(error) => {
            log::warn!("Cannot read Minecraft libraries: {error}");
            Vec::new()
        }
    }
}

pub fn image(root: &Path) -> Option<PathBuf> {
    image_for_java(root, JAVA_MAJOR)
}

fn image_java_major(path: &Path) -> Option<u32> {
    let home = path.parent()?.parent()?;
    if let Ok(release) = std::fs::read_to_string(home.join("release"))
        && let Some(major) = release
            .lines()
            .find_map(|line| line.strip_prefix("JAVA_VERSION="))
            .and_then(|version| version.trim_matches('"').split(['.', '-', '+']).next())
            .and_then(|version| version.parse::<u32>().ok())
    {
        return Some(major);
    }
    let image = crate::jimage::JImage::open(path).ok()?;
    let object = image.class_bytes("java/lang/Object").ok()?;
    if object.get(..4)? != [0xca, 0xfe, 0xba, 0xbe] {
        return None;
    }
    let class_major = u16::from_be_bytes(object.get(6..8)?.try_into().ok()?);
    u32::from(class_major).checked_sub(44)
}

pub fn image_for_java(root: &Path, major: u32) -> Option<PathBuf> {
    let mut stack = vec![root.join("runtime")];
    let mut images = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|name| name == "modules")
                && image_java_major(&path) == Some(major)
            {
                images.push(path);
            }
        }
    }
    images.sort();
    images.into_iter().next()
}

pub fn load_vanilla_classpath(
    bridge: &mut crate::bridge::FabricBridge,
    root: &Path,
    version: &str,
    java_major: u32,
) -> hfc_core::Result<()> {
    let client = version_jar_for(root, version).ok_or_else(|| {
        hfc_core::Error::new(
            "Minecraft classpath",
            format!(
                "Minecraft {version} JAR is not installed in {}",
                root.display()
            ),
        )
    })?;
    let libraries = jars_for_version(root, version)?;
    log::info!(
        "Fabric classpath: Minecraft {version} at {}, {} libraries",
        client.display(),
        libraries.len()
    );
    bridge.add_jar(&client)?;
    for jar in libraries {
        bridge.add_jar(&jar)?;
    }
    if let Some(image) = image_for_java(root, java_major) {
        log::info!("Fabric classpath: Java {java_major} at {}", image.display());
        bridge.add_jimage(&image)?;
    } else {
        log::warn!("Fabric classpath: Java {java_major} runtime image not installed");
    }
    Ok(())
}

pub fn bridge_with_vanilla() -> Option<crate::bridge::FabricBridge> {
    let root = minecraft_dir()?;
    let mut bridge = crate::bridge::FabricBridge::new();
    if let Err(error) = load_vanilla_classpath(&mut bridge, &root, MINECRAFT_VERSION, JAVA_MAJOR) {
        log::warn!("{error}");
        return None;
    }
    Some(bridge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_only_runtime_detects_java_major_from_real_class() {
        let Some(source) = minecraft_dir().and_then(|root| image_for_java(&root, JAVA_MAJOR))
        else {
            eprintln!("Skipping module-only runtime test: no Java {JAVA_MAJOR} image installed");
            return;
        };
        let root = std::env::temp_dir().join(format!("hfc-module-only-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("runtime").join(format!("jdk-{JAVA_MAJOR}"));
        let image = home.join("lib/modules");
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        if std::fs::hard_link(&source, &image).is_err() {
            std::fs::copy(&source, &image).unwrap();
        }
        assert!(!home.join("release").exists());
        assert_eq!(image_for_java(&root, JAVA_MAJOR), Some(image));
        assert_eq!(image_for_java(&root, JAVA_MAJOR + 1), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn selects_only_requested_client_libraries_and_java_major() {
        let root = std::env::temp_dir().join(format!("hfc-discovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for version in ["26.3", "26.4.1"] {
            let dir = root.join("versions").join(version);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{version}.jar")), []).unwrap();
        }
        for path in ["a/1/a.jar", "a/2/a.jar", "wrong-os.jar"] {
            let jar = root.join("libraries").join(path);
            std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
            std::fs::write(jar, []).unwrap();
        }
        std::fs::write(root.join("versions/26.3/26.3.json"), serde_json::json!({
            "libraries": [
                {"downloads":{"artifact":{"path":"a/1/a.jar"}}},
                {"downloads":{"artifact":{"path":"wrong-os.jar"}},"rules":[{"action":"allow","os":{"name":"unknown-os"}}]}
            ]
        }).to_string()).unwrap();
        for version in [25, 26] {
            let home = root.join("runtime").join(format!("jdk-{version}"));
            std::fs::create_dir_all(home.join("lib")).unwrap();
            std::fs::write(
                home.join("release"),
                format!("JAVA_VERSION=\"{version}.0.1\"\n"),
            )
            .unwrap();
            std::fs::write(home.join("lib/modules"), []).unwrap();
        }
        assert_eq!(
            version_jar_for(&root, "26.3"),
            Some(root.join("versions/26.3/26.3.jar"))
        );
        assert_eq!(version_jar_for(&root, "missing"), None);
        assert_eq!(
            jars_for_version(&root, "26.3").unwrap(),
            vec![root.join("libraries/a/1/a.jar")]
        );
        assert_eq!(
            image_for_java(&root, 25),
            Some(root.join("runtime/jdk-25/lib/modules"))
        );
        assert_eq!(image_for_java(&root, 24), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
