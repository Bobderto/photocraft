use photocraft_engine::Session;
use serde_json::json;

fn quadrant_pattern(s: &mut Session) -> String {
    s.execute("file.new", json!({"width": 20, "height": 20, "background": "white"})).unwrap();
    for (x, y, color) in [(0, 0, "#ff0000"), (10, 0, "#00ff00"), (0, 10, "#0000ff"), (10, 10, "#000000")] {
        s.execute("select.rect", json!({"x": x, "y": y, "width": 10, "height": 10})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": color})).unwrap();
    }
    s.execute("select.rect", json!({"x": 0, "y": 0, "width": 1, "height": 1})).unwrap();
    s.execute("edit.fill", json!({"contents": "white"})).unwrap();
    s.execute("select.deselect", json!({})).unwrap();
    s.execute("edit.definePattern", json!({"name": "Quadrants with origin"})).unwrap()["pattern"].as_str().unwrap().to_owned()
}

#[test]
fn selection_masks_clip_pattern_fills_without_anchoring_the_tiles() {
    let mut s = Session::new();
    let pattern = quadrant_pattern(&mut s);
    for (selection, phase, white, blue) in [
        (Some((150, 0)), [0, 0], (160, 0), (160, 10)),
        (Some((7, 3)), [0, 0], (20, 20), (20, 10)),
        (Some((7, 3)), [5, -3], (25, 17), (25, 7)),
        (None, [5, 5], (5, 5), (5, 15)),
    ] {
        s.execute("file.new", json!({"width": 300, "height": 200, "background": "transparent"})).unwrap();
        if let Some((x, y)) = selection {
            s.execute("select.rect", json!({"x": x, "y": y, "width": 150, "height": 100})).unwrap();
        }
        s.execute("layer.newFillLayer.pattern", json!({"pattern": pattern, "phase": phase})).unwrap();
        assert_eq!(pixel(&mut s, blue.0, blue.1), json!([0.0, 0.0, 1.0, 1.0]), "blue quadrant at {blue:?} with selection {selection:?}, phase {phase:?}");
        assert_eq!(pixel(&mut s, white.0, white.1), json!([1.0, 1.0, 1.0, 1.0]), "origin at {white:?} with selection {selection:?}, phase {phase:?}");
        if selection.is_some() {
            assert_eq!(pixel(&mut s, 0, 0), json!([0.0, 0.0, 0.0, 0.0]), "the selection still masks the fill");
        }
    }
}

#[test]
fn phase_edits_and_linked_moves_keep_the_selection_origin_separate() {
    let mut s = Session::new();
    let pattern = quadrant_pattern(&mut s);
    s.execute("file.new", json!({"width": 60, "height": 60, "background": "transparent"})).unwrap();
    s.execute("select.rect", json!({"x": 7, "y": 3, "width": 40, "height": 40})).unwrap();
    s.execute("layer.newFillLayer.pattern", json!({"pattern": pattern, "phase": [1, 2]})).unwrap();

    let props = s.execute("layer.fill.pattern.set", json!({})).unwrap();
    assert_eq!(props["phase"], json!([1.0, 2.0]));
    s.execute("layer.fill.pattern.set", json!({"phase": [5, 5]})).unwrap();
    let white = json!([1.0, 1.0, 1.0, 1.0]);
    assert_eq!(pixel(&mut s, 25, 25), white);

    s.execute("layer.translate", json!({"dx": 4, "dy": 2})).unwrap();
    assert_eq!(pixel(&mut s, 29, 27), white, "the linked pattern follows the mask");
    assert_ne!(pixel(&mut s, 25, 25), white);

    s.execute("layer.fill.pattern.set", json!({"link": false})).unwrap();
    assert_eq!(pixel(&mut s, 25, 25), white, "unlinking restores document-relative placement");
    s.execute("layer.translate", json!({"dx": 4, "dy": 2})).unwrap();
    assert_eq!(pixel(&mut s, 25, 25), white, "the unlinked pattern stays at the document phase");
}

#[test]
fn vector_mask_still_anchors_a_linked_pattern_fill() {
    let mut s = Session::new();
    let pattern = quadrant_pattern(&mut s);
    s.execute("file.new", json!({"width": 60, "height": 60, "background": "transparent"})).unwrap();
    s.execute("select.rect", json!({"x": 20, "y": 20, "width": 30, "height": 30})).unwrap();
    let path = json!({"subpaths": [{"closed": true, "knots": [[7, 3], [52, 3], [52, 48], [7, 48]]}]});
    s.execute("layer.newFillLayer.pattern", json!({"pattern": pattern, "path": path})).unwrap();

    assert_eq!(pixel(&mut s, 27, 23), json!([1.0, 1.0, 1.0, 1.0]), "the tile starts at the vector frame");
    assert_eq!(pixel(&mut s, 2, 2), json!([0.0, 0.0, 0.0, 0.0]));
}

#[test]
fn selection_origin_survives_editable_file_round_trips() {
    let mut s = Session::new();
    let pattern = quadrant_pattern(&mut s);
    s.execute("file.new", json!({"width": 60, "height": 60, "background": "transparent"})).unwrap();
    s.execute("select.rect", json!({"x": 7, "y": 3, "width": 40, "height": 40})).unwrap();
    s.execute("layer.newFillLayer.pattern", json!({"pattern": pattern, "phase": [5, 5]})).unwrap();
    assert_eq!(pixel(&mut s, 25, 25), json!([1.0, 1.0, 1.0, 1.0]));
    let doc = &s.active().unwrap().doc;
    let bounds = photocraft_geom::Rect::new(20, 20, 29, 29);
    let before = photocraft_compose::render(doc, bounds);

    let native = photocraft_format::save_to_bytes(doc, &Default::default()).unwrap();
    let psd = photocraft_io::export(doc, "pattern.psd", &Default::default()).unwrap();
    for (format, mut reopened) in
        [("native", photocraft_format::load_from_bytes(&native).unwrap()), ("PSD", photocraft_io::import("pattern.psd", &psd.bytes).unwrap().document)]
    {
        let layer = reopened.layers.iter_mut().find(|layer| matches!(layer.content, photocraft_doc::LayerContent::Fill(_))).unwrap();
        // An edit uses the descriptor, even when the file already carries rendered fill pixels.
        layer.fill_cache = None;
        assert_eq!(photocraft_compose::render(&reopened, bounds), before, "{format} recomposition");
    }
}

fn pixel(s: &mut Session, x: i32, y: i32) -> serde_json::Value {
    s.execute("document.pixel", json!({"x": x, "y": y})).unwrap()
}

#[test]
fn scale_and_angle_keep_the_same_origin_with_or_without_selection() {
    let mut s = Session::new();
    let pattern = quadrant_pattern(&mut s);
    let canvas = json!({"width": 90, "height": 70, "background": "transparent"});
    let placement = json!({"pattern": pattern, "phase": [3.5, -4], "scale": 65, "angle": 31});
    let interior = photocraft_geom::Rect::new(12, 10, 70, 60);

    s.execute("file.new", canvas.clone()).unwrap();
    s.execute("layer.newFillLayer.pattern", placement.clone()).unwrap();
    let unmasked = photocraft_compose::render(&s.active().unwrap().doc, interior);

    s.execute("file.new", canvas).unwrap();
    s.execute("select.rect", json!({"x": 12, "y": 10, "width": 58, "height": 50})).unwrap();
    s.execute("layer.newFillLayer.pattern", placement).unwrap();
    let masked = photocraft_compose::render(&s.active().unwrap().doc, interior);
    assert_eq!(masked, unmasked);
}
