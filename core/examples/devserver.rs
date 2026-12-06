//! Runs the UI in a normal browser, without Tauri, for quick front-end work:
//!   cargo run -p ff-core --release --example devserver -- [index.db] [port]
//! then open http://localhost:1430. Scans run to completion before replying.
use ff_core::{formats, fumble, meta, scan, themes, Library};
use serde_json::{json, Value};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let db = std::env::args().nth(1).unwrap_or_else(|| "font-index-dev.db".into());
    let port = std::env::args().nth(2).unwrap_or_else(|| "1430".into());
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let mut lib = Library::open(Path::new(&db))?;
    // FF_INSTALLED=/some/dir stands in for the system font folders.
    if let Some(dirs) = std::env::var_os("FF_INSTALLED") {
        scan::scan_installed(Path::new(&db), &std::env::split_paths(&dirs).collect::<Vec<_>>())?;
    }
    let server = tiny_http::Server::http(format!("127.0.0.1:{port}")).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("http://localhost:{port}");
    for mut req in server.incoming_requests() {
        let url = req.url().split('?').next().unwrap_or("/").to_string();
        if let Some(cmd) = url.strip_prefix("/invoke/") {
            let mut body = Vec::new();
            let _ = req.as_reader().read_to_end(&mut body);
            let a: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
            let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
            let n = |k: &str| a[k].as_i64().unwrap_or_default();
            let scan_one = |lib: &mut Library, id: i64| -> anyhow::Result<()> {
                let root = lib.folder_path(id)?;
                if let Ok(text) = fumble::read_file(&root) {
                    lib.apply_fumble(id, text.as_deref())?;
                }
                scan::scan_folder(Path::new(&db), id, Path::new(&root), &|_| {})?;
                Ok(())
            };
            let out: anyhow::Result<Result<Value, Vec<u8>>> = (|| {
                Ok(Ok(match cmd {
                    "get_library" => json!({ "folders": lib.folders()?, "collections": lib.collections()?, "families": lib.families()?, "scanning": [] }),
                    "add_folder" => { let id = lib.add_folder(&s("path"))?; scan_one(&mut lib, id)?; json!(id) }
                    "remove_folder" => { lib.remove_folder(n("id"))?; json!(null) }
                    "rescan" => {
                        let ids: Vec<i64> = match a["folderId"].as_i64() { Some(i) => vec![i], None => lib.folders()?.into_iter().map(|f| f.id).collect() };
                        for id in ids { scan_one(&mut lib, id)?; }
                        json!(null)
                    }
                    "create_collection" => json!(lib.create_collection(&s("name"))?),
                    "rename_collection" => { lib.rename_collection(n("id"), &s("name"))?; json!(null) }
                    "set_collection_font" => { lib.set_collection_font(n("id"), &s("font"), &s("style"))?; json!(null) }
                    "set_collection_color" => { lib.set_collection_color(n("id"), &s("color"))?; json!(null) }
                    "reorder_collections" => {
                        let ids: Vec<i64> = serde_json::from_value(a["ids"].clone())?;
                        lib.reorder_collections(&ids)?;
                        json!(null)
                    }
                    "delete_collection" => { lib.delete_collection(n("id"))?; json!(null) }
                    "tag" => {
                        let keys: Vec<String> = serde_json::from_value(a["keys"].clone())?;
                        json!(lib.tag(n("collectionId"), &keys)?)
                    }
                    "untag" => { lib.untag(n("collectionId"), &s("key"))?; json!(null) }
                    "set_category" => { lib.set_category(&s("key"), a["category"].as_str())?; json!(null) }
                    "set_approved" => { lib.set_approved(&s("key"), a["approved"].as_bool().unwrap_or(false))?; json!(null) }
                    "marry_families" => {
                        let keys: Vec<String> = serde_json::from_value(a["keys"].clone())?;
                        json!(lib.marry(&keys, &s("name"))?)
                    }
                    "set_face_family" => {
                        let ids: Vec<i64> = serde_json::from_value(a["ids"].clone())?;
                        json!(lib.set_face_family(&ids, a["name"].as_str())?)
                    }
                    // FF_THEMES=/some/dir stands in for the app's themes folder.
                    "terminal_themes" => json!(themes::load_themes(Path::new(&std::env::var("FF_THEMES").unwrap_or_else(|_| "themes".into())))),
                    "open_themes_folder" => json!(null),
                    "set_link" => { lib.set_link(&s("key"), &s("link"))?; json!(null) }
                    "set_load_states" => {
                        let items: Vec<(i64, u8)> = serde_json::from_value(a["items"].clone())?;
                        lib.set_load_states(&items)?;
                        json!(null)
                    }
                    "open_url" => { println!("open_url {}", s("url")); json!(null) }
                    "set_license" => { lib.set_license(&s("key"), &s("license"))?; json!(null) }
                    "sort_families" => {
                        let keys: Vec<String> = serde_json::from_value(a["keys"].clone())?;
                        std::fs::create_dir_all(s("dest"))?;
                        json!(lib.sort_families(&keys, Path::new(&s("dest")))?)
                    }
                    "font_bytes" => {
                        let data = formats::read(Path::new(&s("path")))?.data;
                        let face = meta::extract_face(&data, n("index") as u32).ok_or_else(|| anyhow::anyhow!("bad face"))?.into_owned();
                        if a["repair"].as_bool() == Some(true) {
                            return Ok(Err(meta::repair_cmap(&face).ok_or_else(|| anyhow::anyhow!("not repairable"))?));
                        }
                        return Ok(Err(face));
                    }
                    "placeholder_font" => return Ok(Err(ff_core::bdf::placeholder_font(&s("text"))?)),
                    "face_details" => {
                        let font = formats::read(Path::new(&s("path")))?;
                        let mut v = serde_json::to_value(meta::read_details(&font.data, n("index") as u32, &font.source)?)?;
                        v["file_size"] = json!(std::fs::metadata(s("path"))?.len());
                        v
                    }
                    "take_opened" => json!(null),
                    "open_loose" => json!(lib.read_loose(&s("path"))?),
                    "open_dropped" => {
                        let n = body[0] as usize;
                        let name = String::from_utf8_lossy(&body[1..1 + n]).replace(['/', '\\'], "_");
                        let path = std::env::temp_dir().join(name);
                        std::fs::write(&path, &body[1 + n..])?;
                        json!(path.to_string_lossy())
                    }
                    "glyph_info" => json!(meta::glyph_info(&formats::read(Path::new(&s("path")))?.data, n("index") as u32, n("cp") as u32)?),
                    _ => json!(null),
                }))
            })();
            // Keep the .fumble files in step, as the app does.
            if let Ok(docs) = lib.fumble_documents() {
                for (path, text) in docs {
                    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                        let _ = fumble::write_file(&path, &text);
                    }
                }
            }
            let resp = match out {
                Ok(Ok(v)) => tiny_http::Response::from_string(v.to_string()),
                Ok(Err(bytes)) => tiny_http::Response::from_data(bytes),
                Err(e) => tiny_http::Response::from_string(e.to_string()).with_status_code(500),
            };
            let _ = req.respond(resp);
            continue;
        }
        let rel = if url == "/" { "index.html" } else { url.trim_start_matches('/') };
        let path = ui.join(rel);
        let mime = match path.extension().and_then(|e| e.to_str()) { Some("html") => "text/html", Some("css") => "text/css", Some("js") => "text/javascript", _ => "application/octet-stream" };
        let resp = match std::fs::read(&path) {
            Ok(d) if !rel.contains("..") => tiny_http::Response::from_data(d).with_header(tiny_http::Header::from_bytes("Content-Type", mime).unwrap()),
            _ => tiny_http::Response::from_string("not found").with_status_code(404),
        };
        let _ = req.respond(resp);
    }
    Ok(())
}
