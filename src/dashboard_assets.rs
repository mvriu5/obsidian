//! Only compiled assets are available. No filesystem traversal or external CDN.
pub fn get(path: &str) -> Option<(&'static str, &'static [u8])> {
    let resource: (&str, &[u8]) = match path {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../dashboard/index.html"),
        ),
        "/NOTICE.txt" => (
            "text/plain; charset=utf-8",
            include_bytes!("../dashboard/dist/NOTICE.txt"),
        ),
        "/manrope.woff2" => (
            "font/woff2",
            include_bytes!("../dashboard/dist/manrope.woff2"),
        ),
        "/space-grotesk.woff2" => (
            "font/woff2",
            include_bytes!("../dashboard/dist/space-grotesk.woff2"),
        ),
        "/camera.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../dashboard/dist/camera.js"),
        ),
        "/app.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../dashboard/dist/app.js"),
        ),
        "/app.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../dashboard/dist/app.css"),
        ),
        "/icon.png" => ("image/png", include_bytes!("../server-icon.png")),
        "/maps/0.png" => ("image/png", include_bytes!("../tools/lab/public/map-0.png")),
        "/maps/0-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-0-top.png"),
        ),
        "/maps/1.png" => ("image/png", include_bytes!("../tools/lab/public/map-1.png")),
        "/maps/1-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-1-top.png"),
        ),
        "/maps/2.png" => ("image/png", include_bytes!("../tools/lab/public/map-2.png")),
        "/maps/2-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-2-top.png"),
        ),
        "/maps/3.png" => ("image/png", include_bytes!("../tools/lab/public/map-3.png")),
        "/maps/3-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-3-top.png"),
        ),
        "/maps/4.png" => ("image/png", include_bytes!("../tools/lab/public/map-4.png")),
        "/maps/4-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-4-top.png"),
        ),
        "/maps/5.png" => ("image/png", include_bytes!("../tools/lab/public/map-5.png")),
        "/maps/5-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-5-top.png"),
        ),
        "/maps/6.png" => ("image/png", include_bytes!("../tools/lab/public/map-6.png")),
        "/maps/6-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-6-top.png"),
        ),
        "/maps/7.png" => ("image/png", include_bytes!("../tools/lab/public/map-7.png")),
        "/maps/7-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-7-top.png"),
        ),
        "/maps/8.png" => ("image/png", include_bytes!("../tools/lab/public/map-8.png")),
        "/maps/8-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-8-top.png"),
        ),
        "/maps/9.png" => ("image/png", include_bytes!("../tools/lab/public/map-9.png")),
        "/maps/9-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-9-top.png"),
        ),
        "/maps/10.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-10.png"),
        ),
        "/maps/10-top.png" => (
            "image/png",
            include_bytes!("../tools/lab/public/map-10-top.png"),
        ),
        _ => return None,
    };
    Some(resource)
}
#[test]
fn assets_are_bundled() {
    for path in [
        "/",
        "/app.css",
        "/app.js",
        "/camera.js",
        "/icon.png",
        "/maps/10-top.png",
    ] {
        assert!(get(path).unwrap().1.len() > 100);
    }
    assert!(get("/../obsidian.toml").is_none());
}
