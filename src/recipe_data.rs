//! Read only recipe and item tag definitions from an operator's local Java installation.
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    env,
    fs::File,
    io::{self, Read},
    path::PathBuf,
};
use zip::ZipArchive;

fn source() -> Option<PathBuf> {
    if let Some(path) = env::var_os("OBSIDIAN_JAVA_JAR") {
        return Some(path.into());
    }
    let jar = "versions/26.4.1/26.4.1.jar";
    let mut paths = vec![PathBuf::from("data/26.4.1.jar")];
    if let Some(dir) = env::var_os("APPDATA") {
        paths.push(PathBuf::from(dir).join(".minecraft").join(jar))
    }
    if let Some(dir) = env::var_os("HOME") {
        let home = PathBuf::from(dir);
        paths.push(home.join(".minecraft").join(jar));
        paths.push(home.join("Library/Application Support/minecraft").join(jar));
    }
    paths.into_iter().find(|p| p.is_file())
}

pub fn data() -> Option<Value> {
    let path = source()?;
    match read(File::open(&path).map(io::BufReader::new)) {
        Ok(data) => Some(data),
        Err(e) => {
            eprintln!("Cannot load recipes from {}: {e}", path.display());
            None
        }
    }
}

fn expand(
    key: &str,
    raw: &Value,
    stack: &mut BTreeSet<String>,
    tags: &mut Value,
) -> io::Result<()> {
    if tags.get(key).is_some() {
        return Ok(());
    }
    if stack.len() >= 64 || !stack.insert(key.to_owned()) {
        return Err(io::Error::other("cyclic or deeply nested item tags"));
    }
    let mut items = BTreeSet::new();
    if let Some(list) = raw[key]["values"].as_array() {
        for value in list {
            let Some(name) = value.as_str().or_else(|| value["id"].as_str()) else {
                continue;
            };
            if let Some(child) = name.strip_prefix('#') {
                let child = child.strip_prefix("minecraft:").unwrap_or(child);
                expand(child, raw, stack, tags)?;
                if let Some(values) = tags[child].as_array() {
                    items.extend(values.iter().filter_map(Value::as_str).map(str::to_owned))
                }
            } else {
                items.insert(name.to_owned());
            }
        }
    }
    stack.remove(key);
    tags[key] = json!(items);
    Ok(())
}

fn read(file: io::Result<io::BufReader<File>>) -> io::Result<Value> {
    let mut zip = ZipArchive::new(file?)?;
    let mut recipes = json!({});
    let mut raw = json!({});
    let mut budget = 16 * 1024 * 1024;
    let names: Vec<_> = zip
        .file_names()
        .filter(|n| {
            n.starts_with("data/minecraft/recipe/") || n.starts_with("data/minecraft/tags/item/")
        })
        .map(str::to_owned)
        .collect();
    for name in names {
        let Some(path) = name
            .strip_prefix("data/minecraft/")
            .and_then(|s| s.strip_suffix(".json"))
        else {
            continue;
        };
        let (target, key) = if let Some(key) = path.strip_prefix("recipe/") {
            (&mut recipes, key)
        } else if let Some(key) = path.strip_prefix("tags/item/") {
            (&mut raw, key)
        } else {
            continue;
        };
        let key = key.to_owned();

        let mut bytes = Vec::new();
        zip.by_name(&name)?
            .take(1_048_577)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 1_048_576 || bytes.len() > budget {
            return Err(io::Error::other("recipe data too large"));
        }
        budget -= bytes.len();
        target[key] = serde_json::from_slice(&bytes)?;
    }
    let mut tags = json!({});
    for key in raw.as_object().unwrap().keys() {
        expand(key, &raw, &mut BTreeSet::new(), &mut tags)?;
    }
    Ok(json!({"recipes":recipes,"tags":tags}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_tags_resolve_once_and_reject_cycles() {
        let raw = json!({"a":{"values":["#minecraft:b","stone"]},"b":{"values":[{"id":"stone"},"coal"]},"loop":{"values":["#loop"]}});
        let mut tags = json!({});
        expand("a", &raw, &mut BTreeSet::new(), &mut tags).unwrap();
        assert_eq!(tags["a"], json!(["coal", "stone"]));
        assert!(expand("loop", &raw, &mut BTreeSet::new(), &mut tags).is_err());
    }
}
